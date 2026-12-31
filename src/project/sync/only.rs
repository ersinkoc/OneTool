//! The part of a large project that a session works on (`--only`). It narrows
//! the import filter and never admits a file that the filter leaves out.
use super::{Project, Rules, admit};
use crate::session::verify::select;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fmt::{Display, Formatter},
    fs,
    path::Path,
};

const PATHS: usize = 64;
/// All paths together: they are part of every request.
const BYTES: usize = 4096;

/// Slash-separated files and directories below the root. Empty: everything.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Only(Vec<String>);

impl Only {
    /// Check the spelling of the arguments. `.` alone selects the whole project.
    pub(crate) fn parse(args: &[String]) -> Result<Self> {
        let mut paths = Vec::new();
        for arg in args {
            let path = if cfg!(windows) {
                arg.replace('\\', "/")
            } else {
                arg.clone()
            };
            let path = path.strip_suffix('/').unwrap_or(&path);
            let path = path.strip_prefix("./").unwrap_or(path);
            if path == "." {
                ensure!(args.len() == 1, "--only . selects everything; use it alone");
                return Ok(Self::default());
            }
            ensure!(
                path.len() <= 1024
                    && path.split('/').all(|p| !matches!(p, "" | "." | ".."))
                    && !(cfg!(windows) && path.contains(':')),
                "--only {arg:?}: expected a file or directory below the project directory"
            );
            paths.push(path.to_owned());
        }
        ensure!(
            paths.len() <= PATHS && paths.iter().map(String::len).sum::<usize>() <= BYTES,
            "--only accepts up to {PATHS} paths and {BYTES} bytes; name a directory instead"
        );
        paths.sort_unstable();
        paths.dedup();
        Ok(Self(paths))
    }

    /// The argument of `/only`: `PATH` or `.` replaces the selection, `+ PATH`
    /// adds to it and `- PATH` removes from it. One path, which may have spaces.
    pub(crate) fn edit(&self, arg: &str) -> Result<Self> {
        let (op, path) = match arg.split_once(char::is_whitespace) {
            Some((op @ ("+" | "-"), path)) => (op, path.trim()),
            _ => ("", arg),
        };
        let one = Self::parse(&[path.to_owned()])?;
        if op.is_empty() {
            return Ok(one);
        }
        ensure!(
            !self.is_empty(),
            "the whole project is selected; /only PATH narrows it"
        );
        let path = one
            .0
            .first()
            .context("use /only . to select the whole project")?;
        let mut paths = self.0.clone();
        if op == "+" {
            paths.push(path.clone());
            return Self::parse(&paths);
        }
        paths.retain(|p| p != path);
        ensure!(
            paths.len() < self.0.len(),
            "{path:?} is not in the selection: {self}"
        );
        // An empty selection means everything: never get there by removing.
        ensure!(
            !paths.is_empty(),
            "{path:?} is the only selected path; use /only . to select the whole project"
        );
        Ok(Self(paths))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `path` is selected, by itself or through a directory above it.
    pub(super) fn covers(&self, path: &str) -> bool {
        self.0.is_empty() || self.0.iter().any(|only| below(path, only))
    }

    /// `path` is selected or is a directory on the way to a selected path.
    pub(super) fn reaches(&self, path: &str) -> bool {
        self.covers(path) || self.0.iter().any(|only| below(only, path))
    }

    /// Every path must exist and pass the import filter: a typing error must
    /// not read as an empty project. Reads names and ignore files only.
    pub(super) fn locate(&self, root: &Path) -> Result<()> {
        let mut rules = Rules::default();
        for only in &self.0 {
            let (mut dir, mut prefix) = (root.to_owned(), String::new());
            let mut parts = only.split('/').peekable();
            while let Some(part) = parts.next() {
                let entry = find(&dir, part).with_context(|| format!("--only {only:?}"))?;
                let Some((relative, meta)) = admit(&mut rules, root, &prefix, &entry)? else {
                    bail!(
                        "--only {only:?} is excluded by the import filter: hidden, linked or sensitive names, build directories, .gitignore or .onetoolignore"
                    );
                };
                ensure!(
                    meta.is_dir() || (meta.is_file() && parts.peek().is_none()),
                    "--only {only:?} is not a file or directory"
                );
                dir = entry.path();
                prefix = format!("{relative}/");
            }
        }
        Ok(())
    }

    /// `__init__.py` files that the selection leaves out in the directories above
    /// its paths, if a Python suite is found with them and none without. Names
    /// only: the user decides whether to add them.
    pub(crate) fn missing_packages(&self, root: &Path, project: &Project) -> Vec<String> {
        if self.is_empty() || !select(project).is_empty() {
            return Vec::new();
        }
        // The ignore rules are read by canonical path.
        let Ok(root) = root.canonicalize() else {
            return Vec::new();
        };
        let above: BTreeSet<_> = self
            .0
            .iter()
            .flat_map(|path| path.match_indices('/').map(|(end, _)| &path[..end]))
            .map(|dir| format!("{dir}/__init__.py"))
            .filter(|path| !self.covers(path))
            .collect();
        let mut more = project.clone();
        // A hint only: skip what cannot be selected or read.
        let missing: Vec<_> = above
            .into_iter()
            .filter(|path| {
                Self(vec![path.clone()]).locate(&root).is_ok() && root.join(path).is_file()
            })
            .collect();
        for path in &missing {
            more.0.insert(path.clone(), (String::new(), false));
        }
        if select(&more).is_empty() {
            return Vec::new();
        }
        missing
    }

    /// Fixed text around the user's own arguments, sent with each request.
    pub(crate) fn instruction(&self) -> String {
        if self.0.is_empty() {
            return String::new();
        }
        format!(
            " /work holds only these parts of a larger project: {}. Its other files exist but are not here, so something that seems to be missing may be one of them. Do not recreate it, and do not create files outside these paths: they are not kept. If the task needs another part, name it in your answer.",
            serde_json::json!(self.0)
        )
    }
}

/// Exact spelling, also where the file system ignores case.
fn find(dir: &Path, part: &str) -> Result<fs::DirEntry> {
    let mut close = None;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if name == part {
            return Ok(entry);
        }
        if name.to_lowercase() == part.to_lowercase() {
            close = Some(name.to_owned());
        }
    }
    match close {
        Some(name) => bail!("{part:?} does not exist; did you mean {name:?}?"),
        None => bail!("{part:?} does not exist in this project"),
    }
}

fn below(path: &str, dir: &str) -> bool {
    path.strip_prefix(dir)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

impl Display for Only {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        if self.0.is_empty() {
            return f.write_str("whole project");
        }
        for (i, path) in self.0.iter().enumerate() {
            write!(f, "{}{path:?}", if i > 0 { ", " } else { "" })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
