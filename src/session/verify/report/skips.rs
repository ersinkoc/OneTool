//! Names of skipped tests, to tell long-standing skips from new ones. An exact
//! match with the runner's own count is required; anything else stays unknown.
use super::{Counts, Suite, failures::hash};
use std::collections::BTreeMap;

/// Digests of normalized names with their number of occurrences.
pub(in crate::session) type Skips = BTreeMap<String, u32>;

pub(super) fn collect(scope: Suite, counts: &Counts, stdout: &str, stderr: &str) -> Option<Skips> {
    if counts.skipped > super::MAX_FAILURES {
        return None;
    }
    let names = match scope {
        Suite::Cargo => cargo(stdout, stderr)?,
        Suite::Unittest | Suite::TestsDir => unittest(stderr)?,
    };
    if u64::try_from(names.len()) != Ok(counts.skipped) {
        return None;
    }
    let mut skips = Skips::new();
    for name in names {
        *skips.entry(hash(&name)).or_default() += 1;
    }
    Some(skips)
}

/// Every current skip also existed in the reference, at least as often.
pub(super) fn known(current: &Skips, reference: &Skips) -> bool {
    current
        .iter()
        .all(|(name, count)| reference.get(name).is_some_and(|before| count <= before))
}

fn cargo(stdout: &str, stderr: &str) -> Option<Vec<String>> {
    // One header on stderr per libtest block on stdout, in the same order.
    let mut targets = stderr
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("Running ") || line.starts_with("Doc-tests "));
    let mut target = None;
    let mut names = Vec::new();
    for line in stdout.lines() {
        if line.starts_with("running ") {
            target = Some(targets.next()?);
        } else if line.starts_with("test result: ") {
            target = None;
        } else if let Some(target) = target
            && let Some((name, reason)) = line
                .strip_prefix("test ")
                .and_then(|row| row.split_once(" ... ignored"))
            && (reason.is_empty() || reason.starts_with(", "))
        {
            names.push(format!("{}\n{}", binary(target), documented(name)));
        }
    }
    targets.next().is_none().then_some(names)
}

/// Drop the build hash: `Running tests/it.rs (target/debug/deps/it-1c26…)`.
fn binary(target: &str) -> &str {
    match target.trim_end_matches(')').rsplit_once('-') {
        Some((name, id)) if id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()) => name,
        _ => target,
    }
}

/// Drop the position that moves with every edit above: `src/a.rs - f (line 4)`.
fn documented(name: &str) -> String {
    if let Some((item, rest)) = name.rsplit_once(" (line ")
        && let Some((line, kind)) = rest.split_once(')')
        && !line.is_empty()
        && line.bytes().all(|b| b.is_ascii_digit())
    {
        return format!("{item}{kind}");
    }
    name.to_owned()
}

fn unittest(stderr: &str) -> Option<Vec<String>> {
    let mut names = Vec::new();
    let mut previous = "";
    for line in stderr.lines() {
        // Failure details and the summary follow the rows.
        if line.starts_with("======") || line.starts_with("------") {
            break;
        }
        if let Some((name, status)) = line.split_once(" ... ")
            && (status.starts_with("skipped ") || status == "expected failure")
        {
            // A docstring puts the test's ID on the line above its first line.
            // The description is free text, so it never replaces the ID.
            names.push(if test_id(previous) {
                format!("{previous}\n{name}")
            } else if finished(previous) && (test_id(name) || subtest(name)) {
                name.trim_start().to_owned()
            } else {
                return None;
            });
        }
        previous = line;
    }
    Some(names)
}

/// The start of the output or the end of an earlier row. Any other line may be
/// the ID of the next row, whose own line is then only a description.
fn finished(line: &str) -> bool {
    let status = line.split_once(" ... ").map_or(line, |(_, status)| status);
    matches!(
        status,
        "" | "ok" | "FAIL" | "ERROR" | "expected failure" | "unexpected success"
    ) || status.len() < line.len()
        && status.strip_prefix("skipped ").is_some_and(|reason| {
            reason.len() > 1
                && ["'", "\""]
                    .iter()
                    .any(|quote| reason.starts_with(quote) && reason.ends_with(quote))
        })
}

/// `test_a (module.Class.test_a)` or `setUpClass (module.Class)`, nothing else.
fn test_id(line: &str) -> bool {
    line.strip_suffix(')')
        .and_then(|line| line.split_once(" ("))
        .is_some_and(|(name, path)| {
            let word = |s: &str, extra: &[char]| {
                !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || extra.contains(&c))
            };
            word(name, &['_'])
                && word(path, &['_', '.', '<', '>'])
                && (path.contains('.') || name == "setUpModule")
        })
}

/// An indented test ID followed by the parameters of one subtest.
fn subtest(line: &str) -> bool {
    line.strip_prefix("  ")
        .and_then(|line| line.split_once(") "))
        .is_some_and(|(id, _)| test_id(&format!("{id})")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(skipped: u64) -> Counts {
        Counts {
            passed: 1,
            failed: 0,
            skipped,
        }
    }

    #[test]
    fn cargo_names_ignore_hashes_and_doctest_lines_but_not_targets() {
        let read = |hash: &str, line: u32, extra: &str| {
            let stderr = format!(
                "     Running unittests src/lib.rs (target/debug/deps/s-{hash})\n     Running tests/it.rs (target/debug/deps/it-{hash})\n   Doc-tests s\n"
            );
            let stdout = format!(
                "running 1 test\ntest a ... ok\ntest result: ok.\nrunning 2 tests\ntest b ... ignored, why, x\n{extra}test result: ok.\nrunning 1 test\ntest src/lib.rs - f (line {line}) ... ignored\ntest result: ok.\ntest z ... ignored\n"
            );
            (stdout, stderr)
        };
        let skips = |(out, err): (String, String), n| collect(Suite::Cargo, &counts(n), &out, &err);
        let before = skips(read("cfbf7c85f9bb737a", 1, ""), 2).unwrap();
        let after = skips(read("1c268af24bd75d54", 9, ""), 2).unwrap();
        assert_eq!(before, after);
        // `measured` and `filtered out` are counted but never named.
        assert!(skips(read("cfbf7c85f9bb737a", 1, ""), 3).is_none());
        let more = skips(read("cfbf7c85f9bb737a", 1, "test c ... ignored\n"), 3).unwrap();
        assert!(known(&before, &more) && !known(&more, &before));
        // The same name in another binary is a different test.
        let (out, err) = read("cfbf7c85f9bb737a", 1, "");
        let moved = skips((out.clone(), err.replace("tests/it.rs", "tests/two.rs")), 2).unwrap();
        assert!(!known(&moved, &before));
        // Without a header for each block the target is unknown.
        assert!(skips((out, err.replace("   Doc-tests s\n", "")), 2).is_none());
    }

    #[test]
    fn unittest_names_cover_docstrings_subtests_and_repeats() {
        let rows = "test_a (t.A.test_a) ... ok\ntest_b (t.A.test_b)\nDoc. ... skipped 'la ... ok ter'\ntest_c (t.A.test_c) ... expected failure\ntest_d (t.A.test_d) ... \n  test_d (t.A.test_d) (i=0) ... skipped 'sub'\nsetUpClass (t.C) ... skipped 'setup'\n";
        let end = "\n----------------------------------------------------------------------\nRan 4 tests in 0.001s\n\nOK\nx ... skipped 'late'\n";
        let read =
            |text: &str, n| collect(Suite::Unittest, &counts(n), "", &format!("{text}{end}"));
        let before = read(rows, 4).unwrap();
        assert_eq!(before.len(), 4);
        // A reason may change; a renamed, repeated or uncounted skip is not known.
        assert_eq!(read(&rows.replace("setup", "other"), 4).unwrap(), before);
        let renamed = read(&rows.replace("test_c", "test_e"), 4).unwrap();
        assert!(!known(&renamed, &before));
        let twice = read(&format!("{rows}setUpClass (t.C) ... skipped 'x'\n"), 5).unwrap();
        assert!(!known(&twice, &before) && known(&before, &twice));
        assert!(read(rows, 5).is_none() && read(rows, 257).is_none());
    }

    #[test]
    fn a_docstring_never_stands_in_for_the_test_id() {
        let end = "\n----------------------------------------------------------------------\nRan 2 tests in 0.001s\n\nOK\n";
        let read = |rows: &str| collect(Suite::Unittest, &counts(1), "", &format!("{rows}{end}"));
        let before = read("test_b (t.A.test_b)\nCalls the API (slow) ... skipped 'x'\n").unwrap();
        // Another test with the same description is a new skip.
        let other = read("test_c (t.A.test_c)\nCalls the API (slow) ... skipped 'x'\n").unwrap();
        assert!(!known(&other, &before));
        // So is one whose description imitates the ID of an old skip.
        let plain = read("test_b (t.A.test_b) ... skipped 'x'\n").unwrap();
        let posing = read("test_c (t.A.test_c)\ntest_b (t.A.test_b) ... skipped 'x'\n").unwrap();
        assert!(!known(&posing, &plain));
        // A single-line ID counts only below a finished row. An ID line with an
        // unusual end, here followed by a description, must not lend its place.
        for above in [
            "  test_c (t.A.test_c) [msg]",
            "  test_c (t.A.test_c) [msg] (i=0)",
            "  test_c (t.A.test_c) [x\ny ... ok]",
            "  test_c (t.A.test_c) [x\ny ... skipped 'z']",
            "odd\n (t.A.odd)",
            "anything else",
        ] {
            let rows = format!("{above}\ntest_b (t.A.test_b) ... skipped 'x'\n");
            assert!(read(&rows).is_none(), "{above}");
        }
        for above in [
            "",
            "test_a (t.A.test_a) ... ok\n",
            "test_a (t.A.test_a) ... noise\nok\n",
            "test_a (t.A.test_a) ... \n",
            "test_a (t.A.test_a)\nDoc. ... FAIL\n",
        ] {
            let rows = format!("{above}test_b (t.A.test_b) ... skipped 'x'\n");
            assert_eq!(read(&rows).as_ref(), Some(&plain), "{above}");
        }
        // Rows without a recognizable ID stay unknown.
        for row in [
            "Calls the API (slow) ... skipped 'x'\n",
            "  Calls (slow) (i=0) ... skipped 'x'\n",
            "test_a (t.A.test_a) ... ok\nnoise) ... skipped 'x'\n",
            "odd name (t.A.odd name)\ntest_b (t.A.test_b) ... skipped 'x'\n",
        ] {
            assert!(read(row).is_none(), "{row}");
        }
    }
}
