//! Local recovery of a published project, not a rewind of the conversation.
use super::{Policy, Session, Workspace, journal, repl, verify};
use crate::project::{
    Project,
    sync::{check_storage_dir, sidecar},
};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

const MAX_PREVIEW: usize = 32 * 1024;

#[cfg(test)]
mod tests;

impl Session {
    pub(in crate::session) fn checkpoints(&self, dir: &Path) -> Result<()> {
        check_storage_dir(dir)?;
        let mut ids = Vec::new();
        let mut partial = false;
        for (index, item) in fs::read_dir(dir)?.enumerate() {
            if index >= 16_384 {
                partial = true;
                break;
            }
            let item = item?;
            let name = item.file_name();
            if let Some(raw) = name
                .to_str()
                .and_then(|s| s.strip_prefix("before-"))
                .and_then(|s| s.strip_suffix(".json"))
                && let Ok(id) = raw.parse::<u64>()
                && id > 0
                && id <= self.completed
                && id.to_string() == raw
                && item.file_type()?.is_file()
            {
                ids.push(id);
            }
        }
        ids.sort_unstable_by(|a, b| b.cmp(a));
        eprintln!("CHECKPOINTS  Pre-sync backups (validate with /restore N)");
        if ids.is_empty() {
            eprintln!("  No pre-sync backups found.");
        }
        for id in ids.iter().take(100) {
            eprintln!("  /restore {id}  |  before publication {id}");
        }
        if partial || ids.len() > 100 {
            eprintln!("  Partial list: scan or display limit reached.");
        }
        Ok(())
    }

    fn recovery_workspace(&self, cwd: &Path, account: &Path, id: u64) -> Result<Workspace> {
        ensure!(
            self.agent.coding_tools() && !self.mode.read_only(),
            "requires a writable four-tool session"
        );
        ensure!(
            self.active.is_none()
                && self.pending.is_empty()
                && !self.answer_pending
                && !self.held
                && !self.sync_conflict,
            "finish outstanding work and publication before restoring"
        );
        ensure!(id > 0 && id <= self.completed, "unknown checkpoint");
        ensure!(
            matches!(self.policy, Policy::Always | Policy::Ask),
            "--publish {} blocks restore",
            self.policy.name()
        );
        let workspace = self
            .workspace
            .as_ref()
            .context("isolated sessions have no host restore points")?;
        workspace.check(cwd, account)?;
        workspace.for_restore(&self.project)
    }

    fn restore_target(
        &self,
        dir: &Path,
        cwd: &Path,
        account: &Path,
        id: u64,
    ) -> Result<(Workspace, Project)> {
        let reverse = self.recovery_workspace(cwd, account, id)?;
        let original = journal::restore_source(dir, id, reverse.root(), &self.project)?;
        Ok((reverse, original))
    }

    // No mutable session, confirmation or journal installation on this path.
    pub(in crate::session) fn preview_history(
        &self,
        dir: &Path,
        cwd: &Path,
        account: &Path,
        id: u64,
        direction: repl::Direction,
    ) -> Result<()> {
        let workspace = self.recovery_workspace(cwd, account, id)?;
        let target = match direction {
            repl::Direction::Undo => {
                let before = journal::restore_source(dir, id, workspace.root(), &self.project)?;
                ensure!(
                    sidecar(dir, &format!("restore-{id}.json"), 1024 * 1024)?.is_none(),
                    "restore already started; inspect /restore {id} before retrying"
                );
                before
            }
            repl::Direction::Redo => {
                journal::redo_source(dir, id, workspace.root(), &self.project)?
            }
        };
        self.preview_paths(
            &target,
            format!(
                "{}     Publication {id} | affected paths only\n",
                direction.label()
            ),
        )?;
        workspace.prepare(&target)?;
        eprintln!("Preview only. No files written.");
        Ok(())
    }

    fn preview_paths(&self, target: &Project, mut preview: String) -> Result<()> {
        for (path, change) in target.changed_paths(&self.project) {
            preview.push_str(&format!("  {change}  {path:?}\n"));
            ensure!(
                preview.len() <= MAX_PREVIEW,
                "too many paths for a safe preview; restore blocked"
            );
        }
        eprint!("{preview}");
        Ok(())
    }

    pub(in crate::session) async fn restore_checkpoint(
        &mut self,
        dir: &Path,
        cwd: &Path,
        account: &Path,
        id: u64,
        apply: bool,
    ) -> Result<()> {
        let (reverse, original) = self.restore_target(dir, cwd, account, id)?;
        self.preview_paths(
            &original,
            format!("RESTORE  Before publication {id} | affected paths only\n"),
        )?;
        reverse.prepare(&original)?;
        if !apply {
            eprintln!("Preview only. Use /restore {id} apply to request confirmation.");
            return Ok(());
        }
        let target = verify::digest(&original)?;
        drop((reverse, original));
        eprint!("Replace these files and the saved project? Checks will be cleared. [y/N] ");
        io::stderr().flush()?;
        let reply = repl::input_line().await?;
        if !matches!(reply.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            eprintln!("RESTORE  Cancelled.");
            return Ok(());
        }
        self.apply_restore(dir, cwd, account, id, &target).await?;
        eprintln!("Restored checkpoint {id}. History retained; verification unavailable.");
        Ok(())
    }

    // Acquire the shared lock only after approval. Re-read all inputs and
    // preflight again under it. A dropped future never advances state.json.
    async fn apply_restore(
        &mut self,
        dir: &Path,
        cwd: &Path,
        account: &Path,
        id: u64,
        target: &str,
    ) -> Result<()> {
        let sessions = dir.parent().context("missing sessions directory")?;
        check_storage_dir(sessions)?;
        let _lock = crate::locking::acquire(&sessions.join("publish.lock")).await?;
        let (mut reverse, original) = self.restore_target(dir, cwd, account, id)?;
        ensure!(
            verify::digest(&original)? == target,
            "restore target changed after preview"
        );
        let state =
            sidecar(dir, "state.json", 32 * 1024 * 1024)?.context("missing session checkpoint")?;
        let mut next: Session = serde_json::from_slice(&state)
            .map_err(|_| anyhow::anyhow!("unreadable session checkpoint"))?;
        next.restore_context()?;
        ensure!(
            serde_json::to_vec(&next)? == serde_json::to_vec(self)?,
            "session changed; reopen before restoring"
        );
        next.agent.budget = self.agent.budget;
        next.project = original;
        next.plan = None;
        next.review = None;
        next.restore_context()?;
        ensure!(
            serde_json::to_vec(&next)?.len() <= 32 * 1024 * 1024,
            "restored checkpoint too large"
        );
        journal::install(
            dir,
            id,
            &mut reverse,
            &next.project,
            journal::Operation::Restore,
        )
        .await
        .with_context(|| {
            format!("restore paused; check local files and retry /restore {id} apply")
        })?;
        ensure!(
            sidecar(dir, "state.json", 32 * 1024 * 1024)?.as_deref() == Some(state.as_slice()),
            "session changed during restore; check host files before retrying"
        );
        next.save(dir).with_context(|| {
            format!("host restored but checkpoint save failed; retry /restore {id} apply")
        })?;
        *self = next;
        Ok(())
    }
}
