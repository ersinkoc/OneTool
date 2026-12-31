//! Session-wide limits, independent of the inferred workflow of each prompt.
use super::{Policy, Session, Workspace};
use crate::project::sync::Only;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// A session whose unpublished changes are subject to protected files.
const PROTECTED: u8 = 4;
/// A session that works on a part of the project.
const PARTIAL: u8 = 5;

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
    pub(super) fn check_switch(
        &self,
        publish: Option<Policy>,
        only: Option<&Only>,
        open: WorkingMode,
    ) -> Result<()> {
        self.check_only(only)?;
        ensure!(
            publish.is_none_or(|policy| self.policy == policy),
            "different --publish policy; reopen this session directly"
        );
        ensure!(
            self.mode == open,
            "different --mode; reopen this session directly"
        );
        Ok(())
    }

    /// The same before the first task: nothing is open, so --mode decides, and
    /// --publish may still change the policy.
    pub(super) fn check_first(
        &self,
        publish: Option<Policy>,
        only: Option<&Only>,
        mode: Option<WorkingMode>,
    ) -> Result<()> {
        self.check_only(only)?;
        ensure!(
            publish.is_none() || self.workspace.is_some(),
            "--publish requires a synchronized session"
        );
        self.check_mode(mode)
    }

    /// Whether this session can run in this directory.
    pub(super) fn check_open(&self, isolated: bool, cwd: &Path, account: &Path) -> Result<()> {
        if let Some(workspace) = &self.workspace {
            ensure!(!isolated, "--isolated cannot open a synchronized session");
            workspace.check(cwd, account)?;
        }
        Ok(())
    }

    /// /resume never changes the part that another session works on, and never
    /// widens the one asked for with --only or /only.
    pub(super) fn check_only(&self, only: Option<&Only>) -> Result<()> {
        ensure!(
            only.is_none_or(|only| self.workspace.as_ref().is_some_and(|w| w.only() == only)),
            "different --only selection; reopen this session directly"
        );
        Ok(())
    }

    pub(super) fn check_mode(&self, requested: Option<WorkingMode>) -> Result<()> {
        ensure!(
            requested.is_none_or(|m| m == self.mode),
            "different --mode; resume without --mode or start a new session"
        );
        Ok(())
    }

    /// The session works on a part of the project (`--only`).
    pub(super) fn partial(&self) -> bool {
        self.workspace
            .as_ref()
            .is_some_and(|w| !w.only().is_empty())
    }

    fn guarded(&self) -> bool {
        self.protected.enforced() && self.workspace.as_ref().is_some_and(Workspace::pending)
    }

    /// The one place that chooses the checkpoint version. Call it after any
    /// change to the mode, the policy, the protection, the sync baseline or the
    /// selected part.
    /// v1 readers retry every outstanding baseline automatically. They must
    /// reject a restricted checkpoint rather than silently revert to Always,
    /// no reader before version 4 knows of protected files, and one before
    /// version 5 would import, and send, the files outside the selection.
    pub(super) fn stamp(&mut self) {
        self.version = if self.partial() {
            PARTIAL
        } else if self.guarded() {
            PROTECTED
        } else if !self.mode.automatic() {
            3
        } else if self.policy.automatic() {
            1
        } else {
            2
        };
    }

    pub(super) fn validate_mode(&self) -> Result<()> {
        // Older binaries must not silently drop restrictions on the next prompt.
        ensure!(
            matches!(self.version, 1..=5),
            "unsupported checkpoint version"
        );
        ensure!(
            self.partial() == (self.version == PARTIAL),
            "inconsistent checkpoint selection"
        );
        if self.version == PARTIAL {
            // The mode and the policy are checked below, like in any version.
        } else if self.version == PROTECTED {
            ensure!(self.guarded(), "missing checkpoint protection");
        } else {
            // Builds before version 4 saved protection under the other versions.
            ensure!(
                self.mode.automatic() == (self.version < 3),
                "inconsistent checkpoint mode"
            );
            ensure!(
                self.version != 2 || !self.policy.automatic(),
                "missing checkpoint publication policy"
            );
        }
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
