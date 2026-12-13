//! Local views of validated tool calls. No additional transcript or model input.
use super::Session;
use crate::{
    agent::Step,
    progress::{self, snippet},
    tools::FileCall,
};
use anyhow::{Context, Result};
use serde_json::Value;
use std::{io::Write, num::NonZeroUsize};

#[derive(Clone, Copy, clap::ValueEnum)]
pub(super) enum Details {
    Auto,
    On,
    Off,
}

impl Details {
    pub(super) fn enabled(self) -> bool {
        match self {
            Self::Auto => progress::interactive(),
            Self::On => true,
            Self::Off => false,
        }
    }
}

fn file_input(action: &FileCall) -> String {
    let args = match action {
        FileCall::ReadFile(a) => {
            format!("{}:{}-{}", snippet(&a.path, 80), a.start_line, a.end_line)
        }
        FileCall::Search(a) => snippet(&a.query, 96),
        FileCall::ApplyPatch(a) => format!(
            "{}  |  {} -> {}",
            snippet(&a.path, 48),
            snippet(&a.old_text, 32),
            snippet(&a.new_text, 32)
        ),
    };
    format!("{}  {args}", action.name())
}

pub(super) fn input(step: &Step) -> Option<String> {
    match step {
        Step::Answer(_) => None,
        Step::Bash { command, .. } => Some(format!("bash  {}", snippet(command, 112))),
        Step::File { action, .. } => Some(file_input(action)),
    }
}

pub(super) fn output(label: &str, text: &str) -> String {
    // Bash status and byte counts already appear above. Show both streams,
    // even if stdout is long enough to crowd out a compiler diagnostic.
    if label == "Bash"
        && let Some((_, streams)) = text.split_once("\nstdout:\n")
        && let Some((stdout, stderr)) = streams.split_once("\nstderr:\n")
    {
        let mut parts = Vec::new();
        for (name, stream) in [("stdout", stdout), ("stderr", stderr)] {
            if !stream.trim().is_empty() {
                parts.push(format!("{name}: {}", snippet(stream.trim_end(), 80)));
            }
        }
        return if parts.is_empty() {
            "(no output)".into()
        } else {
            parts.join("  |  ")
        };
    }
    if text.is_empty() {
        "(empty)".into()
    } else {
        snippet(text, 120)
    }
}

// Only display matched pairs from retained groups. Never render reasoning,
// arbitrary checkpoint fields or standalone outputs as tool activity.
fn exchange(group: &[Value]) -> Option<(&Value, &str)> {
    let call = group.iter().find(|item| item["type"] == "function_call")?;
    let id = call["call_id"].as_str()?;
    let reply = group
        .iter()
        .find(|item| item["type"] == "function_call_output" && item["call_id"] == id)?;
    Some((call, reply["output"].as_str()?))
}

fn saved_input(call: &Value) -> Option<String> {
    let name = call["name"].as_str()?;
    let raw = call["arguments"].as_str()?;
    if name == "bash" {
        let args: Value = serde_json::from_str(raw).ok()?;
        return Some(format!("bash  {}", snippet(args["command"].as_str()?, 112)));
    }
    Some(file_input(&FileCall::parse(name, raw).ok()?))
}

pub(super) fn history(session: Option<&Session>, arg: &str, out: &mut impl Write) -> Result<()> {
    let mut entries = session
        .into_iter()
        .flat_map(|s| s.agent.turns.iter().rev())
        .filter_map(|group| exchange(group));
    if !arg.is_empty() {
        let n = arg
            .parse::<NonZeroUsize>()
            .ok()
            .context("usage: /history [positive number]")?
            .get();
        let (call, result) = entries
            .nth(n - 1)
            .context("No such retained exchange. Use /history.")?;
        let input = saved_input(call).context("Cannot display this saved tool input.")?;
        writeln!(
            out,
            "TOOL HISTORY  |  #{n} (newest first)\n  IN     {input}\n  OUT"
        )?;
        write!(out, "{}", progress::quoted(result))?;
    } else {
        writeln!(out, "TOOL HISTORY  |  newest first")?;
        let mut count = 0;
        for (call, _) in entries {
            count += 1;
            if count <= 10 {
                let input = saved_input(call).unwrap_or_else(|| "(input unavailable)".into());
                writeln!(out, "  /history {count}  |  {input}")?;
            }
        }
        if count == 0 {
            writeln!(out, "No tool results in retained history.")?;
        } else if count > 10 {
            writeln!(out, "  Older results: /history 11 through /history {count}")?;
        }
    }
    Ok(())
}
