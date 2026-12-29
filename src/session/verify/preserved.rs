//! Replay only changed, independent test targets in Shell's disposable checks.
//! A passing aggregate alone is not evidence that the original cases ran.
mod target;
#[cfg(test)]
mod tests;
use super::report::failures::case;
use super::{Evidence, KnownSkips, Outcome, Project, Report, Shell, Suite, progress};
use crate::{project::review::changed_tests, shell::CommandOutput};
use serde::{Deserialize, Serialize};
use target::Target;

// Bound container starts and checkpoint growth even on mass removal.
const MAX_TARGETS: usize = 8;

#[derive(Serialize, Deserialize)]
pub(in crate::session) struct Preserved {
    snapshot: String,
    // None means no reliable baseline, never a synthetic target count.
    required: Option<usize>,
    pub(in crate::session) checks: Vec<Evidence>,
}

impl Preserved {
    pub(in crate::session) fn summary(&self) -> &'static str {
        self.status(&self.snapshot)
    }

    pub(in crate::session) fn current(&self, hash: &str) -> bool {
        self.snapshot == hash && self.checks.iter().all(|e| e.snapshot == hash)
    }

    pub(in crate::session) fn status(&self, hash: &str) -> &'static str {
        if !self.current(hash) {
            return "unavailable";
        }
        if self.checks.iter().any(|e| e.outcome == Outcome::Assertion) {
            return "failed";
        }
        let mut commands = std::collections::BTreeSet::new();
        if self.required != Some(self.checks.len())
            || !self.checks.iter().all(|e| {
                e.outcome == Outcome::Passed
                    && e.report.as_ref().is_some_and(|r| {
                        r.proves_preserved_pass(&e.check)
                            && r.command.as_ref().is_some_and(|c| commands.insert(c))
                    })
            })
        {
            return "unavailable";
        }
        if self.checks.is_empty() {
            "not applicable"
        } else {
            "passed"
        }
    }

    /// A suite whose replay only lacks the reference for its skipped tests.
    pub(in crate::session) fn unknown_skips(&self, known: &[KnownSkips]) -> Option<Suite> {
        self.checks
            .iter()
            .filter(|check| check.only_skips())
            .filter_map(|check| check.report.as_ref()?.scope())
            .find(|suite| !known.iter().any(|(known, _)| known == suite))
    }

    pub(in crate::session) fn missing(snapshot: String) -> Self {
        Self {
            snapshot,
            required: None,
            checks: Vec::new(),
        }
    }

    pub(in crate::session) async fn run(
        shell: &mut Shell,
        before: Option<&Project>,
        current: &Project,
        seconds: u64,
        suites: &[Suite],
        (baseline, known): (&[Evidence], &[KnownSkips]),
        snapshot: String,
    ) -> Self {
        let Some(before) = before else {
            return Self::missing(snapshot);
        };
        let Ok(paths) = changed_tests(before, current) else {
            return Self::missing(snapshot);
        };
        let mut result = Self {
            snapshot,
            required: Some(paths.len()),
            checks: Vec::new(),
        };
        for path in paths {
            if result.checks.len() == MAX_TARGETS {
                break;
            }
            let Ok(Some(old)) = before.manifest(path) else {
                continue;
            };
            let Ok(new) = current.manifest(path) else {
                continue;
            };
            let Some(copy) = current.with_original_test(before, path) else {
                continue;
            };
            let new = new.as_deref().unwrap_or_default();
            let Some(target) = Target::select(path, &old, new, suites, &copy) else {
                continue;
            };
            let output = progress::watch(
                "Preserved regression",
                shell.check_output(&target.command, &copy, seconds),
            )
            .await;
            let Ok(output) = output else { break };
            let check = target.evidence(output, baseline, known, &result.snapshot);
            result.checks.push(check);
        }
        result
    }
}

impl Target {
    fn evidence(
        &self,
        output: CommandOutput,
        baseline: &[Evidence],
        known: &[KnownSkips],
        snapshot: &str,
    ) -> Evidence {
        let (mut report, mut outcome) = Report::read(Some(self.suite), &output);
        // The same rule as for the whole suite, never a skip only seen here.
        let before = known.iter().find(|(suite, _)| *suite == self.suite);
        if report.only_skips() && report.accept_skips(before.and_then(|(_, s)| s.as_ref())) {
            outcome = Outcome::Passed;
        }
        let outcome = if matches!(outcome, Outcome::Passed | Outcome::Assertion)
            && self.confirmed(&output, &report)
        {
            outcome
        } else {
            Outcome::Skipped
        };
        let check = self.suite.reason();
        if let Some(old) = baseline
            .iter()
            .find(|e| e.check == check)
            .and_then(|e| e.report.as_ref())
        {
            report.confirm_passes(&output.stdout, &output.stderr, old);
        }
        report.command = Some(self.command.clone());
        // Never feed the restored source or a traceback containing it to the model.
        let diagnostic = if outcome == Outcome::Assertion {
            format!(
                "Preserved regression failed in {}. Fix the implementation, not the tests.",
                progress::snippet(&self.path, 180)
            )
        } else {
            String::new()
        };
        Evidence {
            snapshot: snapshot.into(),
            check: check.into(),
            outcome,
            diagnostic,
            report: Some(report),
        }
    }

    fn confirmed(&self, output: &CommandOutput, report: &Report) -> bool {
        let cargo = self.suite == Suite::Cargo;
        let rows = if cargo {
            let mut runs = output
                .stderr
                .lines()
                .filter_map(|s| s.trim().strip_prefix("Running "));
            if !runs
                .next()
                .is_some_and(|s| s.starts_with(&format!("{} (", self.runner)))
                || runs.next().is_some()
                || output
                    .stdout
                    .lines()
                    .filter(|l| l.starts_with("running "))
                    .count()
                    != 1
            {
                return false;
            }
            &output.stdout
        } else {
            &output.stderr
        };
        // A named row in a diagnostic or after the summary is not a result.
        let rows = if cargo {
            let Some((_, block)) = rows.split_once("running ") else {
                return false;
            };
            let Some((body, _)) = block.split_once("\ntest result: ") else {
                return false;
            };
            body.split("\nfailures:\n").next().unwrap_or_default()
        } else {
            let Some((body, _)) = rows.split_once(
                "\n----------------------------------------------------------------------\nRan ",
            ) else {
                return false;
            };
            body.split("\n======================================================================\n")
                .next()
                .unwrap_or_default()
        };
        let mut missing = self.cases.clone();
        let mut failed = 0;
        let mut skipped = 0;
        for line in rows.lines() {
            let Some((name, status)) = line.rsplit_once(" ... ") else {
                continue;
            };
            let name = if cargo {
                case(name.strip_prefix("test ").unwrap_or_default())
            } else {
                name
            };
            if !missing.remove(name) {
                return false;
            }
            match (cargo, status) {
                (_, "ok") => (),
                (true, "FAILED") => failed += 1,
                (false, "FAIL") if report.identifies_failure(name) => failed += 1,
                (true, status)
                    if report.known_skips()
                        && (status == "ignored" || status.starts_with("ignored, ")) =>
                {
                    skipped += 1
                }
                (false, status)
                    if report.known_skips()
                        && (status == "expected failure" || status.starts_with("skipped ")) =>
                {
                    skipped += 1
                }
                _ => return false,
            }
        }
        missing.is_empty()
            && report.consistent(
                self.suite,
                self.cases.len() - failed - skipped,
                failed,
                skipped,
            )
    }
}
