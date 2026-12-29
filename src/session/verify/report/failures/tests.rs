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
            known_skips: false,
            skips: None,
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
    // Changing the import root renames cases; a rename is neither match nor pass.
    let renamed = evidence(Suite::Unittest, "", &log.replace("m.C", "tests.m.C"));
    for (before, after) in [(check(), &renamed), (renamed.for_round(), &after)] {
        let delta = after.compare(&[before]);
        assert_eq!((delta.new, delta.unknown), (1, 1));
        assert_eq!((delta.existing, delta.resolved), (0, 0));
    }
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

#[test]
fn too_many_failures_compare_as_unknown_and_store_no_identities() {
    for (count, kept) in [(256, true), (257, false)] {
        let names: Vec<_> = (0..count).map(|i| format!("t{i}")).collect();
        let tests: Vec<_> = names.iter().map(String::as_str).collect();
        let failing: Vec<_> = tests.iter().map(|name| (*name, "x")).collect();
        let check = || run_of(&tests, &failing);
        assert_eq!(check().report.unwrap().failures.is_some(), kept, "{count}");
        let delta = check().compare(&[check()]);
        assert_eq!(delta.all_existing(), kept, "{count}");
        assert_eq!(delta.unknown, if kept { 0 } else { count });
    }
}

// A cargo run of tests a, b and c where `failing` lists (name, assertion).
fn round(failing: &[(&str, &str)]) -> Evidence {
    run_of(&["a", "b", "c"], failing)
}

fn run_of(tests: &[&str], failing: &[(&str, &str)]) -> Evidence {
    let total = tests.len();
    let mut rows = String::new();
    let mut blocks = String::new();
    let mut names = String::new();
    for &test in tests {
        match failing.iter().find(|(name, _)| *name == test) {
            Some((_, reason)) => {
                rows.push_str(&format!("test {test} ... FAILED\n"));
                blocks.push_str(&format!(
                    "\n---- {test} stdout ----\n\nthread '{test}' (7) panicked at src/lib.rs:3:2:\nassertion failed: {reason}\n"
                ));
                names.push_str(&format!("    {test}\n"));
            }
            None => rows.push_str(&format!("test {test} ... ok\n")),
        }
    }
    let failed = failing.len();
    let log = if failed == 0 {
        format!(
            "running {total} tests\n{rows}\ntest result: ok. {total} passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s"
        )
    } else {
        format!(
            "running {total} tests\n{rows}\nfailures:\n{blocks}\nfailures:\n{names}\ntest result: FAILED. {} passed; {failed} failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s",
            total - failed
        )
    };
    evidence(Suite::Cargo, &log, TARGET)
}

#[test]
fn repair_round_trends_compare_identities_not_counts() {
    let a = ("a", "x");
    let b = ("b", "x");
    let c = ("c", "x");
    let cases = [
        (vec![a, b], vec![a], Trend::Decreasing),
        (vec![a], vec![], Trend::Decreasing),
        (vec![a], vec![a], Trend::Unchanged),
        (vec![a], vec![("a", "y")], Trend::Changed),
        (vec![a], vec![a, b], Trend::Growing),
        // One fixed, one broken: same count, but not "no progress".
        (vec![a, b], vec![a, c], Trend::Mixed),
        (vec![b], vec![c], Trend::Mixed),
    ];
    for (before, after, expected) in cases {
        assert_eq!(
            round(&after).trend(&round(&before)),
            expected,
            "{before:?} -> {after:?}"
        );
    }
    // Evidence that cannot be compared is never progress or a stall.
    let previous = round(&[a, b]);
    let mut truncated = round(&[a]);
    truncated.report.as_mut().unwrap().truncated = true;
    let mut legacy = round(&[a]);
    legacy.report.as_mut().unwrap().failures = None;
    let mut other_scope = round(&[a]);
    other_scope.report.as_mut().unwrap().scope = Some(Suite::Unittest);
    let mut other_check = round(&[a]);
    other_check.check = "manual".into();
    // A deleted test also leaves fewer failures.
    let mut shrunk = round(&[a]);
    shrunk
        .report
        .as_mut()
        .unwrap()
        .counts
        .as_mut()
        .unwrap()
        .passed = 0;
    for current in [truncated, legacy, other_scope, other_check] {
        assert_eq!(current.trend(&previous), Trend::Unknown);
        assert_eq!(previous.trend(&current), Trend::Unknown);
    }
    // Blocked rounds stay unknown even with identities that would compare.
    for outcome in [Outcome::Dependency, Outcome::Environment] {
        for failing in [vec![a, b], vec![a], vec![a, b, c]] {
            let mut blocked = round(&failing);
            blocked.outcome = outcome;
            assert_eq!(blocked.trend(&previous), Trend::Unknown);
            assert_eq!(previous.trend(&blocked), Trend::Unknown);
        }
    }
    // Running more tests than before is comparable; running fewer is not.
    assert_eq!(shrunk.trend(&previous), Trend::Unknown);
    assert_eq!(previous.trend(&shrunk), Trend::Growing);
    // Known limit: no pass evidence backs a disappearance, so renaming a
    // failing test (b to d) while the run count stays equal reads as progress.
    assert_eq!(
        run_of(&["a", "c", "d"], &[a]).trend(&previous),
        Trend::Decreasing
    );
}

#[test]
fn a_kept_round_compares_like_its_evidence_up_to_the_failure_cap() {
    let (one, two) = (round(&[("a", "x")]), round(&[("a", "x"), ("b", "x")]));
    let kept = two.for_round();
    assert_eq!(kept.trend(&one.for_round()), two.trend(&one));
    assert_eq!(kept.trend(&two), Trend::Unchanged);
    let names: Vec<_> = (0..129).map(|n| format!("t{n}")).collect();
    let failing: Vec<_> = names.iter().map(|n| (n.as_str(), "x")).collect();
    let tests: Vec<_> = names.iter().map(String::as_str).collect();
    let at_cap = run_of(&tests, &failing[..128]);
    assert_eq!(at_cap.for_round().trend(&at_cap), Trend::Unchanged);
    let over = run_of(&tests, &failing);
    assert_eq!(over.trend(&over), Trend::Unchanged);
    assert_eq!(over.for_round().trend(&over), Trend::Unknown);
    assert!(over.for_round().report.unwrap().counts.is_some());
}

#[test]
fn identity_stop_trades_late_fixes_for_repair_calls() {
    use crate::session::workflow::{MAX_REPAIRS, REPAIR_CALLS, REPAIR_SECONDS};
    // Both policies get the same hard limits: MAX_REPAIRS rounds, each using
    // an equal share of REPAIR_CALLS and REPAIR_SECONDS. trace[0] is the first
    // verification; trace[n] follows repair n on a new snapshot.
    let rounds = usize::from(MAX_REPAIRS);
    let calls = REPAIR_CALLS / MAX_REPAIRS;
    let seconds = REPAIR_SECONDS / u64::from(MAX_REPAIRS);
    // Returns (verified, false stop, repair calls spent, wasted calls).
    // Wasted calls are repair calls in a task that ends unverified. A false
    // stop ends unverified although a later round within the limits passes.
    let run = |trace: &[Evidence], identity: bool| {
        assert_eq!(trace.len(), rounds + 1);
        let passed = |e: &Evidence| e.outcome == Outcome::Passed;
        let (mut spent, mut time) = (0, 0);
        let mut n = 0;
        while !passed(&trace[n]) && n < rounds {
            let stalled = n > 0
                && matches!(
                    trace[n].trend(&trace[n - 1]),
                    Trend::Unchanged | Trend::Growing
                );
            if identity && stalled {
                break;
            }
            n += 1;
            spent += calls;
            time += seconds;
        }
        assert!(spent <= REPAIR_CALLS && time <= REPAIR_SECONDS);
        let verified = passed(&trace[n]);
        let false_stop = !verified && trace[n..].iter().any(passed);
        (
            verified,
            false_stop,
            spent,
            if verified { 0 } else { spent },
        )
    };
    let (a, a2, b, c) = (("a", "x"), ("a", "y"), ("b", "x"), ("c", "x"));
    type Sets<'a> = [&'a [(&'a str, &'a str)]; 3];
    let traces: [(&str, Sets, _, _); 7] = [
        (
            "decreasing",
            [&[a, b, c], &[a], &[]],
            (true, false, 8, 0),
            (true, false, 8, 0),
        ),
        (
            "fixed first",
            [&[a], &[], &[]],
            (true, false, 4, 0),
            (true, false, 4, 0),
        ),
        (
            "unchanged",
            [&[a], &[a], &[a]],
            (false, false, 8, 8),
            (false, false, 4, 4),
        ),
        (
            "growing",
            [&[a], &[a, b], &[a, b, c]],
            (false, false, 8, 8),
            (false, false, 4, 4),
        ),
        (
            "unchanged, then fixed",
            [&[a], &[a], &[]],
            (true, false, 8, 0),
            (false, true, 4, 4),
        ),
        (
            "growing, then fixed",
            [&[a], &[a, b], &[]],
            (true, false, 8, 0),
            (false, true, 4, 4),
        ),
        (
            "changed, then fixed",
            [&[a], &[a2], &[]],
            (true, false, 8, 0),
            (true, false, 8, 0),
        ),
    ];
    for (name, sets, snapshot, identity) in traces {
        let trace: Vec<_> = sets.iter().map(|s| round(s)).collect();
        assert_eq!(run(&trace, false), snapshot, "snapshot policy: {name}");
        assert_eq!(run(&trace, true), identity, "identity policy: {name}");
    }
    // An incomparable middle round never stops the identity policy.
    let mut trace: Vec<_> = [&[a][..], &[a], &[]].iter().map(|s| round(s)).collect();
    trace[1].report.as_mut().unwrap().truncated = true;
    assert_eq!(run(&trace, true), (true, false, 8, 0));
}

// Taken from cargo 1.99.1; the row carries a mode that the failure block omits.
const MODES: &str = "running 2 tests\ntest quiet - should panic ... FAILED\ntest calc ... FAILED\n\nfailures:\n\n---- quiet stdout ----\nnote: test did not panic as expected at src/lib.rs:9:8\n---- calc stdout ----\n\nthread 'calc' (17) panicked at src/lib.rs:3:2:\nassertion failed: x\n\nfailures:\n    calc\n    quiet\n\ntest result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s";

#[test]
fn cargo_should_panic_rows_match_their_failure_blocks() {
    let baseline = [evidence(Suite::Cargo, MODES, TARGET)];
    let same = evidence(Suite::Cargo, MODES, TARGET).compare(&baseline);
    assert_eq!((same.existing, same.unknown), (2, 0));
    let out = "running 2 tests\ntest quiet - should panic ... ok\ntest calc ... ok\ntest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s";
    let mut fixed = evidence(Suite::Cargo, out, TARGET);
    let old = baseline[0].report.as_ref().unwrap();
    let report = fixed.report.as_mut().unwrap();
    report.confirm_passes(out, TARGET, old);
    let delta = fixed.compare(&baseline);
    assert_eq!((delta.resolved, delta.unknown), (2, 0));
    // A row whose block is missing still leaves the run unidentified.
    let odd = MODES.replace("---- quiet stdout", "---- other stdout");
    assert_eq!(
        evidence(Suite::Cargo, &odd, TARGET)
            .compare(&baseline)
            .unknown,
        2
    );
}

#[test]
fn cargo_doctests_have_their_own_target() {
    let headers = format!("{TARGET}\n   Doc-tests sample\n");
    let doc = |status: &str, tail: &str| {
        format!(
            "{PASS}\n\nrunning 2 tests\ntest src/lib.rs - f (line 4) - compile fail ... ok\ntest src/lib.rs - f (line 1) ... {status}\n{tail}"
        )
    };
    let ok = doc(
        "ok",
        "\ntest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s",
    );
    let failed = |thread: u32| {
        doc(
            "FAILED",
            &format!(
                "\nfailures:\n\n---- src/lib.rs - f (line 1) stdout ----\nTest executable failed (exit status: 101).\n\nstderr:\n\nthread 'main' ({thread}) panicked at src/lib.rs:5:1:\nassertion failed: x\n\n\n\nfailures:\n    src/lib.rs - f (line 1)\n\ntest result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.26s"
            ),
        )
    };
    // A passing doctest does not hide that a failing test now passes.
    let unit = [evidence(Suite::Cargo, FAIL, TARGET)];
    let doctest = [evidence(Suite::Cargo, &failed(106), &headers)];
    for baseline in [&unit, &doctest] {
        let mut fixed = evidence(Suite::Cargo, &ok, &headers);
        fixed.report.as_mut().unwrap().confirm_passes(
            &ok,
            &headers,
            baseline[0].report.as_ref().unwrap(),
        );
        let delta = fixed.compare(baseline);
        assert_eq!((delta.resolved, delta.unknown), (1, 0));
    }
    assert!(
        evidence(Suite::Cargo, &failed(155), &headers)
            .compare(&doctest)
            .all_existing()
    );
}
