//! Opt-in host publication. Keep the existing guarded write path for all policies.
use super::{Review, Rules, Session, Workspace, repl, verify, write_json};
use crate::{agent::Step, shell::ToolResult, tools::FileCall};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{io::Write, path::Path};

mod journal;
mod restore;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Policy {
    // What a checkpoint without a policy field means. Saving omits this value,
    // so changing it would change old checkpoints. The CLI default for a new
    // session is WorkingMode::default_policy.
    #[default]
    Always,
    Verified,
    Ask,
    Never,
}

impl Policy {
    pub(super) fn automatic(&self) -> bool {
        *self == Self::Always
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Verified => "verified",
            Self::Ask => "ask",
            Self::Never => "never",
        }
    }
}

/// At most eight paths as JSON strings, so a name cannot pose as other text.
fn listed(paths: &[&str]) -> String {
    let mut text = paths
        .iter()
        .take(8)
        .map(|path| json!(path).to_string())
        .collect::<Vec<_>>()
        .join(", ");
    if paths.len() > 8 {
        text.push_str(&format!(" and {} more", paths.len() - 8));
    }
    text
}

impl Session {
    // v1 readers retry every outstanding baseline automatically. They must
    // reject restricted checkpoints rather than silently reverting to Always.
    pub(super) fn set_policy(&mut self, policy: Policy) -> Result<()> {
        ensure!(
            self.workspace.is_some(),
            "--publish requires a synchronized session"
        );
        self.mode.check_policy(policy)?;
        self.policy = policy;
        if self.mode.automatic() {
            self.version = if policy.automatic() { 1 } else { 2 };
        }
        Ok(())
    }

    pub(super) fn publication_status(&self) -> &'static str {
        match &self.workspace {
            None => "isolated",
            Some(_) if self.held => "held",
            Some(w) if w.pending() && self.sync_conflict => "conflict",
            Some(w) if w.pending() => "pending",
            Some(_) => "sync complete",
        }
    }

    pub(super) async fn resume_policy(
        &mut self,
        policy: Policy,
        dir: &Path,
        can_prompt: bool,
    ) -> Result<()> {
        let changed = self.policy != policy;
        self.set_policy(policy)?;
        if self.held && policy != Policy::Never {
            // Explicit reconsideration, never an implicit retry on plain resume.
            // Keep the durable hold until the guarded write succeeds.
            self.publish_changes(dir, can_prompt).await?;
        } else if changed {
            self.save(dir)?;
        }
        Ok(())
    }

    pub(super) fn pending_preview(&self, preview: Option<&str>) -> Result<String> {
        let before = self
            .workspace
            .as_ref()
            .and_then(Workspace::baseline)
            .context("no pending changes")?;
        let mut review = Review::Baseline(before.clone());
        review.finish(&self.project);
        review.render(&self.project, preview)
    }

    /// What the current task itself asked to leave alone. The model hears only
    /// of these; `protected` also keeps the limits of earlier unpublished tasks.
    pub(super) fn task_rules(&self) -> Rules {
        self.plan
            .as_ref()
            .filter(|plan| plan.allows_edits())
            .map(super::workflow::Plan::rules)
            .unwrap_or_default()
    }

    /// Protected files that an unpublished change touches.
    fn protected_changes(&self) -> Vec<&str> {
        self.baseline()
            .map(|before| self.protected.changed(before, &self.project))
            .unwrap_or_default()
    }

    /// Refuse a patch to an untouched protected file at once, so that the model
    /// can choose another way before the work is done.
    pub(super) fn protected_patch(&self, step: &Step) -> Option<ToolResult> {
        let Step::File {
            action: FileCall::ApplyPatch(patch),
            ..
        } = step
        else {
            return None;
        };
        let before = self.baseline()?;
        let rules = self.task_rules();
        let path = std::iter::once(&patch.path)
            .chain(patch.more().iter().map(|edit| &edit.path))
            .find(|path| rules.refuses(path, before, &self.project))?;
        Some(ToolResult {
            output: format!(
                "Protected by the user's request: {}. No changes were made. Solve the task without editing it, or explain why that is not possible.",
                json!(path)
            ),
            success: false,
            changed: false,
            report: None,
        })
    }

    /// Tell the model after a step that a protected file differs.
    pub(super) fn protection_note(&self) -> String {
        let rules = self.task_rules();
        let changed = self
            .baseline()
            .map(|before| rules.changed(before, &self.project))
            .unwrap_or_default();
        match changed[..] {
            [] => String::new(),
            ref paths => format!(
                "\n[OneTool: protected by the user's request but changed: {}. Restore the original content, or nothing will be synced.]",
                listed(paths)
            ),
        }
    }

    async fn allow_publication(&self, prompt: bool) -> Result<bool> {
        let Some(before) = self.workspace.as_ref().and_then(Workspace::baseline) else {
            return Ok(true);
        };
        self.mode.check_policy(self.policy)?;
        let protected = self.protected_changes();
        if (self.policy.automatic() && !self.mode.read_only() && protected.is_empty())
            || self.project.changes_since(before) == Default::default()
        {
            return Ok(true);
        }
        ensure!(
            !self.mode.read_only(),
            "read-only mode cannot publish changes"
        );
        let hash = verify::digest(&self.project)?;
        let plan = self.plan.as_ref();
        let status = plan.map_or("unavailable", |p| p.status(&hash));
        // A later inspection or disposable test must not release prior edits.
        let writable = plan.is_none_or(|p| p.allows_edits());
        if !protected.is_empty() {
            eprintln!(
                "PROTECTED  Your request said to leave these alone, but they changed: {}",
                listed(&protected)
            );
        }
        // Only a person who sees the change can release it.
        let allowed = writable
            && (protected.is_empty() || self.policy == Policy::Ask)
            && match self.policy {
                Policy::Always => true,
                Policy::Never => false,
                Policy::Verified => {
                    plan.is_some_and(|p| p.verified_for_publication(&self.project, &hash))
                }
                Policy::Ask if !prompt => false,
                Policy::Ask => {
                    self.review_preserved()?;
                    eprint!(
                        "{}",
                        crate::progress::diff(&self.pending_preview(Some(""))?)
                    );
                    eprint!("Publish these changes? Verification: {status} [y/N] ");
                    std::io::stderr().flush()?;
                    // No approval is persisted or reused. The session remains
                    // exclusively owned and this snapshot is borrowed throughout.
                    let line = repl::input_line().await?;
                    matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes")
                }
            };
        if !allowed {
            let reason = if !writable {
                "read-only task"
            } else if !protected.is_empty() {
                "protected files changed"
            } else {
                self.policy.name()
            };
            let approve = if protected.is_empty() || !writable {
                ""
            } else {
                ", approve with --resume NAME --publish ask"
            };
            eprintln!(
                "Publication held ({reason}; verification: {status}). Review with /diff{approve} or copy with /export NEW_DIR."
            );
        }
        Ok(allowed)
    }

    // At-least-once delivery: never acknowledge before both publication and flush.
    pub(super) async fn publish(
        &mut self,
        dir: &Path,
        out: &mut impl super::automation::Delivery,
    ) -> Result<()> {
        if !self.answer_pending {
            return Ok(());
        }
        if !self.held {
            self.publish_changes(dir, out.can_prompt()).await?;
        }
        out.deliver(self)?;
        self.answer_pending = false;
        if let Err(error) = self.save(dir) {
            self.answer_pending = true;
            return Err(
                error.context("could not acknowledge the saved answer; resume may print it again")
            );
        }
        if crate::progress::quiet() {
            eprintln!("{}", self.outcome()?);
        } else {
            self.task_stats.report("answered", &self.usage);
            self.report_outcome()?;
        }
        Ok(())
    }

    async fn publish_changes(&mut self, dir: &Path, prompt: bool) -> Result<()> {
        if !self.allow_publication(prompt).await? {
            self.held = true;
            self.sync_conflict = false;
            return self.save(dir).context("could not checkpoint held changes");
        }
        let synced = if let Some(workspace) = &mut self.workspace
            && workspace.pending()
        {
            // Cover the entire check-and-write window, including overlapping project roots.
            // Never hold this lock during inference, tool calls or stdout delivery.
            let root = dir.parent().context("missing sessions directory")?;
            let _publishing = crate::locking::acquire(&root.join("publish.lock"))
                .await
                .context("cannot lock workspace publication; checkpoint retained")?;
            crate::progress::routine(format_args!("Sync: checking workspace changes"));
            let result = journal::publish(dir, self.completed, workspace, &self.project).await;
            drop(_publishing);
            if let Err(error) = &result {
                let conflict = error.is::<crate::project::sync::Conflict>();
                if self.sync_conflict != conflict {
                    self.sync_conflict = conflict;
                    // Do not commit any newly enqueued prompts on a failed retry.
                    if Self::load(dir)
                        .and_then(|mut saved| {
                            saved.sync_conflict = conflict;
                            saved.save(dir)
                        })
                        .is_err()
                    {
                        eprintln!("Could not save sync status; prior checkpoint retained");
                    }
                }
            }
            self.review = result
                .context("sync paused; checkpoint retained. Preserve conflicting local files and merge an exported copy separately")?
                .map(Review::Baseline);
            self.held = false;
            self.sync_conflict = false;
            self.protected = Default::default();
            true
        } else {
            false
        };
        if let Some(review) = &mut self.review {
            review.finish(&self.project);
        }
        if synced {
            // Commit publication with delivery still pending. A failed flush or
            // acknowledgement must not recheck later host edits on resume.
            self.save(dir).context(
                "sync finished but could not save its checkpoint; resume will recheck local files",
            )?;
        }
        Ok(())
    }
}
