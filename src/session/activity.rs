//! Local views of validated tool calls. No additional transcript or model input.
use super::Session;
use crate::{
    agent::Step,
    progress::{self, snippet},
    project::sync::sidecar,
    tools::FileCall,
};
use anyhow::{Context, Result};
use serde::de::IgnoredAny;
use serde_json::Value;
use std::{collections::VecDeque, io::Write, num::NonZeroUsize, ops::ControlFlow, path::Path};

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

// Only display matched pairs from saved groups. Never render reasoning,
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

type Groups = VecDeque<Vec<Value>>;

// Compaction archives every group it saw, including the newest ones it kept.
// Those start the next list, so only the groups before them are older.
fn before(older: &Groups, newer: &Groups) -> usize {
    let tail = |n| older.iter().skip(older.len() - n).map(|g| exchange(g));
    let kept = (0..=older.len().min(newer.len()))
        .rev()
        .find(|&n| tail(n).eq(newer.iter().take(n).map(|g| exchange(g))))
        .unwrap_or_default();
    older.len() - kept
}

fn exchanges(groups: impl IntoIterator<Item = Vec<Value>>) -> Groups {
    groups
        .into_iter()
        .filter(|group| exchange(group).is_some())
        .collect()
}

fn archive(dir: &Path, name: &str) -> Result<Groups> {
    let bytes = sidecar(dir, name, 32 * 1024 * 1024)?.context("missing archive")?;
    let (_, turns): (IgnoredAny, Groups) = serde_json::from_slice(&bytes)?;
    Ok(exchanges(turns))
}

/// Visit saved exchanges, newest first: retained groups, then each archive.
/// Returns the archives that could not be read. Holds two lists at a time.
fn visit(
    dir: &Path,
    session: &Session,
    mut each: impl FnMut(&Value, &str, bool) -> ControlFlow<()>,
) -> Vec<String> {
    let mut unavailable = Vec::new();
    let mut newer = exchanges(session.agent.turns.iter().cloned());
    for (call, result) in newer.iter().rev().filter_map(|g| exchange(g)) {
        if each(call, result, false).is_break() {
            return unavailable;
        }
    }
    // A failed compaction can leave a later archive; only counted ones apply.
    for n in (0..session.compactions).rev() {
        let name = format!("history-{n}.json");
        let Ok(older) = archive(dir, &name) else {
            unavailable.push(name);
            continue;
        };
        let end = before(&older, &newer);
        for (call, result) in older.iter().take(end).rev().filter_map(|g| exchange(g)) {
            if each(call, result, true).is_break() {
                return unavailable;
            }
        }
        newer = older;
    }
    unavailable
}

/// `dir` is the session's own directory, read only when it was compacted.
pub(super) fn history(
    dir: &Path,
    session: Option<&Session>,
    arg: &str,
    out: &mut impl Write,
) -> Result<()> {
    let mut count = 0;
    if !arg.is_empty() {
        let n = arg
            .parse::<NonZeroUsize>()
            .ok()
            .context("usage: /history [positive number]")?
            .get();
        let mut found = None;
        if let Some(session) = session {
            visit(dir, session, |call, result, archived| {
                count += 1;
                if count < n {
                    return ControlFlow::Continue(());
                }
                found = Some((saved_input(call), result.to_owned(), archived));
                ControlFlow::Break(())
            });
        }
        let (input, result, archived) = found.context("No such saved exchange. Use /history.")?;
        let input = input.context("Cannot display this saved tool input.")?;
        let note = if archived { ", archived" } else { "" };
        writeln!(
            out,
            "TOOL HISTORY  |  #{n} (newest first{note})\n  IN     {input}\n  OUT"
        )?;
        write!(out, "{}", progress::quoted(&result))?;
        return Ok(());
    }
    let mut lines = Vec::new();
    let unavailable = session.map_or_else(Vec::new, |session| {
        visit(dir, session, |call, _, archived| {
            count += 1;
            if count <= 10 {
                let input = saved_input(call).unwrap_or_else(|| "(input unavailable)".into());
                let note = if archived { "  |  archived" } else { "" };
                lines.push(format!("  /history {count}  |  {input}{note}"));
            }
            ControlFlow::Continue(())
        })
    });
    writeln!(out, "TOOL HISTORY  |  newest first")?;
    for line in lines {
        writeln!(out, "{line}")?;
    }
    if count == 0 {
        writeln!(out, "No tool results in saved history.")?;
    } else if count > 10 {
        writeln!(out, "  Older results: /history 11 through /history {count}")?;
    }
    for name in unavailable {
        writeln!(
            out,
            "  Cannot read {name}; its older results are not listed."
        )?;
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
        history(Path::new("unused"), None, "", &mut out)?;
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
            history(Path::new("unused"), Some(&session), arg, &mut out)?;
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

    #[test]
    fn history_lists_archived_exchanges_once() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let user = |text: &str| vec![json!({"role":"user","content":text})];
        // Every read is identical except for its call id: all are repeats.
        let read = |id: &str| {
            let args = json!({"path":"a","start_line":1,"end_line":1}).to_string();
            vec![
                json!({"type":"function_call","call_id":id,"name":"read_file","arguments":args}),
                json!({"type":"function_call_output","call_id":id,"output":format!("body-{id}")}),
            ]
        };
        let save = |n: u64, turns: &[Vec<Value>]| {
            crate::session::write_json(
                tmp.path(),
                &format!("history-{n}.json"),
                &(json!([user("goal")[0]]), turns),
            )
        };
        // Compaction 0 kept r2; compaction 1 kept r3 behind a pinned prompt.
        save(0, &[read("r1"), user("next"), read("r2")])?;
        save(1, &[read("r2"), user("more"), read("r3")])?;
        // Left by a compaction whose checkpoint was never saved.
        save(2, &[read("stray")])?;
        let mut session = Session::new("demo".into(), None, ["task".into()].into())?;
        session.compactions = 2;
        session.agent.turns = [user("pinned"), read("r3"), read("r4")].into();
        let render = |arg: &str| -> Result<String> {
            let mut out = Vec::new();
            history(tmp.path(), Some(&session), arg, &mut out)?;
            Ok(String::from_utf8(out)?)
        };
        let index = render("")?;
        assert_eq!(index.matches("a:1-1").count(), 4, "{index}");
        assert_eq!(index.matches("a:1-1  |  archived").count(), 2, "{index}");
        for (n, id, archived) in [
            ("1", "r4", false),
            ("2", "r3", false),
            ("3", "r2", true),
            ("4", "r1", true),
        ] {
            let text = render(n)?;
            assert!(text.contains(&format!("body-{id}")), "{text}");
            assert_eq!(text.contains("archived"), archived, "{text}");
        }
        assert!(render("5").is_err());

        // A damaged archive is named; the others stay available.
        std::fs::write(tmp.path().join("history-1.json"), "{")?;
        let index = render("")?;
        assert!(index.contains("Cannot read history-1.json"), "{index}");
        assert!(render("4")?.contains("body-r1"));
        Ok(())
    }
}
