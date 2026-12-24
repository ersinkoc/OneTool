use super::{Plan, Project, Session, Shell, verify};
use crate::project::review::{Review, changed_tests};
use anyhow::{Context, Result};
use verify::preserved::Preserved;

impl Session {
    fn originals(&self) -> Option<&Project> {
        self.baseline().or(match &self.review {
            Some(Review::Changes { originals, .. }) => Some(originals),
            _ => None,
        })
    }

    // A legacy pass cannot establish replay of an edited target. Don't run
    // anything during load, inspection, publication or result export.
    pub(in crate::session) fn restore_preserved(&mut self) -> Result<()> {
        if let Some(plan) = &self.plan
            && !plan.checks.is_empty()
        {
            let missing = match &plan.preserved {
                Some(result) => !result.current(&verify::digest(&self.project)?),
                None => match self.originals() {
                    Some(before) => !changed_tests(before, &self.project)?.is_empty(),
                    None => plan.allows_edits() && plan.milestone > 0,
                },
            };
            if missing && let Some(plan) = &mut self.plan {
                plan.preserved = Some(Preserved::missing(String::new()));
            }
        }
        Ok(())
    }

    async fn replay(&self, plan: &Plan, shell: &mut Shell, seconds: u64, hash: &str) -> Preserved {
        Preserved::run(
            shell,
            self.originals(),
            &self.project,
            seconds,
            &plan.suites,
            (&plan.baseline, &plan.known_skips),
            hash.to_owned(),
        )
        .await
    }

    pub(super) async fn check_preserved(
        &mut self,
        shell: &mut Shell,
        seconds: u64,
        hash: &str,
        manual: bool,
    ) -> Result<()> {
        let plan = self.plan.as_ref().context("missing plan")?;
        if !manual && plan.preserved.as_ref().is_some_and(|p| p.current(hash)) {
            return Ok(());
        }
        let mut result = self.replay(plan, shell, seconds, hash).await;
        // A task may enable the last skipped test, so only the replay has skips.
        if let Some(suite) = result.unknown_skips(&plan.known_skips) {
            let known = self.reference_skips(shell, seconds, suite).await;
            self.plan
                .as_mut()
                .context("missing plan")?
                .known_skips
                .push((suite, known));
            let plan = self.plan.as_ref().context("missing plan")?;
            result = self.replay(plan, shell, seconds, hash).await;
        }
        if result.status(hash) != "not applicable" {
            eprintln!("PRESERVED {}", result.status(hash));
        }
        self.plan.as_mut().context("missing plan")?.preserved = Some(result);
        Ok(())
    }

    pub(in crate::session) fn review_preserved(&self) -> Result<()> {
        if let Some(plan) = &self.plan
            && let Some(status) = plan.preserved_status(&verify::digest(&self.project)?)
            && status != "not applicable"
        {
            eprintln!("PRESERVED {status}");
        }
        Ok(())
    }
}

impl Plan {
    pub(in crate::session) fn preserved_status(&self, hash: &str) -> Option<&'static str> {
        self.preserved.as_ref().map(|p| p.status(hash))
    }

    pub(super) fn show_preserved(&self, hash: &str) {
        if let Some(result) = &self.preserved {
            eprintln!("PRESERVED {}", result.status(hash));
            if result.current(hash) {
                for check in &result.checks {
                    if let Some(command) = check.report.as_ref().and_then(|r| r.command.as_deref())
                    {
                        eprintln!("  Target: {}", super::progress::snippet(command, 240));
                    }
                    if check.outcome == super::Outcome::Skipped {
                        eprintln!(
                            "  unavailable: incompatible target or incomplete runner evidence"
                        );
                        continue;
                    }
                    eprintln!(
                        "  {} | {}",
                        check.details(),
                        check.compare(&self.baseline).summary()
                    );
                }
            }
        }
    }
}
