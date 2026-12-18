//! Invocation-local limits. Only measured task totals belong to the checkpoint.
use super::{Session, activity, workflow::MAX_REPAIRS};
use anyhow::{Result, ensure};
use std::{fmt, time::Duration};

pub(super) mod config;

#[derive(clap::Args)]
pub(super) struct Limits {
    /// Send fresh user-saved project notes to the model for this invocation only
    #[arg(long, conflicts_with_all = ["isolated", "export_result"])]
    pub(super) memory: bool,
    /// Send AGENTS.md files from the synchronized project for this invocation only
    #[arg(long, conflicts_with_all = ["isolated", "export_result"])]
    pub(super) agents_md: bool,
    /// Optional turn cap per prompt for this invocation (default: until answered)
    #[arg(long, value_parser = clap::value_parser!(u64).range(1..))]
    pub(super) turns: Option<u64>,
    #[command(flatten)]
    pub(super) caps: Caps,
    /// Preview tool inputs and results on stderr (may show private text; auto: terminal only)
    #[arg(long, value_enum, default_value_t = activity::Details::Auto)]
    pub(super) tool_details: activity::Details,
    /// Maximum duration of a Bash command in seconds
    #[arg(long,default_value_t=120,value_parser=clap::value_parser!(u64).range(1..=600))]
    pub(super) command_seconds: u64,
    /// Optional serialized request cap in KiB; defaults to the model-derived budget
    #[arg(long,value_parser=clap::value_parser!(u32).range(64..=2048))]
    pub(super) context_kib: Option<u32>,
}

#[derive(Default, clap::Args)]
pub(super) struct Caps {
    /// Pause at this many active task seconds, including saved time
    #[arg(long, value_parser = clap::value_parser!(u64).range(1..))]
    task_seconds: Option<u64>,
    /// Pause before another model request at this task token total or if usage is missing
    #[arg(long, value_parser = clap::value_parser!(u64).range(1..))]
    tokens: Option<u64>,
    /// Pause before a verification repair round above this task limit (0-2)
    #[arg(long, value_parser = clap::value_parser!(u8).range(..=i64::from(MAX_REPAIRS)))]
    pub(super) repairs: Option<u8>,
}

#[derive(Debug)]
pub(super) enum Stop {
    Time,
    NoTime,
    Tokens,
    NoUsage,
    Repairs,
}

impl Stop {
    pub(super) fn reason(&self) -> &'static str {
        match self {
            Self::Time => "time budget exhausted",
            Self::NoTime => "task duration unavailable",
            Self::Tokens => "token budget exhausted",
            Self::NoUsage => "token usage unavailable or incomplete",
            Self::Repairs => "repair budget exhausted",
        }
    }
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let action = match self {
            Self::Time => "raise or omit --task-seconds",
            Self::NoTime => "omit --task-seconds",
            Self::Tokens => "raise or omit --tokens",
            Self::NoUsage => "omit --tokens",
            Self::Repairs => "raise or omit --repairs",
        };
        write!(f, "{}; {action} on resume", self.reason())
    }
}
impl std::error::Error for Stop {}

impl Limits {
    /// Refuse an opt-in that this saved session could never honor.
    pub(super) fn check(&self, saved: &Session) -> Result<()> {
        ensure!(
            !self.agents_md || (saved.workspace.is_some() && saved.agent.coding_tools()),
            "--agents-md requires a synchronized four-tool session"
        );
        Ok(())
    }

    pub(super) fn budget(&self, model: Option<usize>) -> usize {
        let cap = self.context_kib.map(|n| n as usize * 1024);
        match (model, cap) {
            (Some(window), Some(limit)) => window.min(limit),
            (None, None) => 96 * 1024,
            (Some(n), None) | (None, Some(n)) => n,
        }
    }

    pub(super) fn show(&self, session: Option<&Session>) {
        let cap = |n: Option<u64>| n.map_or_else(|| "off".into(), |n| n.to_string());
        eprintln!(
            "BUDGET   This invocation: --turns {} | --task-seconds {} | --tokens {} | --repairs {}",
            cap(self.turns),
            cap(self.caps.task_seconds),
            cap(self.caps.tokens),
            self.caps.repairs.unwrap_or(MAX_REPAIRS)
        );
        let Some(s) = session else {
            eprintln!("No task yet.");
            return;
        };
        let usage = s.task_usage.as_ref().map_or_else(
            || "usage unavailable".into(),
            |u| {
                format!(
                    "{} | {} missing reports",
                    u.total_label(),
                    u.missing_reports()
                )
            },
        );
        let rounds = s
            .plan
            .as_ref()
            .map_or_else(|| "unavailable".into(), |p| p.repairs.to_string());
        eprintln!(
            "TASK     {} | {usage} | repair rounds requested: {rounds}",
            s.metrics.duration()
        );
    }
}

impl Caps {
    pub(super) fn remaining(&self, session: &Session) -> Result<Option<Duration>> {
        let Some(seconds) = self.task_seconds else {
            return Ok(None);
        };
        let elapsed = session.metrics.elapsed_ms().ok_or(Stop::NoTime)?;
        let left = Duration::from_secs(seconds).saturating_sub(Duration::from_millis(elapsed));
        ensure!(!left.is_zero(), Stop::Time);
        Ok(Some(left))
    }

    // Automatic compaction may consume tokens between the turn boundary and
    // the main request. Check the same counters again at that boundary.
    pub(super) fn check(&self, session: &Session) -> Result<()> {
        self.remaining(session)?;
        if let Some(cap) = self.tokens {
            let spent = session
                .task_usage
                .as_ref()
                .and_then(|u| u.complete_total())
                .ok_or(Stop::NoUsage)?;
            ensure!(spent < cap, Stop::Tokens);
        }
        if let (Some(cap), Some(plan)) = (self.repairs, &session.plan) {
            ensure!(plan.repairs <= cap, Stop::Repairs);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
