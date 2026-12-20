//! Session-wide limits, independent of the inferred workflow of each prompt.
use super::{Policy, Session};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum WorkingMode {
    #[default]
    Auto,
    Ask,
    Plan,
    Review,
    Edit,
}

impl WorkingMode {
    pub(super) fn automatic(&self) -> bool {
        *self == Self::Auto
    }

    pub(super) fn read_only(self) -> bool {
        matches!(self, Self::Ask | Self::Plan | Self::Review)
    }

    pub(super) fn directive(self) -> &'static str {
        match self {
            Self::Auto => "",
            Self::Ask => " Give a direct explanation with evidence, without edits.",
            Self::Plan => {
                " Return an ordered plan with prerequisites and acceptance checks. Do not implement it."
            }
            Self::Review => {
                " Report review findings by severity with file locations, or state that none were found. Do not edit."
            }
            Self::Edit => {
                " Host publication requires separate approval. Do not claim approval or sync."
            }
        }
    }

    // The CLI choice for a new session, kept apart from Policy's #[default]:
    // a different default here must not change what old checkpoints mean.
    pub(super) fn default_policy(self) -> Policy {
        if self == Self::Edit {
            Policy::Ask
        } else {
            Policy::Always
        }
    }

    pub(super) fn check_policy(self, policy: Policy) -> Result<()> {
        ensure!(
            self != Self::Edit || matches!(policy, Policy::Ask | Policy::Never),
            "--mode edit requires --publish ask or never"
        );
        Ok(())
    }
}

impl Session {
    /// A saved session opened from the prompt with /resume. Unlike opening it
    /// directly, --publish cannot change its policy, and it must have the
    /// mode of the session that is open now.
    pub(super) fn check_switch(&self, publish: Option<Policy>, open: WorkingMode) -> Result<()> {
        ensure!(
            publish.is_none_or(|policy| self.policy == policy),
            "different --publish policy; reopen this session directly"
        );
        self.check_mode(Some(open))
    }

    pub(super) fn check_mode(&self, requested: Option<WorkingMode>) -> Result<()> {
        ensure!(
            requested.is_none_or(|m| m == self.mode),
            "different --mode; resume without --mode or start a new session"
        );
        Ok(())
    }

    pub(super) fn validate_mode(&self) -> Result<()> {
        // Older binaries must not silently drop restrictions on the next prompt.
        ensure!(
            matches!(self.version, 1..=3),
            "unsupported checkpoint version"
        );
        ensure!(
            self.mode.automatic() == (self.version < 3),
            "inconsistent checkpoint mode"
        );
        ensure!(
            self.version != 2 || !self.policy.automatic(),
            "missing checkpoint publication policy"
        );
        if !self.mode.automatic() {
            ensure!(
                self.agent.coding_tools(),
                "working mode requires coding tools"
            );
            if self.workspace.is_some() {
                self.mode.check_policy(self.policy)?;
            }
            if self.mode.read_only() {
                ensure!(
                    self.plan.as_ref().is_some_and(|plan| plan.inspection()),
                    "invalid read-only checkpoint plan"
                );
            }
        }
        Ok(())
    }
}
