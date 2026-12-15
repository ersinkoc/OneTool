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

fn bash_input(command: &str) -> String {
    format!("{}  {}", progress::accent("bash"), snippet(command, 112))
}

fn file_input(action: &FileCall) -> String {
    let args = match action {
        FileCall::ReadFile(a) => {
            let ranges: Vec<_> = a
                .ranges()
                .map(|r| format!("{}-{}", r.start_line, r.end_line))
                .collect();
            let outline = if a.outline() { "  |  outline" } else { "" };
            format!("{}:{}{outline}", snippet(&a.path, 80), ranges.join(","))
        }
        FileCall::Search(a) => {
            let mut text = snippet(&a.query, 96);
            if let Some(glob) = &a.glob {
                text.push_str(&format!("  |  in {}", snippet(glob, 48)));
            }
            if a.ignore_case == Some(true) {
                text.push_str("  |  ignore case");
            }
            if let Some(after) = &a.after {
                text.push_str(&format!("  |  after {}", snippet(after, 48)));
            }
            text
        }
        FileCall::ApplyPatch(a) => {
            let mut text = format!(
                "{}  |  {} -> {}",
                snippet(&a.path, 48),
                snippet(&a.old_text, 32),
                snippet(&a.new_text, 32)
            );
            if !a.more().is_empty() {
                text.push_str(&format!("  |  +{} more edits", a.more().len()));
            }
            text
        }
    };
    format!("{}  {args}", progress::accent(action.name()))
}

pub(super) fn input(step: &Step) -> Option<String> {
    match step {
        Step::Answer(_) => None,
        Step::Bash { command, .. } => Some(bash_input(command)),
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
        return Some(bash_input(args["command"].as_str()?));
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stream_previews_keep_diagnostics_visible() {
        assert_eq!(output("Bash", "exit\nstdout:\n \nstderr:\n"), "(no output)");
        let streams = format!("exit\nstdout:\n{}\nstderr:\nerror\n", "é".repeat(81));
        assert_eq!(
            output("Bash", &streams),
            format!("stdout: {}...  |  stderr: error", "é".repeat(80))
        );
        assert_eq!(output("Bash", "incomplete"), "incomplete");
        assert_eq!(output("search", ""), "(empty)");
        assert_eq!(output("search", "a\nb"), "a↵b");
    }

    #[test]
    fn saved_inputs_use_the_same_preview_as_live_calls() -> Result<()> {
        for (name, args, preview) in [
            (
                "read_file",
                json!({"path":"a","start_line":1,"end_line":2}),
                "read_file  a:1-2",
            ),
            (
                "read_file",
                json!({"path":"a","start_line":1,"end_line":2,"outline":true,
                    "more_ranges":[{"start_line":5,"end_line":9}]}),
                "read_file  a:1-2,5-9  |  outline",
            ),
            ("search", json!({"query":"a"}), "search  a"),
            (
                "search",
                json!({"query":"a","glob":"src","ignore_case":true,"after":"src/a:1"}),
                "search  a  |  in src  |  ignore case  |  after src/a:1",
            ),
            (
                "apply_patch",
                json!({"path":"a","old_text":"x","new_text":"y",
                    "more_edits":[{"path":"b","old_text":"x","new_text":"y"}]}),
                "apply_patch  a  |  x -> y  |  +1 more edits",
            ),
            (
                "apply_patch",
                json!({"path":"a","old_text":"x","new_text":"y"}),
                "apply_patch  a  |  x -> y",
            ),
        ] {
            let raw = args.to_string();
            let step = Step::File {
                id: "id".into(),
                action: FileCall::parse(name, &raw)?,
            };
            let saved = json!({"name":name,"arguments":raw});
            let expected = preview.replacen(name, &progress::accent(name), 1);
            assert_eq!(input(&step), Some(expected));
            assert_eq!(saved_input(&saved), input(&step));
        }
        assert!(input(&Step::Answer("done".into())).is_none());
        Ok(())
    }

    #[test]
    fn history_only_numbers_matched_pairs_and_limits_the_index() -> Result<()> {
        let mut session = Session::new("demo".into(), None, ["task".into()].into())?;
        let mut out = Vec::new();
        history(None, "", &mut out)?;
        assert!(String::from_utf8(out)?.contains("No tool results"));
        for i in 1..=12 {
            let id = i.to_string();
            let args = json!({"command":format!("echo {i}")}).to_string();
            session.agent.turns.push_back(vec![
                json!({"type":"function_call","call_id":id,"name":"bash","arguments":args}),
                json!({"type":"function_call_output","call_id":id,"output":format!("result-{i}")}),
            ]);
        }
        session.agent.turns.push_back(vec![
            json!({"type":"function_call","call_id":"a"}),
            json!({"type":"function_call_output","call_id":"b","output":"unmatched"}),
        ]);
        let render = |arg: &str| -> Result<String> {
            let mut out = Vec::new();
            history(Some(&session), arg, &mut out)?;
            Ok(String::from_utf8(out)?)
        };
        let index = render("")?;
        let bash = progress::accent("bash");
        assert!(index.contains(&format!("/history 1  |  {bash}  echo 12")));
        assert!(index.contains(&format!("/history 10  |  {bash}  echo 3")));
        assert!(index.contains("Older results: /history 11 through /history 12"));
        assert!(!index.contains("/history 11  |"));
        assert!(!index.contains("result-"));
        let oldest = render("12")?;
        assert!(oldest.contains(&format!("{bash}  echo 1")));
        assert!(oldest.contains("result-1"));
        for invalid in ["0", "-1", "abc", "13"] {
            assert!(render(invalid).is_err());
        }
        Ok(())
    }
}
