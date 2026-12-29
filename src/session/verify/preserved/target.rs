//! Recognize a narrow, reproducible target, not arbitrary build instructions.
use super::{
    super::{Crate, crate_dir},
    Project, Suite,
};
use std::collections::BTreeSet;

pub(super) struct Target {
    pub suite: Suite,
    pub command: String,
    pub cases: BTreeSet<String>,
    pub path: String,
    /// The path as Cargo prints it, relative to the crate.
    pub runner: String,
}

fn identifier(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

impl Target {
    /// `project` is the checked copy; its layout decides the import root.
    pub fn select(
        path: &str,
        old: &str,
        new: &str,
        suites: &[Suite],
        project: &Project,
    ) -> Option<Self> {
        if [old, new]
            .iter()
            .any(|s| s.len() > crate::project::review::MAX_TEXT || s.contains(['\0', '\u{fffd}']))
        {
            return None;
        }
        let mut runner = path;
        let (suite, command, cases) = if let Some(name) = path.strip_suffix(".rs") {
            let (name, cd) = match crate_dir(project) {
                Crate::Root => (name, String::new()),
                Crate::Nested(dir) => {
                    runner = path.strip_prefix(dir)?.strip_prefix('/')?;
                    (runner.strip_suffix(".rs")?, format!("cd {dir} && "))
                }
                Crate::Unclear => return None,
            };
            let name = name.strip_prefix("tests/")?;
            if !identifier(name) || name.starts_with(|c: char| c.is_ascii_digit()) {
                return None;
            }
            rust(new)?;
            (
                Suite::Cargo,
                format!("{cd}cargo test --offline --test {name}"),
                rust(old)?,
            )
        } else {
            let stem = path.strip_suffix(".py")?;
            if !stem.split('/').all(identifier) {
                return None;
            }
            let (suite, module) = match stem.strip_prefix("tests/") {
                Some(file) if suites.contains(&Suite::TestsDir) => {
                    let package = super::super::relative_tests(project);
                    let prefix = if package { "tests." } else { "" };
                    (Suite::TestsDir, format!("{prefix}{file}"))
                }
                _ => (Suite::Unittest, stem.to_owned()),
            };
            let module = module.replace('/', ".");
            let file = stem.rsplit('/').next()?;
            if !file.starts_with("test") {
                return None;
            }
            python(new, &module)?;
            (
                suite,
                format!("{} -p {file}.py -v", suite.command_for(project)),
                python(old, &module)?,
            )
        };
        (suites.contains(&suite) && !cases.is_empty()).then(|| Self {
            suite,
            command,
            cases,
            path: path.into(),
            runner: runner.into(),
        })
    }
}

// Only independent top-level #[test] functions and imports. Reject helpers,
// modules and ambiguous boundaries instead of rolling back implementation.
fn rust(text: &str) -> Option<BTreeSet<String>> {
    let mut cases = BTreeSet::new();
    let mut depth = 0usize;
    let mut test = false;
    for line in text.lines() {
        let mut line = line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if depth == 0 {
            if line.starts_with("use ") && line.find(';') == line.len().checked_sub(1) {
                continue;
            }
            while let Some((attribute, rest)) =
                line.strip_prefix("#[").and_then(|s| s.split_once(']'))
            {
                match attribute {
                    "test" => test = true,
                    "ignore" | "should_panic" => (),
                    reason
                        if [
                            "ignore = \"",
                            "should_panic = \"",
                            "should_panic(expected = \"",
                        ]
                        .iter()
                        .any(|form| reason.starts_with(form)) => {}
                    _ => return None,
                }
                line = rest.trim_start();
                if !line.starts_with("#[") {
                    break;
                }
            }
            if line.is_empty() {
                continue;
            }
            let (name, body) = line.strip_prefix("fn ")?.split_once("()")?;
            if !test || !identifier(name) || !cases.insert(name.to_owned()) {
                return None;
            }
            test = false;
            line = body.trim_start();
            if !line.starts_with('{') {
                return None;
            }
        }
        for (i, c) in line.char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 && i + 1 != line.len() {
                        return None;
                    }
                }
                _ => (),
            }
        }
    }
    (depth == 0 && !test).then_some(cases)
}

fn python(text: &str, module: &str) -> Option<BTreeSet<String>> {
    let mut cases = BTreeSet::new();
    let mut classes = BTreeSet::new();
    let mut class = None;
    let mut indent = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let spaces = raw.len() - raw.trim_start().len();
        if spaces == 0 {
            class = None;
            indent = None;
            if (line.starts_with("import ") || line.starts_with("from ")) && !line.contains(';') {
                continue;
            }
            let (name, base) = line.strip_prefix("class ")?.split_once('(')?;
            if !identifier(name)
                || !classes.insert(name)
                || !matches!(base, "unittest.TestCase):" | "TestCase):")
            {
                return None;
            }
            class = Some(name);
        } else {
            let class = class?;
            let level = *indent.get_or_insert(spaces);
            if spaces > level {
                continue;
            }
            if spaces != level {
                return None;
            }
            if line.starts_with("@unittest.skip") || line.starts_with("@skip") || line == "pass" {
                continue;
            }
            let (name, _) = line.strip_prefix("def ")?.split_once('(')?;
            if name.len() + module.len() + class.len() > crate::shell::LIMIT
                || cases.len() >= crate::shell::LIMIT / " ... ok".len()
                || !name.starts_with("test")
                || !identifier(name)
                || !cases.insert(format!("{name} ({module}.{class}.{name})"))
            {
                return None;
            }
        }
    }
    Some(cases)
}
