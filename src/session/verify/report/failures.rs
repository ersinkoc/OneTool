//! Failure identity is local evidence, never inferred from the 2 KiB repair preview.
use super::{Report, Suite};
use crate::session::verify::{Evidence, Outcome};
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

// Both keys and values are digests: don't persist additional untrusted log text.
pub(super) type Failures = BTreeMap<String, String>;

#[derive(Default, Debug, PartialEq, Eq)]
pub(in crate::session) struct Comparison {
    new: usize,
    existing: usize,
    resolved: usize,
    unknown: usize,
}

impl Comparison {
    pub(in crate::session) fn all_existing(&self) -> bool {
        self.existing > 0 && self.new == 0 && self.unknown == 0
    }

    pub(in crate::session) fn summary(&self) -> String {
        format!(
            "Failures: {} new, {} existing, {} resolved, {} unknown",
            self.new, self.existing, self.resolved, self.unknown
        )
    }
}

/// How one check's identified failures moved between two repair rounds.
/// `confirmed_passes` only covers baseline failures, so rounds compare
/// identity sets directly and refuse when the suite may have shrunk.
/// Measurement only: repair decisions still use snapshot freshness.
#[cfg(test)]
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(in crate::session) enum Trend {
    /// Strictly fewer failures, all of them already failing before. Not
    /// pass evidence: a renamed or replaced failing test also disappears.
    Decreasing,
    /// Same tests failing with the same normalized diagnostics.
    Unchanged,
    /// Same tests failing, at least one with a different diagnostic.
    Changed,
    /// New failures and none gone.
    Growing,
    /// Some failures gone and others new.
    Mixed,
    /// A blocked round, missing, ambiguous or incomplete evidence, a different
    /// check or scope, or fewer tests run. Never counts as progress or a stall.
    Unknown,
}

#[cfg(test)]
impl Evidence {
    pub(in crate::session) fn trend(&self, previous: &Self) -> Trend {
        // A blocked check says nothing about the repair, even when every test
        // ran and the failures could be compared.
        let blocked = |e: &Self| matches!(e.outcome, Outcome::Dependency | Outcome::Environment);
        if blocked(previous) || blocked(self) {
            return Trend::Unknown;
        }
        let (Some(a), Some(b)) = (&previous.report, &self.report) else {
            return Trend::Unknown;
        };
        let ran = |r: &Report| r.counts.as_ref().map(|c| c.passed.saturating_add(c.failed));
        if previous.check != self.check
            || a.scope != b.scope
            || !a.scope.is_some_and(|s| s.reason() == self.check)
            || ran(b) < ran(a)
        {
            return Trend::Unknown;
        }
        let (Some(before), Some(after)) = (a.identified(), b.identified()) else {
            return Trend::Unknown;
        };
        let added = after.keys().filter(|id| !before.contains_key(*id)).count();
        let gone = before.keys().filter(|id| !after.contains_key(*id)).count();
        match (added, gone) {
            (0, 0) if after == before && previous.outcome == self.outcome => Trend::Unchanged,
            (0, 0) => Trend::Changed,
            (0, _) => Trend::Decreasing,
            (_, 0) => Trend::Growing,
            _ => Trend::Mixed,
        }
    }
}

impl Evidence {
    pub(in crate::session) fn compare(&self, baseline: &[Self]) -> Comparison {
        let mut candidates = baseline.iter().filter(|e| e.check == self.check);
        let before = candidates.next();
        let unknown = || Comparison {
            unknown: self
                .failure_count()
                .max(before.map_or(0, Self::failure_count)),
            ..Comparison::default()
        };
        let Some(old) = before else { return unknown() };
        if candidates.next().is_some() {
            return unknown();
        }
        let (Some(a), Some(b)) = (&old.report, &self.report) else {
            return unknown();
        };
        if a.scope != b.scope || !a.scope.is_some_and(|s| s.reason() == self.check) {
            return unknown();
        }
        let (Some(previous), Some(current)) = (a.identified(), b.identified()) else {
            return unknown();
        };
        let existing = current
            .iter()
            .filter(|(id, diagnostic)| {
                old.outcome == self.outcome && previous.get(*id) == Some(*diagnostic)
            })
            .count();
        let absent = previous
            .keys()
            .filter(|id| !current.contains_key(*id))
            .count();
        let resolved = previous
            .keys()
            .filter(|id| !current.contains_key(*id) && b.confirmed_passes.contains(*id))
            .count();
        Comparison {
            new: current.len() - existing,
            existing,
            resolved,
            unknown: absent - resolved,
        }
    }

    fn failure_count(&self) -> usize {
        if self.outcome == Outcome::Passed {
            return 0;
        }
        self.report
            .as_ref()
            .and_then(|r| r.counts.as_ref())
            .and_then(|c| usize::try_from(c.failed).ok())
            .unwrap_or_default()
            .max(1)
    }
}

impl Report {
    // Only keep positive evidence for previously failing tests. A different
    // passing test (even with unchanged suite size) cannot establish resolution.
    pub(in crate::session::verify) fn confirm_passes(
        &mut self,
        stdout: &str,
        stderr: &str,
        baseline: &Report,
    ) {
        let Some(old) = baseline.identified() else {
            return;
        };
        let Some(current) = self.identified() else {
            return;
        };
        if self.scope != baseline.scope || old.is_empty() {
            return;
        }
        let mut passed = std::collections::BTreeSet::new();
        match self.scope {
            Some(Suite::Unittest | Suite::TestsDir) => {
                for line in stderr.lines() {
                    if let Some(name) = line.strip_suffix(" ... ok")
                        && !passed.insert(hash(name))
                    {
                        return;
                    }
                }
            }
            Some(Suite::Cargo) => {
                let mut targets = cargo_targets(stderr);
                let mut target = None;
                for line in stdout.lines() {
                    if line.starts_with("running ") {
                        target = targets.next();
                    }
                    if line == "failures:" {
                        break;
                    }
                    if let Some(name) = line
                        .strip_prefix("test ")
                        .and_then(|s| s.strip_suffix(" ... ok"))
                    {
                        let Some(target) = target else { return };
                        if !passed.insert(hash(&format!("{target}\n{}", case(name)))) {
                            return;
                        }
                    }
                }
            }
            None => return,
        }
        if self
            .counts
            .as_ref()
            .is_some_and(|c| usize::try_from(c.passed) == Ok(passed.len()))
            && passed.iter().all(|id| !current.contains_key(id))
        {
            passed.retain(|id| old.contains_key(id));
            self.confirmed_passes = passed;
        }
    }

    pub(in crate::session::verify) fn identifies_failure(&self, name: &str) -> bool {
        self.identified()
            .is_some_and(|ids| ids.contains_key(&hash(name)))
    }

    pub(in crate::session::verify) fn identified(&self) -> Option<&Failures> {
        let failures = self.failures.as_ref()?;
        let counts = self.counts.as_ref()?;
        (self.complete
            && !self.truncated
            && counts.skipped == 0
            && (counts.failed > 0 || counts.passed > 0)
            && usize::try_from(counts.failed).ok()? == failures.len()
            && (self.exit_code? == 0) == failures.is_empty())
        .then_some(failures)
    }
}

// One header per libtest block, doctests included. A doctest keeps its whole
// line, so that it cannot pass for a test binary. Its name holds a line number:
// once moved, it counts as another test.
fn cargo_targets(stderr: &str) -> impl Iterator<Item = &str> {
    stderr.lines().map(str::trim).filter_map(|line| {
        line.strip_prefix("Running ")
            .or_else(|| line.starts_with("Doc-tests ").then_some(line))
    })
}

/// The test's name without the mode that libtest adds to its result row, but
/// not to its failure block: `a::b - should panic`.
pub(in crate::session::verify) fn case(row: &str) -> &str {
    [" - should panic", " - compile fail", " - compile"]
        .iter()
        .find_map(|mode| row.strip_suffix(mode))
        .unwrap_or(row)
}

pub(super) fn hash(text: &str) -> String {
    STANDARD.encode(Sha256::digest(text.as_bytes()))
}

pub(super) fn collect(scope: Suite, failed: u64, stdout: &str, stderr: &str) -> Option<Failures> {
    if failed == 0 {
        return Some(Failures::new());
    }
    if failed > super::MAX_FAILURES {
        return None;
    }
    let mut keys = Failures::new();
    let mut add = |name: &str, diagnostic: &str| {
        let normalized = diagnostic.trim().replace("\r\n", "\n");
        if name.trim().is_empty()
            || normalized.is_empty()
            || normalized.contains('\u{fffd}')
            || name.contains('\u{fffd}')
            || keys.insert(hash(name), hash(&normalized)).is_some()
        {
            return None;
        }
        Some(())
    };
    match scope {
        Suite::Unittest | Suite::TestsDir => {
            // unittest repeats the separator before every FAIL/ERROR and ends
            // the last traceback before the timed 'Ran ...' summary.
            const CASE: &str =
                "\n======================================================================\n";
            const RULE: &str =
                "\n----------------------------------------------------------------------\n";
            let (details, _) = stderr.rsplit_once(&format!("{RULE}Ran "))?;
            for block in details.split(CASE).skip(1) {
                let (header, traceback) = block.split_once(RULE)?;
                let id = header
                    .strip_prefix("FAIL: ")
                    .or_else(|| header.strip_prefix("ERROR: "))?;
                if id.contains('\n') || !traceback.starts_with("Traceback (most recent call last):")
                {
                    return None;
                }
                add(id, traceback)?;
            }
        }
        Suite::Cargo => {
            // Default cargo test stops after the first failing target. Require
            // agreement between the target, failing test rows and panic blocks.
            let mut targets = cargo_targets(stderr);
            let mut target = None;
            let mut names = std::collections::BTreeSet::new();
            let mut lines = stdout.lines();
            for line in lines.by_ref() {
                if line.starts_with("running ") {
                    target = targets.next();
                }
                if let Some(name) = line
                    .strip_prefix("test ")
                    .and_then(|s| s.strip_suffix(" ... FAILED"))
                    && !names.insert(case(name))
                {
                    return None;
                }
                if line == "failures:" {
                    break;
                }
            }
            let target = target?;
            let detail = lines.collect::<Vec<_>>().join("\n");
            let (blocks, _) = detail.rsplit_once("\nfailures:\n")?;
            for block in blocks.split("\n---- ").skip(1) {
                let (name, body) = block.split_once(" stdout ----\n")?;
                if !names.remove(name) {
                    return None;
                }
                // Recent libtest versions include a per-run thread number.
                let mut normalized = String::new();
                for line in body.lines() {
                    if line.starts_with("thread '")
                        && let Some((thread, rest)) = line.split_once("' (")
                        && let Some((number, panic)) = rest.split_once(") panicked at ")
                        && number.parse::<u64>().is_ok()
                    {
                        normalized.push_str(&format!("{thread}' panicked at {panic}"));
                    } else {
                        normalized.push_str(line);
                    }
                    normalized.push('\n');
                }
                add(&format!("{target}\n{name}"), &normalized)?;
            }
            if !names.is_empty() {
                return None;
            }
        }
    }
    (keys.len() == usize::try_from(failed).ok()?).then_some(keys)
}

#[cfg(test)]
mod tests;
