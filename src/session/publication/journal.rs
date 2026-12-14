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

// Reverse publication is valid only for a complete, matching forward record.
pub(super) fn restore_source(
    dir: &Path,
    answer: u64,
    root: &Path,
    current: &Project,
) -> Result<Project> {
    completed_source(dir, answer, root, current, Operation::Publish)
}

// A redo candidate must round-trip through both completed operations:
// published -> restored (current), then back to the same published project.
pub(super) fn redo_source(
    dir: &Path,
    answer: u64,
    root: &Path,
    current: &Project,
) -> Result<Project> {
    let published = completed_source(dir, answer, root, current, Operation::Restore)?;
    let before = restore_source(dir, answer, root, &published)?;
    ensure!(
        verify::digest(&before)? == verify::digest(current)?,
        "restore does not match the original publication"
    );
    Ok(published)
}

fn completed_source(
    dir: &Path,
    answer: u64,
    root: &Path,
    current: &Project,
    operation: Operation,
) -> Result<Project> {
    let (name, backup) = operation.files(answer);
    let data = sidecar(dir, &name, 1024 * 1024)?.context(match operation {
        Operation::Publish => "no publication journal for this checkpoint",
        Operation::Restore => "no completed restore for this checkpoint",
    })?;
    let journal: Journal = serde_json::from_slice(&data)
        .map_err(|_| anyhow::anyhow!("invalid publication journal"))?;
    ensure!(
        journal.version == 1
            && journal.answer == answer
            && journal.root == root
            && journal.completed == journal.total
            && journal.total > 0,
        "incomplete or mismatched publication journal"
    );
    ensure!(
        journal.target == verify::digest(current)?,
        "saved project no longer matches this publication; check newer checkpoints first"
    );
    let bytes = sidecar(dir, &backup, 32 * 1024 * 1024)?
        .with_context(|| format!("missing backup {backup}"))?;
    let original: Project =
        serde_json::from_slice(&bytes).map_err(|_| anyhow::anyhow!("invalid pre-sync backup"))?;
    original.validate()?;
    ensure!(
        serde_json::to_vec(&original)? == bytes && journal.baseline == verify::digest(&original)?,
        "backup does not match publication journal"
    );
    ensure!(
        current.changes_since(&original).removed == 0
            && journal.total == current.content_writes_since(&original),
        "invalid publication delta"
    );
    Ok(original)
}

pub(super) async fn publish(
    dir: &Path,
    answer: u64,
    workspace: &mut Workspace,
    project: &Project,
) -> Result<Option<Project>> {
    install(dir, answer, workspace, project, Operation::Publish).await
}

pub(super) enum Operation {
    Publish,
    Restore,
}

impl Operation {
    fn files(&self, answer: u64) -> (String, String) {
        match self {
            Self::Publish => (
                format!("publish-{answer}.json"),
                format!("before-{answer}.json"),
            ),
            Self::Restore => (
                format!("restore-{answer}.json"),
                format!("prior-{answer}.json"),
            ),
        }
    }
}

pub(super) async fn install(
    dir: &Path,
    answer: u64,
    workspace: &mut Workspace,
    project: &Project,
    operation: Operation,
) -> Result<Option<Project>> {
    let mut batch = workspace.prepare(project)?;
    let (name, backup) = operation.files(answer);
    let existing = sidecar(dir, &name, 1024 * 1024)?;
    if matches!(operation, Operation::Publish) && existing.is_none() && !batch.needs_writes() {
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
