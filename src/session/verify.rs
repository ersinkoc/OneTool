//! Verification is engine evidence, not a model tool or an inference from Bash history.
use super::{Project, Shell, progress};
use crate::shell::ToolResult;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

// Project is a BTreeMap. Hash the entire canonical snapshot, including modes.
pub(super) fn digest(project: &Project) -> Result<String> {
    let hash = Sha256::digest(serde_json::to_vec(project)?);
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
    fn command(self) -> &'static str {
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

fn classify(result: &ToolResult, suite: Option<Suite>) -> Outcome {
    let log = result.output.to_ascii_lowercase();
    let has = |markers: &[&str]| markers.iter().any(|m| log.contains(m));
    if has(&[
        "no matching package named",
        "failed to get `",
        "failed to download",
        "modulenotfounderror",
        "no module named",
        "could not resolve dependency",
        "attempting to make an http request",
        "failed to load source for dependency",
    ]) {
        return Outcome::Dependency;
    }
    if has(&[
        "command not found",
        "permission denied",
        "no space left on device",
        "cannot connect to the docker daemon",
        "executable file not found",
        "rustc is not supported",
        "cannot execute binary file",
    ]) {
        return Outcome::Environment;
    }
    if !result.success {
        return if has(&[
            "could not compile",
            "error[e",
            "syntaxerror",
            "indentationerror",
            "error: expected",
        ]) {
            Outcome::Compilation
        } else if has(&[
            "assertionerror",
            "panicked at",
            "test result: failed",
            "failures=",
            "assertion failed",
        ]) {
            Outcome::Assertion
        } else {
            Outcome::Failed
        };
    }
    // An empty discovery, ignored suite or incomplete test report is not evidence.
    if has(&[
        "skipped",
        "[truncated]",
        "test result: failed",
        "failed (failures=",
    ]) {
        return Outcome::Skipped;
    }
    let positive = |s: &str| {
        s.split_whitespace()
            .next()
            .is_some_and(|n| n.parse::<u64>().is_ok_and(|n| n > 0))
    };
    let passed = match suite {
        Some(Suite::Cargo) => {
            let mut ran = false;
            for row in log
                .lines()
                .filter_map(|line| line.strip_prefix("test result: ok. "))
            {
                if !row.contains("; 0 ignored;") || !row.contains("; 0 failed;") {
                    return Outcome::Skipped;
                }
                ran |= positive(row);
            }
            ran
        }
        Some(Suite::Unittest | Suite::TestsDir) => {
            log.lines()
                .any(|l| l.strip_prefix("ran ").is_some_and(positive))
                && log.trim_end().ends_with("\nok")
        }
        None => !has(&[
            "ran 0 tests",
            "no tests ran",
            "no tests collected",
            "0 passed; 0 failed; 0 ignored",
        ]),
    };
    if passed {
        Outcome::Passed
    } else {
        Outcome::Skipped
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Evidence {
    pub snapshot: String,
    pub check: String,
    pub outcome: Outcome,
    pub diagnostic: String,
}

impl Evidence {
    pub(super) fn same_failure(&self, other: &Self) -> bool {
        // Ignore runner timing only. A shared exit code or exception class
        // alone is insufficient to attribute a failure to the baseline.
        fn signature(log: &str) -> Vec<&str> {
            log.lines()
                .filter(|l| {
                    !l.starts_with("Ran ")
                        && !l.contains("finished in ")
                        && !l.trim_start().starts_with("Finished ")
                })
                .collect()
        }
        self.outcome != Outcome::Passed
            && self.outcome == other.outcome
            && self.check == other.check
            && signature(&self.diagnostic) == signature(&other.diagnostic)
    }

    pub(super) fn summary(&self) -> String {
        format!(
            "VERIFY   {}  |  {}  |  snapshot {}",
            self.outcome.label(),
            progress::snippet(&self.check, 120),
            progress::snippet(&self.snapshot, 12)
        )
    }
}

pub(super) async fn run(
    shell: &mut Shell,
    project: &Project,
    seconds: u64,
    suite: Option<Suite>,
    custom: &str,
) -> Result<Evidence> {
    let (command, label) = match suite {
        Some(s) => (s.command(), s.reason()),
        None => (custom, "user command"),
    };
    let snapshot = digest(project)?;
    let result = progress::watch(
        &format!("Check | {label}"),
        shell.check(command, project, seconds),
    )
    .await
    .map_err(|e| {
        e.context("verification environment unavailable; check Docker and --command-seconds")
    })?;
    let outcome = classify(&result, suite);
    let diagnostic = if outcome == Outcome::Passed {
        String::new()
    } else {
        let text = &result.output;
        let start = text.ceil_char_boundary(text.len().saturating_sub(2048));
        text[start..].to_owned()
    };
    let evidence = Evidence {
        snapshot,
        check: label.into(),
        outcome,
        diagnostic,
    };
    eprintln!("{}", evidence.summary());
    Ok(evidence)
}

pub(super) async fn suites(
    shell: &mut Shell,
    project: &Project,
    seconds: u64,
    suites: &[Suite],
) -> Result<Vec<Evidence>> {
    let mut checks = Vec::new();
    for suite in suites {
        checks.push(run(shell, project, seconds, Some(*suite), "").await?);
    }
    Ok(checks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_zero_alone_is_not_suite_evidence() {
        let result = |success, text: &str| ToolResult {
            output: text.into(),
            success,
            changed: false,
        };
        let cargo = |text: &str| classify(&result(true, text), Some(Suite::Cargo));
        let ok = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured;";
        assert_eq!(cargo(ok), Outcome::Passed);
        assert_eq!(cargo(&ok.replace("1 passed", "0 passed")), Outcome::Skipped);
        assert_eq!(
            cargo(&ok.replace("0 ignored", "1 ignored")),
            Outcome::Skipped
        );
        assert_eq!(cargo(&format!("[truncated]\n{ok}")), Outcome::Skipped);
        assert_eq!(cargo(""), Outcome::Skipped);
        for (msg, expected) in [
            ("command not found", Outcome::Environment),
            ("error[E0308]: mismatched types", Outcome::Compilation),
            (
                "error: no matching package named `foo` found",
                Outcome::Dependency,
            ),
            ("assertion failed", Outcome::Assertion),
        ] {
            assert_eq!(classify(&result(false, msg), Some(Suite::Cargo)), expected);
        }
    }
}
