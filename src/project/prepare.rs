//! Local preparation only. A profile identifies inputs, never authorizes
//! execution, substitutes for verification or selects a project-supplied image.
use super::{Project, sync};
use crate::{session::verify, shell::DEV_IMAGE};
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    path::{Path, PathBuf},
};

#[cfg(test)]
mod tests;

const DEPS: &str = "offline_deps";

#[derive(clap::Args)]
#[command(
    after_help = "Run from the project directory. Review the filtered source and dependency files before trusting the printed SHA-256. Repeat with --expect HASH --output ../ready to create a new sibling project. No downloads, package resolution, Docker, model calls or test execution. See docs/runtime.md."
)]
pub(crate) struct Options {
    /// Pinned coding environment and local dependency layout
    #[arg(value_enum)]
    profile: Profile,
    /// Reviewed dependency sources in a separate sibling directory, copied under offline_deps/
    #[arg(long, value_name = "DIR")]
    deps: Option<PathBuf>,
    /// Compare the filtered inputs and pinned profile to a trusted SHA-256
    #[arg(long, value_name = "HASH")]
    expect: Option<String>,
    /// Export only after a match; omit for a read-only check
    #[arg(long, value_name = "NEW_DIR", requires = "expect")]
    output: Option<PathBuf>,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Profile {
    /// Cargo.toml and Cargo.lock; local Cargo path dependencies
    Rust,
    /// Python modules; import local sources from offline_deps
    Python,
}

impl Profile {
    fn label(self) -> &'static str {
        match self {
            Self::Rust => "rust-v1 | Rust/Cargo 1.99.1 | GCC 12.2.0",
            Self::Python => "python-v1 | Python 3.11.2 | unittest",
        }
    }

    fn applies(self, paths: &[&str]) -> bool {
        match self {
            Self::Rust => paths.contains(&"Cargo.toml"),
            Self::Python => paths
                .iter()
                .any(|p| p.ends_with(".py") || matches!(*p, "requirements.txt" | "pyproject.toml")),
        }
    }

    fn validate(self, project: &Project) -> Result<()> {
        let paths = project.tool_paths();
        ensure!(
            self.applies(&paths),
            "no matching profile inputs after workspace filtering"
        );
        if matches!(self, Self::Rust) {
            for path in ["Cargo.toml", "Cargo.lock"] {
                ensure!(
                    project
                        .manifest(path)?
                        .is_some_and(|s| !s.trim().is_empty()),
                    "rust profile requires a nonempty {path}; prepare a locked project first"
                );
            }
        }
        Ok(())
    }

    fn add_dependencies(self, project: &mut Project, deps: Project) -> Result<()> {
        ensure!(
            !project.0.keys().any(|p| p
                .split('/')
                .next()
                .is_some_and(|root| root.eq_ignore_ascii_case(DEPS)
                    || root.eq_ignore_ascii_case("offline_deps.py"))),
            "offline_deps conflicts with an existing project path"
        );
        let paths = deps.tool_paths();
        let suitable = match self {
            Self::Rust => {
                paths.iter().any(|p| p.ends_with(".rs"))
                    && paths
                        .iter()
                        .any(|p| *p == "Cargo.toml" || p.ends_with("/Cargo.toml"))
            }
            Self::Python => paths.iter().any(|p| p.ends_with(".py")),
        };
        ensure!(
            suitable,
            "no compatible dependency sources after filtering; use Rust path crates or unpacked Python modules"
        );
        for (path, file) in deps.0 {
            // The prefix adds one level to the workspace scanner's depth.
            ensure!(path.split('/').count() < 64, "dependency path too deep");
            project.0.insert(format!("{DEPS}/{path}"), file);
        }
        project.validate()
    }

    fn fingerprint(self, project: &Project) -> Result<String> {
        let mut hash = Sha256::new();
        hash.update(b"onetool-prepare-v1\0");
        hash.update(self.label());
        hash.update(b"\0");
        hash.update(DEV_IMAGE);
        hash.update(b"\0");
        hash.update(verify::digest(project)?);
        use std::fmt::Write;
        let mut hex = String::with_capacity(64);
        for byte in hash.finalize() {
            write!(hex, "{byte:02x}")?;
        }
        Ok(hex)
    }
}

pub(crate) fn describe(out: &mut impl Write, project: &Project) -> Result<()> {
    let paths = project.tool_paths();
    for profile in [Profile::Rust, Profile::Python] {
        if profile.applies(&paths) {
            writeln!(
                out,
                "[INFO] Preparation profile: {} (onetool prepare --help; unverified)",
                profile.label()
            )?;
        }
    }
    Ok(())
}

// Require peers of the source tree. No output inside either input, home
// storage or a caller-selected nested path. Never resolve a linked leaf.
fn sibling(root: &Path, path: &Path) -> Result<PathBuf> {
    let parent = root.parent().context("missing project parent")?;
    let requested = path.parent().context("missing directory parent")?;
    // Resolve only the leaf against the trusted parent, never caller-supplied ancestors.
    ensure!(
        requested == Path::new(".."),
        "use a sibling directory: ../NAME"
    );
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|name| sync::eligible(name))
        .context("expected an eligible sibling directory name")?;
    let dest = parent.join(name);
    ensure!(dest != root, "choose a separate sibling directory");
    Ok(dest)
}

impl Options {
    pub(crate) fn run(self) -> Result<()> {
        let account = crate::auth::account_dir()?;
        let root = std::env::current_dir()?.canonicalize()?;
        let (mut project, _) = sync::Workspace::preview(&root, &account)?;
        self.profile.validate(&project)?;
        if let Some(input) = self.deps {
            let input = sibling(&root, &input)?;
            sync::check_storage_dir(&input).context("expected an unlinked dependency directory")?;
            ensure!(
                input.canonicalize()? != root,
                "dependency directory overlaps project"
            );
            let (deps, _) = sync::Workspace::preview(&input, &account)?;
            self.profile.add_dependencies(&mut project, deps)?;
        }
        let fingerprint = self.profile.fingerprint(&project)?;
        eprintln!(
            "{} | {DEV_IMAGE} | {} filtered files | dependencies and tests unverified",
            self.profile.label(),
            project.0.len()
        );
        if let Some(expected) = &self.expect {
            ensure!(
                fingerprint.eq_ignore_ascii_case(expected),
                "profile SHA-256 mismatch; review the image, project and dependency inputs"
            );
        }
        if let Some(output) = self.output {
            ensure!(self.expect.is_some(), "export requires --expect HASH");
            let output = sibling(&root, &output)?;
            project.export(&output)?;
            eprintln!("Prepared a new project. Run onetool doctor and verification there.");
        }
        writeln!(std::io::stdout(), "{fingerprint}")?;
        Ok(())
    }
}
