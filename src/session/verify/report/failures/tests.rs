use super::super::{cargo, unittest};
use super::*;

fn evidence(scope: Suite, stdout: &str, stderr: &str) -> Evidence {
    let counts = match scope {
        Suite::Cargo => cargo(stdout),
        Suite::Unittest | Suite::TestsDir => unittest(stderr),
    }
    .expect("runner summary");
    let failed = counts.failed;
    Evidence {
        snapshot: "test".into(),
        check: scope.reason().into(),
        outcome: if failed == 0 {
            Outcome::Passed
        } else {
            Outcome::Assertion
        },
        diagnostic: String::new(),
        report: Some(Report {
            command: None,
            scope: Some(scope),
            counts: Some(counts),
            exit_code: Some(if failed == 0 { 0 } else { 1 }),
            complete: true,
            truncated: false,
            duration_ms: 0,
            failures: collect(scope, failed, stdout, stderr),
            confirmed_passes: Default::default(),
        }),
    }
}

const TARGET: &str = "    Running unittests src/lib.rs (target/debug/deps/sample-abc)";
const FAIL: &str = "running 1 test\ntest calc ... FAILED\n\nfailures:\n\n---- calc stdout ----\n\nthread 'calc' (17) panicked at src/lib.rs:3:2:\nassertion failed: x\n\nfailures:\n    calc\n\ntest result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s";
const PASS: &str = "running 1 test\ntest calc ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s";

#[test]
fn cargo_normalizes_runner_noise_not_identity_or_assertions() {
    let baseline = [evidence(Suite::Cargo, FAIL, TARGET)];
    let rerun = FAIL.replace("(17)", "(49)").replace("0.01s", "9.23s");
    assert!(
        evidence(Suite::Cargo, &rerun, TARGET)
            .compare(&baseline)
            .all_existing()
    );
    for (out, err) in [
        (FAIL.replace("calc", "other"), TARGET.to_owned()),
        (FAIL.replace("failed: x", "failed: y"), TARGET.to_owned()),
        (FAIL.to_owned(), TARGET.replace("sample", "different")),
    ] {
        assert_eq!(evidence(Suite::Cargo, &out, &err).compare(&baseline).new, 1);
    }
    for (out, resolved) in [
        (PASS.to_owned(), 1),
        (PASS.replace("calc", "replacement"), 0),
    ] {
        let mut next = evidence(Suite::Cargo, &out, TARGET);
        next.report.as_mut().unwrap().confirm_passes(
            &out,
            TARGET,
            baseline[0].report.as_ref().unwrap(),
        );
        let delta = next.compare(&baseline);
        assert_eq!((delta.resolved, delta.unknown), (resolved, 1 - resolved));
    }
}

#[test]
fn identical_trailing_bytes_do_not_hide_a_different_assertion() {
    let body = |reason: &str| {
        FAIL.replace(
            "failed: x",
            &format!("failed: {reason}{}", "x".repeat(2600)),
        )
    };
    let old = body("old");
    let new = body("new");
    assert_eq!(&old[old.len() - 2048..], &new[new.len() - 2048..]);
    let delta =
        evidence(Suite::Cargo, &new, TARGET).compare(&[evidence(Suite::Cargo, &old, TARGET)]);
    assert_eq!(
        delta,
        Comparison {
            new: 1,
            ..Comparison::default()
        }
    );
}

#[test]
fn unittest_rejects_ambiguous_incomplete_or_legacy_matches() {
    let block = format!(
        "\n{}\nFAIL: test_x (m.C.test_x)\n{}\nTraceback (most recent call last):\nAssertionError: x",
        "=".repeat(70),
        "-".repeat(70)
    );
    let log = format!(
        "F{block}\n{}\nRan 1 test in 0.001s\n\nFAILED (failures=1)",
        "-".repeat(70)
    );
    let check = || evidence(Suite::Unittest, "", &log);
    let after = evidence(Suite::Unittest, "", &log.replace("0.001s", "3.4s"));
    assert!(after.compare(&[check()]).all_existing());
    assert_eq!(after.compare(&[check(), check()]).unknown, 1);
    let mut baseline = check();
    baseline.report.as_mut().unwrap().scope = Some(Suite::TestsDir);
    assert_eq!(after.compare(&[baseline]).unknown, 1);
    let mut partial = check();
    partial.report.as_mut().unwrap().truncated = true;
    assert_eq!(after.compare(&[partial]).unknown, 1);
    let mut legacy = check();
    legacy.report.as_mut().unwrap().failures = None;
    assert_eq!(after.compare(&[legacy]).unknown, 1);
    let duplicate = format!(
        "F{block}{block}\n{}\nRan 2 tests in 0.001s\n\nFAILED (failures=2)",
        "-".repeat(70)
    );
    assert_eq!(
        evidence(Suite::Unittest, "", &duplicate)
            .compare(&[check()])
            .unknown,
        2
    );
}
