//! One guarded publication per answered task. The journal only restricts
//! retries; policy, path and host checks still run independently on each attempt.
use super::{Workspace, verify, write_json};
use crate::project::{Project, sync::sidecar};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    version: u8,
    answer: u64,
    root: std::path::PathBuf,
    baseline: String,
    target: String,
    total: usize,
    // Number of consecutive entries confirmed in the sorted content delta.
    completed: usize,
}

pub(super) async fn publish(
    dir: &Path,
    answer: u64,
    workspace: &mut Workspace,
    project: &Project,
) -> Result<Option<Project>> {
    let mut batch = workspace.prepare(project)?;
    let name = format!("publish-{answer}.json");
    let existing = sidecar(dir, &name, 1024 * 1024)?;
    if existing.is_none() && !batch.needs_writes() {
        return workspace.finish_publication().map(Some);
    }
    let before = batch.baseline()?;
    let mut journal = Journal {
        version: 1,
        answer,
        root: batch.root().to_owned(),
        baseline: verify::digest(before)?,
        target: verify::digest(project)?,
        total: batch.len(),
        completed: 0,
    };
    if let Some(bytes) = &existing {
        let prior: Journal =
            serde_json::from_slice(bytes).context("unreadable publication journal")?;
        ensure!(
            prior.version == journal.version
                && prior.answer == answer
                && prior.root == journal.root
                && prior.baseline == journal.baseline
                && prior.target == journal.target
                && prior.total == journal.total,
            "publication journal does not match checkpoint"
        );
        journal.completed = prior.completed;
    }
    let backup = format!("before-{answer}.json");
    if let Some(bytes) = sidecar(dir, &backup, 32 * 1024 * 1024)? {
        ensure!(
            bytes == serde_json::to_vec(before)?,
            "publication backup does not match checkpoint"
        );
    } else {
        ensure!(existing.is_none(), "missing publication backup");
        write_json(dir, &backup, before)?;
    }
    batch.resume(journal.completed)?;
    if existing.is_none() {
        write_json(dir, &name, &journal).context("record publication intent")?;
    }
    while let Some(completed) = batch.install_next()? {
        journal.completed = completed;
        write_json(dir, &name, &journal).context("record publication progress")?;
        // No await between a replacement and its progress record. Dropping
        // this future releases the publication lock with the baseline intact.
        if completed < journal.total {
            tokio::task::yield_now().await;
        }
    }
    eprintln!("Synced {} file(s).", journal.total);
    workspace.finish_publication().map(Some)
}
