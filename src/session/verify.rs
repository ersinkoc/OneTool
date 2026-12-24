//! Verification is engine evidence, not a model tool or an inference from Bash history.
use super::{Project, Shell, progress};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{borrow::Cow, collections::BTreeSet};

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
    /// The command for this snapshot. The suite and its label never depend on
    /// the layout, so saved plans and baselines keep matching.
    pub(super) fn command_for(self, project: &Project) -> Cow<'static, str> {
        if self != Self::Cargo && needs_src(project) {
            // `-m unittest` with one more entry at the end of the path. Setting
            // PYTHONPATH would put `src/types.py` before the standard library.
            return self
                .discovery(project)
                .replace(
                    "-m unittest",
                    r#"-c 'import sys, unittest; sys.path.append("/work/src"); unittest.main(module=None)'"#,
                )
                .into();
        }
        match self {
            Self::Cargo => match crate_dir(project) {
                Crate::Root => self.command().into(),
                Crate::Nested(dir) => format!("cd {dir} && {}", self.command()).into(),
                // Exit 0 without a report is unverified, never repairable.
                Crate::Unclear => "echo 'No single Cargo project; use /verify COMMAND' >&2".into(),
            },
            _ => self.discovery(project).into(),
        }
    }

    fn discovery(self, project: &Project) -> &'static str {
        if self == Self::TestsDir && relative_tests(project) {
            "python3 -B -m unittest discover -s tests -t ."
        } else {
            self.command()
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

#[derive(Clone, Copy)]
pub(super) enum Crate<'a> {
    /// Also when there is no manifest: Cargo's own error reports a removed one.
    Root,
    Nested(&'a str),
    Unclear,
}

/// Where the Cargo suite runs: the root, or the one directory directly below it
/// that holds every manifest. Never guess between projects. The name becomes
/// part of a shell command, so only plain names count.
pub(super) fn crate_dir(project: &Project) -> Crate<'_> {
    let paths = project.tool_paths();
    if paths.contains(&"Cargo.toml") {
        return Crate::Root;
    }
    let mut dirs = paths.iter().filter_map(|p| p.strip_suffix("/Cargo.toml"));
    let Some(first) = dirs.clone().find(|dir| !dir.contains('/')) else {
        return match dirs.next() {
            Some(_) => Crate::Unclear,
            None => Crate::Root,
        };
    };
    let plain = !first.starts_with(['-', '.'])
        && first
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if plain && dirs.all(|dir| dir.split('/').next() == Some(first)) {
        Crate::Nested(first)
    } else {
        Crate::Unclear
    }
}

/// A `test*.py` name without a directory.
fn test_file(name: &str) -> bool {
    !name.contains('/') && name.starts_with("test") && name.ends_with(".py")
}

/// A `test*.py` module that unittest discovery reaches from `root`.
fn reachable(paths: &BTreeSet<&str>, root: &str, path: &str) -> bool {
    path.rsplit('/')
        .next()
        .is_some_and(|name| name.starts_with("test"))
        && importable(paths, root, path)
}

/// A Python module below `root`, where every directory on the way is a package.
/// `root` is empty or ends with a slash.
fn importable(paths: &BTreeSet<&str>, root: &str, path: &str) -> bool {
    let Some(file) = path.strip_prefix(root) else {
        return false;
    };
    let name = file.rsplit('/').next().unwrap_or_default();
    name.strip_suffix(".py").is_some_and(identifier)
        && file.match_indices('/').all(|(end, _)| {
            let dir = &path[..root.len() + end];
            dir.rsplit('/').next().is_some_and(identifier)
                && paths.contains(format!("{dir}/__init__.py").as_str())
        })
}

fn identifier(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// Whether a test module in the `tests` package has a top-level relative import
/// that climbs to `tests` itself: `from .x` in `tests/`, `from ..x` one level
/// down. It cannot load unless `tests` is imported as a package. Indented
/// imports may have a fallback, so they keep `tests/` as the import root.
/// Without a direct `tests/test*.py`, helpers and `__init__.py` count too. With
/// one, the project may already pass and never import them.
pub(super) fn relative_tests(project: &Project) -> bool {
    let paths: BTreeSet<_> = project.tool_paths().into_iter().collect();
    let direct = paths
        .iter()
        .any(|p| p.strip_prefix("tests/").is_some_and(test_file));
    let module = if direct { reachable } else { importable };
    paths.contains("tests/__init__.py")
        && paths.iter().any(|path| {
            module(&paths, "tests/", path)
                && project.manifest(path).ok().flatten().is_some_and(|text| {
                    let dots = path.matches('/').count();
                    text.lines().any(|line| relative_import(line, dots))
                })
        })
}

/// Whether a test module's top-level import names a module that exists only in
/// `src/`. Without `src` on the path such a module cannot load, so a suite that
/// passes today keeps its command. Tests that edit `sys.path` themselves are left alone.
fn needs_src(project: &Project) -> bool {
    let paths = project.tool_paths();
    let provides = |root: &str, name: &str| {
        paths.iter().any(|path| {
            path.strip_prefix(root)
                .and_then(|path| path.strip_prefix(name))
                .is_some_and(|rest| rest == ".py" || rest.starts_with('/') && rest.ends_with(".py"))
        })
    };
    let mut found = false;
    for path in &paths {
        let name = path.rsplit('/').next().unwrap_or_default();
        if path.starts_with("src/") || !test_file(name) {
            continue;
        }
        let Some(text) = project.manifest(path).ok().flatten() else {
            continue;
        };
        if text.contains("sys.path") {
            return false;
        }
        found = found
            || text.lines().flat_map(imported).any(|name| {
                provides("src/", name) && !provides("", name) && !provides("tests/", name)
            });
    }
    found
}

/// Top-level modules named by an unindented `import a.b as c, d` or
/// `from a.b import c`.
fn imported(line: &str) -> Vec<&str> {
    let modules: Vec<_> = if let Some(rest) = line.strip_prefix("import ") {
        rest.split(',').collect()
    } else if let Some((module, _)) = line
        .strip_prefix("from ")
        .and_then(|rest| rest.split_once(" import"))
    {
        vec![module]
    } else {
        Vec::new()
    };
    modules
        .into_iter()
        .filter_map(|module| module.split_whitespace().next()?.split('.').next())
        .filter(|name| identifier(name))
        .collect()
}

fn relative_import(line: &str, dots: usize) -> bool {
    let Some(rest) = line
        .strip_prefix("from ")
        .and_then(|rest| rest.strip_prefix(".".repeat(dots).as_str()))
    else {
        return false;
    };
    // `from . import x` or `from .a.b import x`; one more dot leaves `tests`.
    let Some((module, names)) = rest.split_once([' ', '\t']) else {
        return false;
    };
    (module.is_empty() || module.split('.').all(identifier))
        && names
            .trim_start()
            .strip_prefix("import")
            .is_some_and(|names| names.starts_with([' ', '\t', '(']))
}

pub(crate) fn select(project: &Project) -> Vec<Suite> {
    let paths: BTreeSet<_> = project.tool_paths().into_iter().collect();
    let mut suites = Vec::new();
    if paths.contains("Cargo.toml") {
        suites.push(Suite::Cargo);
    }
    let mut root = paths.iter().any(|p| test_file(p));
    let mut dir = paths
        .iter()
        .any(|p| p.strip_prefix("tests/").is_some_and(test_file));
    // Only a project without any other suite falls back to nested packages, so
    // the checks of already supported layouts never change.
    if suites.is_empty() && !root && !dir {
        root = paths
            .iter()
            .any(|p| !p.starts_with("tests/") && reachable(&paths, "", p));
        dir = paths.iter().any(|p| reachable(&paths, "tests/", p));
    }
    if root {
        suites.push(Suite::Unittest);
    }
    if dir && !(root && paths.contains("tests/__init__.py")) {
        suites.push(Suite::TestsDir);
    }
    if suites.is_empty() && matches!(crate_dir(project), Crate::Nested(_)) {
        suites.push(Suite::Cargo);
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
pub(super) use report::Skips;

/// Skipped tests of one suite before the pending edits: in the last published
/// project, or at the task start in an isolated session. `None` records
/// that they could not be read, so later edits don't repeat a failing run.
pub(super) type KnownSkips = (Suite, Option<Skips>);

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

    /// The engine's own command of a required suite.
    pub(super) fn suite_command(&self) -> Option<&str> {
        let report = self.report.as_ref()?;
        report.scope()?;
        report.command.as_deref()
    }

    pub(super) fn only_skips(&self) -> bool {
        self.outcome == Outcome::Skipped && self.report.as_ref().is_some_and(Report::only_skips)
    }

    pub(super) fn skips(&self) -> Option<&Skips> {
        self.report.as_ref()?.skips()
    }

    /// Turn a run that `only_skips` into a pass if `before` had all its skips.
    pub(super) fn accept_skips(&mut self, before: Option<&Skips>) {
        let accepted = self.only_skips()
            && self
                .report
                .as_mut()
                .is_some_and(|report| report.accept_skips(before));
        if accepted {
            self.outcome = Outcome::Passed;
            self.diagnostic.clear();
            eprintln!("SKIPS    accepted: all were already skipped before these edits");
            eprintln!("{}", self.summary());
        } else {
            eprintln!(
                "SKIPS    not verified: new skipped tests, or earlier ones could not be read"
            );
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
        Some(s) => (s.command_for(project), s.reason()),
        None => (custom.into(), name),
    };
    let prior = baseline
        .iter()
        .find(|e| e.check == label && e.outcome != Outcome::Passed)
        .and_then(|e| e.report.as_ref());
    // Default unittest discovery only names failures. Request the other names
    // on a recheck, or in a second run once skipped tests need them, so large
    // suites keep a short report.
    let quiet = matches!(suite, Some(Suite::Unittest | Suite::TestsDir)) && prior.is_none();
    let mut command = if quiet {
        command
    } else {
        named(suite, command)
    };
    let snapshot = digest(project)?;
    let mut result = progress::watch(
        &format!("Check | {label}"),
        shell.check_output(&command, project, seconds),
    )
    .await
    .map_err(|e| {
        e.context("verification environment unavailable; check Docker and --command-seconds")
    })?;
    let (mut report, mut outcome) = Report::read(suite, &result);
    if quiet && report.passes_with_skips() {
        command = named(suite, command);
        result = progress::watch(
            &format!("Skipped test names | {label}"),
            shell.check_output(&command, project, seconds),
        )
        .await?;
        (report, outcome) = Report::read(suite, &result);
    }
    report.command = Some(command.into_owned());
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

/// Make unittest name passing and skipped tests too. Cargo always does.
fn named(suite: Option<Suite>, command: Cow<str>) -> Cow<str> {
    if matches!(suite, Some(Suite::Unittest | Suite::TestsDir)) {
        format!("{command} -v").into()
    } else {
        command
    }
}

/// The skipped tests of an earlier snapshot, whether or not it passes. Without
/// `--no-fail-fast`, Cargo would hide those after its first failing target.
pub(super) async fn reference_skips(
    shell: &mut Shell,
    project: &Project,
    seconds: u64,
    suite: Suite,
) -> Result<Option<Skips>> {
    let mut command = named(Some(suite), suite.command_for(project));
    if suite == Suite::Cargo {
        command = format!("{command} --no-fail-fast").into();
    }
    let result = progress::watch(
        &format!("Skipped tests before the edits | {}", suite.reason()),
        shell.check_output(&command, project, seconds),
    )
    .await?;
    Ok(Report::read(Some(suite), &result).0.skips().cloned())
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

#[cfg(test)]
fn python_project(files: &[(&str, &str)]) -> Result<Project> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut data = serde_json::json!({});
    for (path, text) in files {
        data[path] = serde_json::json!([STANDARD.encode(text), false]);
    }
    Ok(serde_json::from_value(data)?)
}

#[cfg(test)]
#[tokio::test]
async fn tests_package_imports_run_from_the_right_directory() -> Result<()> {
    const CASE: &str = "import unittest\nclass Case(unittest.TestCase):\n def test_value(self): self.assertEqual(VALUE, 1)\n";
    let mut shell = Shell::default();
    let result = async {
        let mut outcomes = Vec::new();
        for import in [
            "from .helper import VALUE",
            "from . import helper; VALUE = helper.VALUE",
            // These already passed with tests/ as the import root.
            "from helper import VALUE",
            "from tests.helper import VALUE",
            "try:\n from .helper import VALUE\nexcept ImportError:\n from helper import VALUE",
        ] {
            let project = python_project(&[
                ("tests/__init__.py", ""),
                ("tests/helper.py", "VALUE = 1\n"),
                ("tests/test_case.py", &format!("{import}\n{CASE}")),
            ])?;
            assert_eq!(select(&project), [Suite::TestsDir], "{import}");
            let check = run(
                &mut shell,
                &project,
                30,
                Some(Suite::TestsDir),
                ("", ""),
                &[],
            )
            .await?;
            assert_eq!(check.check, Suite::TestsDir.reason());
            outcomes.push((import, check.outcome));
        }
        Ok::<_, anyhow::Error>(outcomes)
    }
    .await;
    for (import, outcome) in crate::finish(result, shell.close().await)? {
        assert_eq!(outcome, Outcome::Passed, "{import}");
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn only_certain_relative_imports_change_the_import_root() -> Result<()> {
    let command = |files: &[(&str, &str)]| -> Result<Cow<str>> {
        Ok(Suite::TestsDir.command_for(&python_project(files)?))
    };
    let top = "python3 -B -m unittest discover -s tests -t .";
    for (line, relative) in [
        ("from .helper import x", true),
        ("from .a.b import (", true),
        ("from . import helper", true),
        ("from .importer import x", true),
        ("from .imports  import(x)", true),
        ("from .helper important", false),
        ("from ..pkg import x", false),
        ("from ./dir import x", false),
        ("from .helper", false),
        (" from .helper import x", false),
        ("from tests.helper import x", false),
        ("# from .helper import x", false),
    ] {
        let package = [("tests/__init__.py", ""), ("tests/test_a.py", line)];
        assert_eq!(command(&package)? == top, relative, "{line}");
        // `-t .` needs an importable `tests`, and a helper beside a direct test
        // file proves nothing: the project may pass without importing it.
        assert_eq!(command(&package[1..])?, Suite::TestsDir.command());
        let helper = [
            ("tests/__init__.py", ""),
            ("tests/helper.py", line),
            ("tests/test-a.py", ""),
        ];
        assert_eq!(command(&helper)?, Suite::TestsDir.command());
    }
    // The dots must climb exactly to `tests`, through packages.
    for (path, line, relative) in [
        ("tests/a/test_a.py", "from .x import y", false),
        ("tests/a/test_a.py", "from ..x import y", true),
        ("tests/a/test_a.py", "from .. import y", true),
        ("tests/a/test_a.py", "from ...x import y", false),
        ("tests/a/b/test_a.py", "from ...x import y", true),
        ("tests/c/test_a.py", "from ..x import y", false),
    ] {
        let files = [
            ("tests/__init__.py", ""),
            ("tests/a/__init__.py", ""),
            ("tests/a/b/__init__.py", ""),
            (path, line),
        ];
        assert_eq!(command(&files)? == top, relative, "{path} {line}");
    }
    // Other modules count only where no direct test file was ever selected.
    let mut files = vec![
        ("tests/__init__.py", ""),
        ("tests/a/__init__.py", ""),
        ("tests/a/util.py", "from ..common import x"),
        ("tests/a/test_a.py", "from .util import x"),
    ];
    assert_eq!(command(&files)?, top);
    files.push(("tests/test_b.py", "from helper import x"));
    assert_eq!(command(&files)?, Suite::TestsDir.command());
    let project = python_project(&[
        ("tests/__init__.py", ""),
        ("tests/test_a.py", "from . import x"),
    ])?;
    assert_eq!(
        Suite::Unittest.command_for(&project),
        Suite::Unittest.command()
    );
    Ok(())
}

#[cfg(test)]
#[test]
fn nested_packages_are_selected_only_without_another_suite() -> Result<()> {
    use Suite::{Cargo, TestsDir, Unittest};
    let layouts: &[(&[&str], &[Suite])] = &[
        // Direct test files and Cargo.toml select what they always did.
        (&["Cargo.toml"], &[Cargo]),
        (&["test_a.py"], &[Unittest]),
        (&["tests/test_a.py"], &[TestsDir]),
        (&["test_a.py", "tests/test_b.py"], &[Unittest, TestsDir]),
        (
            &["test_a.py", "tests/__init__.py", "tests/test_b.py"],
            &[Unittest],
        ),
        (
            &[
                "Cargo.toml",
                "tests/unit/__init__.py",
                "tests/unit/test_a.py",
            ],
            &[Cargo],
        ),
        (
            &[
                "test_a.py",
                "tests/unit/__init__.py",
                "tests/unit/test_b.py",
            ],
            &[Unittest],
        ),
        (
            &["tests/test_a.py", "pkg/__init__.py", "pkg/test_b.py"],
            &[TestsDir],
        ),
        // Otherwise use test files that discovery reaches through packages.
        (
            &["tests/unit/__init__.py", "tests/unit/test_a.py"],
            &[TestsDir],
        ),
        (
            &[
                "tests/a/__init__.py",
                "tests/a/b/__init__.py",
                "tests/a/b/test_a.py",
            ],
            &[TestsDir],
        ),
        (
            &[
                "pkg/__init__.py",
                "pkg/tests/__init__.py",
                "pkg/tests/test_a.py",
            ],
            &[Unittest],
        ),
        (
            &[
                "pkg/__init__.py",
                "pkg/test_a.py",
                "tests/unit/__init__.py",
                "tests/unit/test_b.py",
            ],
            &[Unittest, TestsDir],
        ),
        (
            &[
                "pkg/__init__.py",
                "pkg/test_a.py",
                "tests/__init__.py",
                "tests/unit/__init__.py",
                "tests/unit/test_b.py",
            ],
            &[Unittest],
        ),
        (&["tests/unit/test_a.py"], &[]),
        (&["tests/a/b/__init__.py", "tests/a/b/test_a.py"], &[]),
        (&["src/pkg/__init__.py", "src/pkg/test_a.py"], &[]),
        (&["pkg/__init__.py", "pkg/test-a.py", "pkg/check.py"], &[]),
    ];
    for (paths, suites) in layouts {
        let files: Vec<_> = paths.iter().map(|path| (*path, "")).collect();
        assert_eq!(select(&python_project(&files)?), *suites, "{paths:?}");
    }
    Ok(())
}

#[cfg(test)]
#[tokio::test]
async fn tests_package_nested_suites_run_offline() -> Result<()> {
    const CASE: &str = "import unittest\nclass Case(unittest.TestCase):\n def test_value(self): self.assertEqual(VALUE, 1)\n";
    let case = |import: &str| format!("{import}\n{CASE}");
    let (sibling, unit, parent, own) = (
        case("from helper import VALUE"),
        case("from .util import VALUE"),
        case("from ..helper import VALUE"),
        case("from . import VALUE"),
    );
    let helper = "VALUE = 1\n";
    let pytest = "import pytest\ndef test_value(): assert True\n";
    type Files<'a> = &'a [(&'a str, &'a str)];
    let rows: &[(&str, Files, Suite, Outcome)] = &[
        // Passed before nested discovery; `-t .` would break the first import.
        (
            "mixed",
            &[
                ("tests/__init__.py", ""),
                ("tests/helper.py", helper),
                ("tests/test_a.py", &sibling),
                ("tests/unit/__init__.py", ""),
                ("tests/unit/util.py", helper),
                ("tests/unit/test_b.py", &unit),
            ],
            Suite::TestsDir,
            Outcome::Passed,
        ),
        (
            "parent",
            &[
                ("tests/__init__.py", ""),
                ("tests/helper.py", helper),
                ("tests/unit/__init__.py", ""),
                ("tests/unit/test_b.py", &parent),
            ],
            Suite::TestsDir,
            Outcome::Passed,
        ),
        (
            "package",
            &[
                ("pkg/__init__.py", ""),
                ("pkg/helper.py", helper),
                ("pkg/tests/__init__.py", ""),
                ("pkg/tests/test_a.py", &parent),
            ],
            Suite::Unittest,
            Outcome::Passed,
        ),
        // Only a helper, or the package itself, climbs to `tests`.
        (
            "helper",
            &[
                ("tests/__init__.py", ""),
                ("tests/common.py", helper),
                ("tests/unit/__init__.py", ""),
                ("tests/unit/util.py", "from ..common import VALUE\n"),
                ("tests/unit/test_b.py", &unit),
            ],
            Suite::TestsDir,
            Outcome::Passed,
        ),
        (
            "init",
            &[
                ("tests/__init__.py", ""),
                ("tests/common.py", helper),
                ("tests/unit/__init__.py", "from ..common import VALUE\n"),
                ("tests/unit/test_b.py", &own),
            ],
            Suite::TestsDir,
            Outcome::Passed,
        ),
        // pytest projects must stay blocked or unverified, never repairable.
        (
            "pytest",
            &[
                ("tests/unit/__init__.py", ""),
                ("tests/unit/test_a.py", pytest),
            ],
            Suite::TestsDir,
            Outcome::Dependency,
        ),
        (
            "functions",
            &[
                ("tests/unit/__init__.py", ""),
                ("tests/unit/test_a.py", "def test_value(): assert True\n"),
            ],
            Suite::TestsDir,
            Outcome::Skipped,
        ),
    ];
    let mut shell = Shell::default();
    let result = async {
        let mut outcomes = Vec::new();
        for (name, files, suite, expected) in rows {
            let project = python_project(files)?;
            assert_eq!(select(&project), [*suite], "{name}");
            let checks = suites(&mut shell, &project, 30, &[*suite], &[]).await?;
            outcomes.push((name, checks[0].outcome, *expected));
        }
        Ok::<_, anyhow::Error>(outcomes)
    }
    .await;
    for (name, outcome, expected) in crate::finish(result, shell.close().await)? {
        assert_eq!(outcome, expected, "{name}");
    }
    Ok(())
}

#[cfg(test)]
#[tokio::test]
async fn large_reports_verify_up_to_the_check_limit() -> Result<()> {
    const MANIFEST: (&str, &str) = (
        "Cargo.toml",
        "[package]\nname='sample'\nversion='0.1.0'\nedition='2021'\n",
    );
    let many: String = (0..400)
        .map(|i| format!("#[test]\nfn a_descriptive_test_name_{i:03}() {{}}\n"))
        .collect();
    let ignored = many.replacen("#[test]", "#[ignore] #[test]", 201).replacen(
        "#[ignore] #[test]",
        "#[test]",
        200,
    );
    let failed = many.replace("name_200() {}", "name_200() { panic!(\"lost\") }");
    let warnings: String = (0..100)
        .map(|i| {
            format!("fn unused_{i}() {{}}\n#[allow(dead_code)]\nfn used_{i}() {{ let x = 1; }}\n")
        })
        .chain(["#[test]\nfn value() {}\n".to_owned()])
        .collect();
    let noisy = |bytes: usize| {
        format!(
            "import sys, unittest\nclass Case(unittest.TestCase):\n def test_value(self): sys.stderr.write(('log' * 20 + '\\n') * {})\n",
            bytes / 61
        )
    };
    let (noisy, flood) = (noisy(40_000), noisy(2_000_000));
    let rows = [
        (
            "tests",
            vec![MANIFEST, ("src/lib.rs", &many)],
            Suite::Cargo,
            Outcome::Passed,
        ),
        (
            "ignored",
            vec![MANIFEST, ("src/lib.rs", &ignored)],
            Suite::Cargo,
            Outcome::Skipped,
        ),
        (
            "failed",
            vec![MANIFEST, ("src/lib.rs", &failed)],
            Suite::Cargo,
            Outcome::Assertion,
        ),
        (
            "warnings",
            vec![MANIFEST, ("src/lib.rs", &warnings)],
            Suite::Cargo,
            Outcome::Passed,
        ),
        (
            "noisy",
            vec![("test_a.py", &*noisy)],
            Suite::Unittest,
            Outcome::Passed,
        ),
        (
            "flood",
            vec![("test_a.py", &*flood)],
            Suite::Unittest,
            Outcome::Skipped,
        ),
    ];
    let mut shell = Shell::default();
    let result = async {
        let mut seen = Vec::new();
        for (name, files, suite, expected) in &rows {
            let project = python_project(files)?;
            let check = suites(&mut shell, &project, 90, &[*suite], &[])
                .await?
                .remove(0);
            seen.push((name, check, *suite, *expected));
        }
        // A tool result keeps the small limit.
        let tool = shell
            .check("yes hi | head -c 9000", &Project::default(), 30)
            .await?;
        Ok::<_, anyhow::Error>((seen, tool.output))
    }
    .await;
    let (seen, tool) = crate::finish(result, shell.close().await)?;
    for (name, check, suite, expected) in seen {
        assert_eq!(check.outcome, expected, "{name}: {}", check.details());
        assert!(check.diagnostic.len() <= 2048, "{name}");
        let report = check.report.as_ref().unwrap();
        assert_eq!(
            report.proves_pass(suite),
            expected == Outcome::Passed,
            "{name}"
        );
    }
    assert!(tool.contains("[truncated]"));
    Ok(())
}

#[cfg(test)]
#[test]
fn one_nested_crate_is_selected_only_without_another_suite() -> Result<()> {
    use Suite::{Cargo, TestsDir, Unittest};
    const ROOT: &str = "cargo test --offline --workspace";
    const BACKEND: &str = "cd backend && cargo test --offline --workspace";
    const SEVERAL: &str = "echo 'No single Cargo project; use /verify COMMAND' >&2";
    let layouts: &[(&[&str], &[Suite], &str)] = &[
        (&["Cargo.toml", "backend/Cargo.toml"], &[Cargo], ROOT),
        (&["backend/Cargo.toml"], &[Cargo], BACKEND),
        (
            &[
                "backend/Cargo.toml",
                "backend/crates/a/Cargo.toml",
                "web/package.json",
            ],
            &[Cargo],
            BACKEND,
        ),
        // Another suite keeps deciding, but the crate still resolves.
        (&["backend/Cargo.toml", "test_a.py"], &[Unittest], BACKEND),
        (
            &["backend/Cargo.toml", "tests/test_a.py"],
            &[TestsDir],
            BACKEND,
        ),
        (
            &["backend/Cargo.toml", "pkg/__init__.py", "pkg/test_a.py"],
            &[Unittest],
            BACKEND,
        ),
        (&["a/Cargo.toml", "b/Cargo.toml"], &[], SEVERAL),
        (
            &["backend/Cargo.toml", "backend2/x/Cargo.toml"],
            &[],
            SEVERAL,
        ),
        (&["tests/fixtures/x/Cargo.toml"], &[], SEVERAL),
        // Only plain directory names go into the shell command.
        (&["back end/Cargo.toml"], &[], SEVERAL),
        (&["$(id)/Cargo.toml"], &[], SEVERAL),
        (&["a;b/Cargo.toml"], &[], SEVERAL),
        (&["-x/Cargo.toml"], &[], SEVERAL),
        // As before: a task that removed its only manifest gets the error.
        (&["README.md"], &[], ROOT),
    ];
    for (paths, suites, command) in layouts {
        let files: Vec<_> = paths.iter().map(|path| (*path, "")).collect();
        let project = python_project(&files)?;
        assert_eq!(select(&project), *suites, "{paths:?}");
        assert_eq!(Cargo.command_for(&project), *command, "{paths:?}");
    }
    Ok(())
}

#[cfg(test)]
#[tokio::test]
async fn nested_crate_runs_and_unclear_ones_are_not_repairable() -> Result<()> {
    const MANIFEST: &str = "[package]\nname='sample'\nversion='0.1.0'\nedition='2021'\n";
    const PASS: &str = "#[test]\nfn value() {}\n";
    let registry = format!("{MANIFEST}[dependencies]\nserde='1'\n");
    let crate_ = |manifest, source| {
        vec![
            ("backend/Cargo.toml", manifest),
            ("backend/src/lib.rs", source),
        ]
    };
    let mut second = crate_(MANIFEST, PASS);
    second.push(("other/Cargo.toml", MANIFEST));
    let rows = [
        ("pass", crate_(MANIFEST, PASS), Outcome::Passed),
        (
            "fail",
            crate_(MANIFEST, "#[test]\nfn value() { panic!() }\n"),
            Outcome::Assertion,
        ),
        ("registry", crate_(&registry, PASS), Outcome::Dependency),
        ("second", second, Outcome::Skipped),
    ];
    let mut shell = Shell::default();
    let result = async {
        let mut seen = Vec::new();
        for (name, files, expected) in &rows {
            let project = python_project(files)?;
            let checks = suites(&mut shell, &project, 90, &[Suite::Cargo], &[]).await?;
            seen.push((name, checks[0].outcome, *expected));
        }
        Ok::<_, anyhow::Error>(seen)
    }
    .await;
    for (name, outcome, expected) in crate::finish(result, shell.close().await)? {
        assert_eq!(outcome, expected, "{name}");
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn src_joins_the_import_path_only_for_modules_found_nowhere_else() -> Result<()> {
    let command = |files: &[(&str, &str)], suite: Suite| -> Result<bool> {
        Ok(suite
            .command_for(&python_project(files)?)
            .contains(r#"sys.path.append("/work/src")"#))
    };
    const APP: (&str, &str) = ("src/app/core.py", "");
    for (line, joined) in [
        ("import app", true),
        ("import os, app.core as core", true),
        ("from app import core", true),
        ("from app.core import value", true),
        ("import application", false),
        ("from .app import core", false),
        ("# import app", false),
        // A fallback may already work without `src`.
        (" import app", false),
        ("import sys; sys.path.insert(0, 'src')\nimport app", false),
    ] {
        for (path, suite) in [
            ("test_a.py", Suite::Unittest),
            ("tests/test_a.py", Suite::TestsDir),
        ] {
            assert_eq!(
                command(&[APP, (path, line)], suite)?,
                joined,
                "{path} {line}"
            );
        }
    }
    let test = ("tests/test_a.py", "import app");
    for other in ["app.py", "app/core.py", "tests/app.py", "tests/app/core.py"] {
        assert!(
            !command(&[APP, test, (other, "")], Suite::TestsDir)?,
            "{other}"
        );
    }
    assert!(command(&[("src/app.py", ""), test], Suite::TestsDir)?);
    assert!(!command(&[test], Suite::TestsDir)?);
    let both = [
        ("tests/__init__.py", ""),
        ("src/app.py", ""),
        ("tests/test_a.py", "import app\nfrom .helper import x"),
    ];
    assert_eq!(
        Suite::TestsDir.command_for(&python_project(&both)?),
        r#"python3 -B -c 'import sys, unittest; sys.path.append("/work/src"); unittest.main(module=None)' discover -s tests -t ."#
    );
    assert!(!command(&both, Suite::Cargo)?);
    Ok(())
}

#[cfg(test)]
#[tokio::test]
async fn tests_package_src_layout_is_verified() -> Result<()> {
    let test = "import unittest\nfrom app import VALUE\nclass Case(unittest.TestCase):\n def test_value(self): self.assertEqual(VALUE, 1)\n";
    let files = |value| {
        [
            ("src/app/__init__.py", value),
            // Must not replace the standard library module.
            ("src/types.py", "raise RuntimeError('shadowed')\n"),
            ("tests/test_case.py", test),
        ]
    };
    let mut shell = Shell::default();
    let result = async {
        let mut seen = Vec::new();
        for value in [
            "VALUE = 1\n",
            "VALUE = 2\n",
            "import missing_module\nVALUE = 1\n",
        ] {
            let project = python_project(&files(value))?;
            let checks = suites(&mut shell, &project, 30, &select(&project), &[]).await?;
            seen.push(checks[0].outcome);
        }
        Ok::<_, anyhow::Error>(seen)
    }
    .await;
    assert_eq!(
        crate::finish(result, shell.close().await)?,
        [Outcome::Passed, Outcome::Assertion, Outcome::Dependency]
    );
    Ok(())
}
