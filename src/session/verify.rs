//! Verification is engine evidence, not a model tool or an inference from Bash history.
use super::{Project, Shell, progress};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

// Use the same compact serializer as checkpoints. The BTreeMap determines
// key order; executable flags remain part of the digest.
pub(crate) fn digest(project: &Project) -> Result<String> {
    struct Sink(Sha256);
    impl std::io::Write for Sink {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.update(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut sink = Sink(Sha256::new());
    serde_json::to_writer(&mut sink, project)?;
    let hash = sink.0.finalize();
    use base64::{Engine, engine::general_purpose::STANDARD};
    Ok(STANDARD.encode(hash))
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub(crate) enum Suite {
    Cargo,
    Unittest,
    TestsDir,
}

impl Suite {
    pub(super) fn command(self) -> &'static str {
        match self {
            Self::Cargo => "cargo test --offline --workspace",
            Self::Unittest => "python3 -B -m unittest discover",
            Self::TestsDir => "python3 -B -m unittest discover -s tests",
        }
    }
    pub(crate) fn reason(self) -> &'static str {
        match self {
            Self::Cargo => "Cargo.toml: cargo test --offline --workspace",
            Self::Unittest => "root test*.py: Python unittest discovery",
            Self::TestsDir => "tests/test*.py: Python unittest discovery in tests/",
        }
    }
}

pub(crate) fn select(project: &Project) -> Vec<Suite> {
    let paths = project.tool_paths();
    let test = |p: &str| !p.contains('/') && p.starts_with("test") && p.ends_with(".py");
    let mut suites = Vec::new();
    if paths.contains(&"Cargo.toml") {
        suites.push(Suite::Cargo);
    }
    if paths.iter().any(|p| test(p)) {
        suites.push(Suite::Unittest);
    }
    if paths
        .iter()
        .any(|p| p.strip_prefix("tests/").is_some_and(test))
        && !(suites.contains(&Suite::Unittest) && paths.contains(&"tests/__init__.py"))
    {
        suites.push(Suite::TestsDir);
    }
    suites
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Outcome {
    Passed,
    Skipped,
    Compilation,
    Assertion,
    Dependency,
    Environment,
    Failed,
}

impl Outcome {
    pub(super) fn repairable(self) -> bool {
        matches!(self, Self::Compilation | Self::Assertion | Self::Failed)
    }
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Skipped => "skipped (not verified)",
            Self::Compilation => "failed: compilation",
            Self::Assertion => "failed: assertion",
            Self::Dependency => "blocked: dependency",
            Self::Environment => "blocked: environment",
            Self::Failed => "failed: command",
        }
    }
}

pub(super) mod preserved;
mod report;
use report::Report;

#[derive(Serialize, Deserialize)]
pub(super) struct Evidence {
    pub snapshot: String,
    pub check: String,
    pub outcome: Outcome,
    pub diagnostic: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<Report>,
}

impl Evidence {
    /// A copy without log text: outcome, counts and failure digests.
    pub(super) fn for_round(&self) -> Self {
        Self {
            snapshot: self.snapshot.clone(),
            check: self.check.clone(),
            outcome: self.outcome,
            diagnostic: String::new(),
            report: self.report.as_ref().map(Report::for_round),
        }
    }

    pub(super) fn summary(&self) -> String {
        format!(
            "VERIFY   {}  |  {}  |  snapshot {}",
            self.outcome.label(),
            progress::snippet(&self.check, 120),
            progress::snippet(&self.snapshot, 12)
        )
    }

    pub(super) fn details(&self) -> String {
        let mut line = self.summary();
        if let Some(report) = &self.report {
            line.push_str(&report.summary());
        }
        line
    }
}

pub(super) async fn run(
    shell: &mut Shell,
    project: &Project,
    seconds: u64,
    suite: Option<Suite>,
    (custom, name): (&str, &str),
    baseline: &[Evidence],
) -> Result<Evidence> {
    let (command, label) = match suite {
        Some(s) => (s.command(), s.reason()),
        None => (custom, name),
    };
    let prior = baseline
        .iter()
        .find(|e| e.check == label && e.outcome != Outcome::Passed)
        .and_then(|e| e.report.as_ref());
    // Default unittest discovery only names failures. Request passing test IDs
    // on a recheck, without another invocation or expanding the capture limit.
    let verbose;
    let command = if prior.is_some() && matches!(suite, Some(Suite::Unittest | Suite::TestsDir)) {
        verbose = format!("{command} -v");
        &verbose
    } else {
        command
    };
    let snapshot = digest(project)?;
    let result = progress::watch(
        &format!("Check | {label}"),
        shell.check_output(command, project, seconds),
    )
    .await
    .map_err(|e| {
        e.context("verification environment unavailable; check Docker and --command-seconds")
    })?;
    let (mut report, outcome) = Report::read(suite, &result);
    report.command = Some(command.to_owned());
    if let Some(before) = prior {
        report.confirm_passes(&result.stdout, &result.stderr, before);
    }
    let diagnostic = if outcome == Outcome::Passed {
        String::new()
    } else {
        let text = result.into_tool().output;
        let start = text.ceil_char_boundary(text.len().saturating_sub(2048));
        text[start..].to_owned()
    };
    let evidence = Evidence {
        snapshot,
        check: label.into(),
        outcome,
        report: Some(report),
        diagnostic,
    };
    if progress::verbose() {
        eprintln!("{}", evidence.details());
    } else {
        eprintln!("{}", evidence.summary());
    }
    Ok(evidence)
}

pub(super) async fn suites(
    shell: &mut Shell,
    project: &Project,
    seconds: u64,
    suites: &[Suite],
    baseline: &[Evidence],
) -> Result<Vec<Evidence>> {
    let mut checks = Vec::new();
    for suite in suites {
        checks.push(run(shell, project, seconds, Some(*suite), ("", ""), baseline).await?);
    }
    Ok(checks)
}

/// Test-only: classify two saved rounds of one check with the unit-tested
/// classifier, so acceptance fixtures never keep a second copy of it.
#[cfg(test)]
pub(crate) fn repair_trend(
    previous: &serde_json::Value,
    current: &serde_json::Value,
) -> Result<String> {
    let before = Evidence::deserialize(previous)?;
    let after = Evidence::deserialize(current)?;
    Ok(format!("{:?}", after.trend(&before)).to_lowercase())
}

#[cfg(test)]
#[tokio::test]
async fn different_failures_with_identical_previews_are_not_existing() -> Result<()> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut shell = Shell::default();
    let check = async |shell: &mut Shell, reason: &str| {
        let source = format!(
            "import unittest\nclass Case(unittest.TestCase):\n def test_valid(self): self.fail('{reason}' + 'x'*2600)\n"
        );
        let project = serde_json::from_value(
            serde_json::json!({"test_case.py": [STANDARD.encode(source), false]}),
        )?;
        run(shell, &project, 30, Some(Suite::Unittest), ("", ""), &[]).await
    };
    let result = async {
        let before = check(&mut shell, "old").await?;
        let after = check(&mut shell, "new").await?;
        Ok::<_, anyhow::Error>((before, after))
    }
    .await;
    let (before, after) = crate::finish(result, shell.close().await)?;
    assert_eq!(before.outcome, Outcome::Assertion);
    assert_eq!(after.outcome, Outcome::Assertion);
    assert_eq!(before.diagnostic.len(), 2048);
    assert!(!before.diagnostic.contains("old") && !after.diagnostic.contains("new"));
    let delta = after.compare(&[before]);
    assert!(
        !delta.all_existing(),
        "different diagnostics collapsed to the same preview"
    );
    assert_eq!(
        delta.summary(),
        "Failures: 1 new, 0 existing, 0 resolved, 0 unknown"
    );
    Ok(())
}

#[cfg(test)]
#[test]
fn legacy_evidence_has_no_invented_counts() -> Result<()> {
    let old = serde_json::json!({"snapshot":"hash", "check":"suite", "outcome":"passed", "diagnostic":""});
    let evidence: Evidence = serde_json::from_value(old.clone())?;
    assert!(evidence.report.is_none());
    assert_eq!(serde_json::to_value(evidence)?, old);
    Ok(())
}
