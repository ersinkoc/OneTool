use super::{Limits, Session, Shell, Suite, verify};
use anyhow::{Context, Result};
use verify::Skips;

impl Session {
    /// Run the required suites. A suite that passes apart from skipped tests is
    /// accepted only if all of them were already skipped before every pending
    /// edit. In a synchronized session that means the last published project,
    /// never the task start: an earlier task may still hold the edit that
    /// disabled a test. An isolated session publishes nothing and has only the
    /// task start.
    pub(super) async fn check_required(
        &mut self,
        shell: &mut Shell,
        limits: &Limits,
        retry: bool,
    ) -> Result<()> {
        let plan = self.plan.as_ref().context("missing plan")?;
        let seconds = limits.command_seconds;
        let mut checks =
            verify::suites(shell, &self.project, seconds, &plan.suites, &plan.baseline).await?;
        let mut known = plan.known_skips.clone();
        if retry {
            known.retain(|(_, skips)| skips.is_some());
        }
        for (check, suite) in checks.iter_mut().zip(&plan.suites) {
            if !check.only_skips() {
                continue;
            }
            if !known.iter().any(|(known, _)| known == suite) {
                let unchanged = self
                    .baseline()
                    .is_some_and(|before| before.same_files(&self.project));
                let skips = if unchanged {
                    check.skips().cloned()
                } else {
                    self.reference_skips(shell, seconds, *suite).await
                };
                known.push((*suite, skips));
            }
            let reference = known.iter().find(|(known, _)| known == suite);
            check.accept_skips(reference.and_then(|(_, skips)| skips.as_ref()));
        }
        let plan = self.plan.as_mut().context("missing plan")?;
        plan.checks = checks;
        plan.known_skips = known;
        Ok(())
    }

    /// A failed or interrupted reference run only leaves the skips unknown.
    pub(super) async fn reference_skips(
        &self,
        shell: &mut Shell,
        seconds: u64,
        suite: Suite,
    ) -> Option<Skips> {
        let before = self.baseline()?;
        if !verify::select(before).contains(&suite) {
            return None;
        }
        verify::reference_skips(shell, before, seconds, suite)
            .await
            .ok()
            .flatten()
    }
}
