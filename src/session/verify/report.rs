//! Parse bounded runner output, not the combined tool preview. Unknown or
//! contradictory summaries are not proof that the required suite passed.
pub(super) mod failures;
mod skips;
pub(in crate::session) use skips::Skips;

use super::{Outcome, Suite};
use crate::shell::CommandOutput;
use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct Counts {
    passed: u64,
    failed: u64,
    skipped: u64,
}

#[derive(Serialize, Deserialize)]
pub(in crate::session) struct Report {
    scope: Option<Suite>, // None is a manual command, never a required suite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::session) command: Option<String>,
    exit_code: Option<i32>,
    duration_ms: u64,
    complete: bool,
    truncated: bool,
    counts: Option<Counts>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    failures: Option<failures::Failures>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    confirmed_passes: std::collections::BTreeSet<String>,
    // Every skipped test was already skipped before the pending edits.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    known_skips: bool,
    // Only for comparing this run; the plan keeps the reference.
    #[serde(skip)]
    skips: Option<Skips>,
}

// Above this many failing tests a repair round keeps counts only, so a
// comparison reads as unknown instead of growing the checkpoint.
const ROUND_FAILURES: usize = 128;
// The same bound for one check: beyond it, compare as unknown.
const MAX_FAILURES: u64 = 256;

impl Report {
    /// The part a repair round keeps: no command and no pass list.
    pub(super) fn for_round(&self) -> Self {
        Self {
            scope: self.scope,
            command: None,
            exit_code: self.exit_code,
            duration_ms: self.duration_ms,
            complete: self.complete,
            truncated: self.truncated,
            counts: self.counts.clone(),
            failures: self
                .failures
                .as_ref()
                .filter(|f| f.len() <= ROUND_FAILURES)
                .cloned(),
            confirmed_passes: Default::default(),
            known_skips: self.known_skips,
            skips: None,
        }
    }

    pub(super) fn skips(&self) -> Option<&Skips> {
        self.skips.as_ref()
    }

    pub(super) fn scope(&self) -> Option<Suite> {
        self.scope
    }

    pub(super) fn known_skips(&self) -> bool {
        self.known_skips
    }

    pub(super) fn accept_skips(&mut self, before: Option<&Skips>) -> bool {
        self.known_skips = self
            .skips
            .as_ref()
            .zip(before)
            .is_some_and(|(now, before)| skips::known(now, before));
        self.known_skips
    }

    /// Nothing but skipped tests, all named, keeps this run from passing.
    pub(super) fn only_skips(&self) -> bool {
        self.passes_with_skips() && self.skips.is_some()
    }

    pub(super) fn passes_with_skips(&self) -> bool {
        self.complete
            && self.exit_code == Some(0)
            && self
                .counts
                .as_ref()
                .is_some_and(|c| c.passed > 0 && c.failed == 0 && c.skipped > 0)
    }

    pub(in crate::session) fn counts(&self) -> serde_json::Value {
        serde_json::json!(self.counts)
    }

    pub(super) fn read(scope: Option<Suite>, result: &CommandOutput) -> (Self, Outcome) {
        let counts = if result.truncated {
            None
        } else {
            match scope {
                Some(Suite::Cargo) => cargo(&result.stdout),
                Some(Suite::Unittest | Suite::TestsDir) => unittest(&result.stderr),
                // Keep recognizable test summaries for manual checks, without
                // assigning them the scope of a required suite.
                None => cargo(&result.stdout).or_else(|| unittest(&result.stderr)),
            }
        };
        let exit_code = result.status.code();
        let complete =
            !result.truncated && exit_code.is_some() && (scope.is_none() || counts.is_some());
        let failures = scope.zip(counts.as_ref()).and_then(|(suite, counts)| {
            failures::collect(suite, counts.failed, &result.stdout, &result.stderr)
        });
        let skips = scope
            .zip(counts.as_ref())
            .and_then(|(suite, c)| skips::collect(suite, c, &result.stdout, &result.stderr));
        let report = Self {
            command: None,
            confirmed_passes: Default::default(),
            known_skips: false,
            skips,
            failures,
            scope,
            exit_code,
            duration_ms: u64::try_from(result.duration.as_millis()).unwrap_or(u64::MAX),
            complete,
            truncated: result.truncated,
            counts,
        };
        let outcome = report.classify(&result.stderr);
        (report, outcome)
    }

    pub(in crate::session) fn proves_pass(&self, suite: Suite) -> bool {
        self.scope == Some(suite)
            && self.complete
            && !self.truncated
            && self.exit_code == Some(0)
            && self.counts.is_some()
            && self.classify("") == Outcome::Passed
    }

    pub(super) fn proves_preserved_pass(&self, check: &str) -> bool {
        self.scope
            .is_some_and(|s| s.reason() == check && self.proves_pass(s))
            && (self.known_skips || self.identified().is_some())
    }

    pub(super) fn consistent(
        &self,
        suite: Suite,
        passed: usize,
        failed: usize,
        skipped: usize,
    ) -> bool {
        self.scope == Some(suite)
            && (self.known_skips || self.identified().is_some())
            && self.counts.as_ref().is_some_and(|c| {
                usize::try_from(c.passed) == Ok(passed)
                    && usize::try_from(c.failed) == Ok(failed)
                    && usize::try_from(c.skipped) == Ok(skipped)
            })
            && self.exit_code
                == Some(match (failed, suite) {
                    (0, _) => 0,
                    (_, Suite::Cargo) => 101,
                    _ => 1,
                })
    }

    fn classify(&self, stderr: &str) -> Outcome {
        if self.exit_code != Some(0) {
            // Python 3.12+ returns 5 when discovery finds no tests.
            if self.exit_code == Some(5)
                && matches!(self.scope, Some(Suite::Unittest | Suite::TestsDir))
                && self.counts.as_ref() == Some(&Counts::default())
            {
                return Outcome::Skipped;
            }
            if matches!(self.exit_code, Some(126 | 127)) {
                return Outcome::Environment;
            }
            if let Some(reason) = stderr.lines().find_map(diagnostic) {
                return reason;
            }
            return if self.counts.as_ref().is_some_and(|c| c.failed > 0) {
                Outcome::Assertion
            } else {
                Outcome::Failed
            };
        }
        if !self.complete {
            return Outcome::Skipped;
        }
        match &self.counts {
            Some(c) if c.passed == 0 || c.failed != 0 || (c.skipped != 0 && !self.known_skips) => {
                Outcome::Skipped
            }
            _ => Outcome::Passed,
        }
    }

    pub(super) fn summary(&self) -> String {
        let exit = self
            .exit_code
            .map_or_else(|| "signal".to_owned(), |code| code.to_string());
        let mut line = format!("  |  exit {exit}  |  {} ms", self.duration_ms);
        if let Some(c) = &self.counts {
            line.push_str(&format!(
                "  |  {} passed, {} failed, {} skipped",
                c.passed, c.failed, c.skipped
            ));
        }
        if !self.complete {
            line.push_str(if self.truncated {
                "  |  truncated"
            } else {
                "  |  incomplete"
            });
        }
        line
    }
}

// Only examine diagnostic lines on nonzero exits, never names of passing tests.
fn diagnostic(line: &str) -> Option<Outcome> {
    let line = line.trim_start();
    let message = line.strip_prefix("error: ").unwrap_or(line);
    if [
        "no matching package named ",
        "failed to get `",
        "failed to download ",
        "failed to load source for dependency ",
        "failed to select a version for ",
        "attempting to make an HTTP request",
        "ModuleNotFoundError:",
        "ImportError: No module named",
    ]
    .iter()
    .any(|prefix| message.starts_with(prefix))
    {
        Some(Outcome::Dependency)
    } else if message == "command not found"
        || message.ends_with(": command not found")
        || message.starts_with("rustc ") && message.contains("is not supported")
        || message.starts_with("PermissionError:")
        || message.starts_with("No space left on device")
        || message.ends_with(": Permission denied")
        || message.contains("(os error 28)")
    {
        Some(Outcome::Environment)
    } else if line.starts_with("error[E")
        || message.starts_with("could not compile")
        || line.starts_with("error: expected ")
        || line.starts_with("SyntaxError:")
        || line.starts_with("IndentationError:")
    {
        Some(Outcome::Compilation)
    } else if line.starts_with("AssertionError:") || line.starts_with("assertion failed") {
        Some(Outcome::Assertion)
    } else {
        None
    }
}

// Cargo emits one libtest block per target, including zero-test doc targets.
fn cargo(stdout: &str) -> Option<Counts> {
    let mut total = Counts::default();
    let mut running = None;
    let mut seen = false;
    for line in stdout.lines() {
        if let Some(header) = line.strip_prefix("running ") {
            let n = test_count(header)?;
            if running.replace(n).is_some() {
                return None;
            }
            continue;
        }
        let Some(row) = line.strip_prefix("test result: ") else {
            continue;
        };
        let (status, rest) = row.split_once(". ")?;
        let mut fields = rest.split("; ");
        let mut number = |suffix: &str| fields.next()?.strip_suffix(suffix)?.parse::<u64>().ok();
        let passed = number(" passed")?;
        let failed = number(" failed")?;
        let ignored = number(" ignored")?;
        let measured = number(" measured")?;
        let filtered = number(" filtered out")?;
        if status != (if failed == 0 { "ok" } else { "FAILED" })
            || running.take()?
                != passed
                    .checked_add(failed)?
                    .checked_add(ignored)?
                    .checked_add(measured)?
            || !seconds(fields.next()?.strip_prefix("finished in ")?)
            || fields.next().is_some()
        {
            return None;
        }
        total.passed = total.passed.checked_add(passed)?;
        total.failed = total.failed.checked_add(failed)?;
        total.skipped = total
            .skipped
            .checked_add(ignored)?
            .checked_add(measured)?
            .checked_add(filtered)?;
        seen = true;
    }
    (seen && running.is_none()).then_some(total)
}

fn test_count(text: &str) -> Option<u64> {
    let (n, unit) = text.split_once(' ')?;
    let count = n.parse().ok()?;
    (unit == if count == 1 { "test" } else { "tests" }).then_some(count)
}

fn seconds(text: &str) -> bool {
    text.strip_suffix('s')
        .is_some_and(|s| s.parse::<f64>().is_ok_and(|n| n.is_finite() && n >= 0.0))
}

// unittest writes its terminal summary to stderr. Do not combine a count from
// one report with OK from a different one or accept unknown result categories.
fn unittest(stderr: &str) -> Option<Counts> {
    let mut lines = stderr.lines().rev().filter(|s| !s.is_empty());
    let final_line = lines.next()?;
    let (header, time) = lines.next()?.strip_prefix("Ran ")?.split_once(" in ")?;
    let ran = test_count(header)?;
    if !seconds(time) || lines.any(|l| l.starts_with("Ran ")) {
        return None;
    }
    let (status, details) = match final_line.split_once(" (") {
        Some((status, details)) => (status, Some(details.strip_suffix(')')?)),
        None => (final_line, None),
    };
    let mut counts = Counts {
        passed: ran,
        ..Counts::default()
    };
    let mut seen = std::collections::BTreeSet::new();
    if let Some(details) = details {
        for entry in details.split(", ") {
            let (kind, n) = entry.split_once('=')?;
            let n = n.parse::<u64>().ok()?;
            if n == 0 || !seen.insert(kind) {
                return None;
            }
            counts.passed = counts.passed.checked_sub(n)?;
            match kind {
                "skipped" | "expected failures" => counts.skipped += n,
                "failures" | "errors" | "unexpected successes" => counts.failed += n,
                _ => return None,
            }
        }
    }
    match status {
        "OK" if counts.failed == 0 => Some(counts),
        "NO TESTS RAN" if ran == 0 => Some(counts),
        "FAILED" if counts.failed > 0 => Some(counts),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASS: &str = "running 1 test\ntest skipped_in_name ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s";

    fn outcome(scope: Suite, counts: Option<Counts>, exit: i32, stderr: &str) -> Outcome {
        Report {
            command: None,
            scope: Some(scope),
            exit_code: Some(exit),
            duration_ms: 1,
            complete: counts.is_some(),
            truncated: false,
            failures: None,
            confirmed_passes: Default::default(),
            known_skips: false,
            skips: None,
            counts,
        }
        .classify(stderr)
    }

    #[test]
    fn exit_zero_alone_is_not_suite_evidence() {
        let check = |text: &str| outcome(Suite::Cargo, cargo(text), 0, "");
        assert_eq!(check(PASS), Outcome::Passed);
        let empty = "running 0 tests\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s";
        let ignored = empty
            .replace("0 tests", "1 test")
            .replace("0 ignored", "1 ignored");
        assert_eq!(check(empty), Outcome::Skipped);
        assert_eq!(check(&format!("{PASS}\n{empty}")), Outcome::Passed);
        assert_eq!(check(&format!("{PASS}\n{ignored}")), Outcome::Skipped);
        for malformed in [
            String::new(),
            PASS.replace("1 passed", "2 passed"),
            PASS.replace("0.01s", "NaNs"),
            format!("{PASS}\nrunning 1 test"),
            format!("{PASS}\ntest result: ok. 2 passed"),
        ] {
            assert_eq!(check(&malformed), Outcome::Skipped);
        }
        assert_eq!(outcome(Suite::Cargo, cargo(PASS), 1, ""), Outcome::Failed);
        for (msg, expected) in [
            ("command not found", Outcome::Environment),
            ("error[E0308]: mismatched types", Outcome::Compilation),
            (
                "error: no matching package named `foo` found",
                Outcome::Dependency,
            ),
            ("assertion failed", Outcome::Assertion),
        ] {
            assert_eq!(outcome(Suite::Cargo, None, 1, msg), expected);
        }
    }

    #[test]
    fn discovery_requires_a_consistent_terminal_report() {
        let parse = |suffix: &str| unittest(&format!("Ran 3 tests in 0.001s\n\n{suffix}\n"));
        assert_eq!(
            parse("FAILED (failures=1, errors=1, skipped=1)"),
            Some(Counts {
                passed: 0,
                failed: 2,
                skipped: 1
            })
        );
        for scope in [Suite::Unittest, Suite::TestsDir] {
            assert_eq!(outcome(scope, parse("OK"), 0, ""), Outcome::Passed);
            assert_eq!(
                outcome(scope, parse("OK (skipped=1)"), 0, ""),
                Outcome::Skipped
            );
            assert_eq!(
                outcome(scope, unittest("Ran 0 tests in 0s\nNO TESTS RAN"), 5, ""),
                Outcome::Skipped
            );
            assert_eq!(
                outcome(
                    scope,
                    parse("FAILED (errors=1)"),
                    1,
                    "ModuleNotFoundError: missing"
                ),
                Outcome::Dependency
            );
        }
        for invalid in [
            "OK (skipped=4)",
            "OK (errors=1)",
            "OK (unknown=1)",
            "FAILED",
            "OK\nRan 1 test in 0s\nOK",
            "OK\ntrailing log",
        ] {
            assert_eq!(parse(invalid), None, "{invalid}");
        }
    }
}
