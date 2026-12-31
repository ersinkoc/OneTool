//! Render the same checkpoint for delivery, /status and /checks. Never infer
//! verification from the answer, build output or a manual command.
use super::{Outcome, Plan, Session, progress, verify};
use anyhow::Result;

impl Session {
    // Failed saves may leave the in-memory session ahead of the checkpoint.
    // Don't report unfinished tools, unsaved usage or unacknowledged delivery.
    pub(in crate::session) fn report_failure(dir: &std::path::Path) {
        let report = Self::load(dir).and_then(|saved| {
            let status = if saved.answer_pending {
                "delivery pending"
            } else {
                "paused"
            };
            saved.task_stats.report(status, &saved.usage);
            saved.report_outcome()
        });
        if report.is_err() {
            eprintln!("Could not read the last checkpoint; saved progress unknown.");
        }
    }

    pub(in crate::session) fn change_counts(&self) -> Option<crate::project::SnapshotChanges> {
        self.workspace
            .as_ref()
            .and_then(|w| w.baseline())
            .map(|before| self.project.changes_since(before))
            .or_else(|| self.review.as_ref().map(|r| r.counts(&self.project)))
    }

    pub(in crate::session) fn report_outcome(&self) -> Result<()> {
        let changes = self.change_counts().map_or_else(
            || "changes unavailable".into(),
            |c| format!("+{} ~{} -{}", c.added, c.modified, c.removed),
        );
        let usage = self
            .task_usage
            .as_ref()
            .map_or_else(|| "usage unavailable".into(), |u| u.total_label());
        eprintln!("{}", self.outcome()?);
        eprintln!(
            "SAVED    state.json | {changes} | {} | {usage}",
            self.metrics.duration()
        );
        eprintln!("MODEL    Session: {}", self.metrics.calls());
        let next = if self.sync_conflict {
            "Preserve the host edit; recover with --resume NAME --export NEW_DIR."
        } else if self.answer_pending {
            "Retry delivery with onetool --resume NAME."
        } else if self.active.is_some() {
            "Continue from the checkpoint with onetool --resume NAME."
        } else if self.held {
            "Review /diff or use /export NEW_DIR."
        } else if let Some(plan) = &self.plan {
            plan.next_action(self.partial())
        } else {
            "Review /last."
        };
        eprintln!("NEXT     {next}");
        Ok(())
    }

    pub(in crate::session) fn show_checks(&self) -> Result<()> {
        self.report_outcome()?;
        let Some(plan) = &self.plan else {
            eprintln!("CHECKS   No saved verification plan.");
            return Ok(());
        };
        let hash = verify::digest(&self.project)?;
        eprintln!("CHECKS   {} | snapshot {hash}", plan.status(&hash));
        plan.show_preserved(&hash);
        for suite in &plan.suites {
            if !plan.checks.iter().any(|e| e.check == suite.reason()) {
                eprintln!("Required: {} | not run", suite.command_for(&self.project));
            }
        }
        for (scope, check) in plan
            .baseline
            .iter()
            .map(|e| ("Baseline", e))
            .chain(plan.checks.iter().map(|e| ("Required", e)))
            .chain(plan.manual.iter().map(|e| ("Manual", e)))
        {
            let stale = if scope != "Baseline" && check.snapshot != hash {
                " [stale]"
            } else {
                ""
            };
            eprintln!("{scope}{stale}: {}", check.details());
            if let Some(command) = check.report.as_ref().and_then(|r| r.command.as_deref()) {
                eprintln!("  Command: {}", progress::snippet(command, 240));
            }
            if let Some(hint) = recovery(check.outcome, self.partial()) {
                eprintln!("  {hint}");
            }
        }
        Ok(())
    }
}

fn recovery(outcome: Outcome, partial: bool) -> Option<&'static str> {
    match outcome {
        Outcome::Dependency if partial => Some(
            "Select the missing part too with /only + PATH, or run onetool doctor for missing offline dependencies.",
        ),
        Outcome::Dependency => {
            Some("Run onetool doctor; supply missing offline dependencies before /verify.")
        }
        Outcome::Environment => {
            Some("Run onetool doctor; check the offline toolchain and resources before /verify.")
        }
        _ => None,
    }
}

impl Plan {
    fn next_action(&self, partial: bool) -> &'static str {
        if self
            .preserved
            .as_ref()
            .is_some_and(|p| matches!(p.summary(), "failed" | "unavailable"))
        {
            "Inspect preserved regressions in /checks and /diff; rerun with /verify."
        } else if let Some(action) = self
            .checks
            .iter()
            .find_map(|e| recovery(e.outcome, partial))
        {
            action
        } else if self.checks.iter().any(|e| e.outcome != Outcome::Passed) {
            "Inspect /checks; rerun required suites with /verify."
        } else if self.mode == super::Mode::Inspect {
            "Review /last."
        } else if self.suites.is_empty() {
            "No supported suite; use /verify COMMAND for a manual check."
        } else if self.checks.is_empty() {
            "Use /verify to run required suites."
        } else {
            "Review /changes and /checks."
        }
    }
}
