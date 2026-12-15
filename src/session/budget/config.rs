//! Only budget defaults belong here. Never deserialize CLI options or session
//! state from a project file, even when the user explicitly selects it.
use super::{Limits, MAX_REPAIRS, Session};
use crate::project::sync::{Workspace, sidecar};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Deserializer};
use std::{num::NonZeroU64, path::Path};

#[derive(clap::Args)]
pub(in crate::session) struct Sources {
    /// Also use the reviewed .onetool.json budget settings here for this invocation
    #[arg(long, conflicts_with_all = ["no_config", "isolated", "export_result"])]
    project_config: bool,
    /// Ignore ~/.onetool/config.json and use only CLI flags and built-in defaults
    #[arg(long)]
    no_config: bool,
}

// Omission inherits; explicit null is not a way to remove a lower-layer limit.
fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    input: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(input).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    version: u8,
    #[serde(default, deserialize_with = "present")]
    turns: Option<NonZeroU64>,
    #[serde(default, deserialize_with = "present")]
    task_seconds: Option<NonZeroU64>,
    #[serde(default, deserialize_with = "present")]
    tokens: Option<NonZeroU64>,
    #[serde(default, deserialize_with = "present")]
    repairs: Option<u8>,
}

impl Settings {
    fn load(dir: &Path, file: &str) -> Result<Option<Self>> {
        let Some(bytes) =
            sidecar(dir, file, 16 * 1024).with_context(|| format!("cannot read {file}"))?
        else {
            return Ok(None);
        };
        // Serde also accepts positional arrays for structs; require named keys.
        ensure!(
            bytes.trim_ascii_start().starts_with(b"{"),
            "expected a JSON object in {file}"
        );
        let settings: Self = serde_json::from_slice(&bytes).map_err(|error| {
            anyhow::anyhow!(
                "invalid budget settings in {file} at line {}, column {}",
                error.line(),
                error.column()
            )
        })?;
        ensure!(
            settings.version == 1,
            "unsupported {file} version; expected 1"
        );
        ensure!(
            settings.repairs.is_none_or(|n| n <= MAX_REPAIRS),
            "repairs in {file} must be 0–{MAX_REPAIRS}"
        );
        Ok(Some(settings))
    }

    fn fill(self, limits: &mut Limits) {
        limits.turns = limits.turns.or(self.turns.map(NonZeroU64::get));
        let caps = &mut limits.caps;
        caps.task_seconds = caps.task_seconds.or(self.task_seconds.map(NonZeroU64::get));
        caps.tokens = caps.tokens.or(self.tokens.map(NonZeroU64::get));
        caps.repairs = caps.repairs.or(self.repairs);
    }
}

impl Sources {
    pub(in crate::session) fn check(&self, saved: &Session) -> Result<()> {
        ensure!(
            !self.project_config || saved.workspace.is_some(),
            "--project-config requires a synchronized session"
        );
        Ok(())
    }

    pub(in crate::session) fn apply(
        &self,
        limits: &mut Limits,
        account: &Path,
        cwd: &Path,
        saved: Option<&Session>,
    ) -> Result<()> {
        if self.no_config {
            return Ok(());
        }
        if self.project_config {
            let workspace = Workspace::bind(cwd, account)?;
            if let Some(session) = saved {
                self.check(session)?;
                ensure!(
                    session
                        .workspace
                        .as_ref()
                        .is_some_and(|w| w.root() == workspace.root()),
                    "resume from the original project directory"
                );
            }
            Settings::load(workspace.root(), ".onetool.json")?
                .context("--project-config requires .onetool.json in this directory")?
                .fill(limits);
        }
        if let Some(user) = Settings::load(account, "config.json")? {
            user.fill(limits);
        }
        Ok(())
    }
}
