//! Local views of validated tool calls. No additional transcript or model input.
use super::Session;
use crate::{
    agent::{Step, bash_command},
    progress::{self, Ink, excerpt, snippet},
    project::{review::hunks, sync::sidecar},
    tools::{FileCall, Patch},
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

// Every line of tool text sits behind this gutter, so none can pass for a
// status line or an approval prompt.
fn body(lines: impl IntoIterator<Item = String>) -> String {
    let gutter = progress::paint("|", Ink::Dim);
    lines
        .into_iter()
        .map(|line| format!("\n       {gutter} {line}"))
        .collect()
}

const PATCH_LINES: usize = 10;

/// Added and removed line counts, then the changed lines without the context
/// the model sent to place them.
fn patch_body(patch: &Patch) -> (usize, usize, Vec<String>) {
    let edits = std::iter::once((&patch.path, &patch.old_text, &patch.new_text)).chain(
        patch
            .more()
            .iter()
            .map(|e| (&e.path, &e.old_text, &e.new_text)),
    );
    let mut out = Vec::new();
    let (mut added, mut removed) = (0, 0);
    let mut last = &patch.path;
    for (path, old, new) in edits {
        for (mark, line) in hunks(old, new).into_iter().flat_map(|h| h.lines) {
            if mark == '+' {
                added += 1;
            } else {
                removed += 1;
            }
            if added + removed > PATCH_LINES {
                continue;
            }
            if path != last {
                out.push(progress::paint(&snippet(path, 80), Ink::Dim));
                last = path;
            }
            let ink = if mark == '+' {
                Ink::Added
            } else {
                Ink::Removed
            };
            let line = snippet(line.trim_end_matches(['\r', '\n']), 96);
            out.push(progress::paint(&format!("{mark} {line}"), ink));
        }
    }
    let omitted = (added + removed).saturating_sub(PATCH_LINES);
    if omitted > 0 {
        out.push(progress::paint(
            &format!("... {omitted} more changed lines ..."),
            Ink::Dim,
        ));
    }
    (added, removed, out)
}

fn bash_input(command: &str) -> String {
    format!("{}  {}", progress::accent("bash"), snippet(command, 112))
}

fn file_input(action: &FileCall) -> String {
    let args = match action {
        FileCall::ReadFile(a) => {
            let mut text = String::new();
            let mut shown = None;
            for (path, start, end) in a.ranges() {
                if shown != Some(path) {
                    let gap = if shown.is_some() { ", " } else { "" };
                    text.push_str(&format!("{gap}{}:{start}-{end}", snippet(path, 80)));
                    shown = Some(path);
                } else {
                    text.push_str(&format!(",{start}-{end}"));
                }
            }
            if a.outline() {
                text.push_str("  |  outline");
            }
            text
        }
        FileCall::Search(a) => {
            let mut text = if a.query.is_empty() {
                "list files".into()
            } else {
                snippet(&a.query, 96)
            };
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

// A one-line command or lookup stays on one line; scripts and patches get a body.
fn bash_details(command: &str) -> String {
    let command = command.trim();
    if command.lines().count() < 2 {
        return bash_input(command);
    }
    format!(
        "{}{}",
        progress::accent("bash"),
        body(excerpt(command, 5, 1))
    )
}

fn file_details(action: &FileCall) -> String {
    let FileCall::ApplyPatch(patch) = action else {
        return file_input(action);
    };
    let (added, removed, lines) = patch_body(patch);
    let more = match patch.more().len() {
        0 => String::new(),
        n => format!("  |  {} edits", n + 1),
    };
    format!(
        "{}  {}  |  +{added} -{removed}{more}{}",
        progress::accent(action.name()),
        snippet(&patch.path, 80),
        body(lines)
    )
}

// Refused arguments fit no tool's own preview, so show the start of the text.
fn refused(name: &str, arguments: &str) -> String {
    format!("{name} (refused) {}", snippet(arguments, 120))
}

pub(super) fn input(step: &Step) -> Option<String> {
    match step {
        Step::Answer(_) => None,
        Step::Bash { command, .. } => Some(bash_details(command)),
        Step::File { action, .. } => Some(file_details(action)),
        Step::Invalid {
            name, arguments, ..
        } => Some(refused(name, arguments)),
    }
}

pub(super) fn output(label: &str, text: &str) -> String {
    // Bash status and byte counts already appear above. Show both streams,
    // even if stdout is long enough to crowd out a compiler diagnostic.
    if label == "Bash"
        && let Some((_, streams)) = text.split_once("\nstdout:\n")
        && let Some((stdout, stderr)) = streams.split_once("\nstderr:\n")
    {
        let streams: Vec<_> = [("stdout", stdout), ("stderr", stderr)]
            .into_iter()
            .map(|(name, stream)| (name, stream.trim_end()))
            .filter(|(_, stream)| !stream.is_empty())
            .collect();
        if streams.is_empty() {
            return "(no output)".into();
        }
        if streams.iter().all(|(_, stream)| !stream.contains('\n')) {
            let parts: Vec<_> = streams
                .iter()
                .map(|(name, stream)| format!("{name}: {}", snippet(stream, 80)))
                .collect();
            return parts.join("  |  ");
        }
        // The end of a stream usually holds the totals or the error.
        let parts: Vec<_> = streams
            .iter()
            .map(|(name, stream)| format!("{name}{}", body(excerpt(stream, 2, 4))))
            .collect();
        return parts.join("\n         ");
    }
    let text = text.trim_end();
    if text.is_empty() {
        "(empty)".into()
    } else if text.contains('\n') {
        format!("{label}{}", body(excerpt(text, 4, 0)))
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

fn saved_input(call: &Value, details: bool) -> Option<String> {
    let name = call["name"].as_str()?;
    let raw = call["arguments"].as_str()?;
    if name == "bash" {
        let show = if details { bash_details } else { bash_input };
        return Some(bash_command(raw).map_or_else(|_| refused(name, raw), |c| show(&c)));
    }
    let show = if details { file_details } else { file_input };
    match FileCall::parse(name, raw) {
        Ok(call) => Some(show(&call)),
        Err(_) if matches!(name, "read_file" | "search" | "apply_patch") => {
            Some(refused(name, raw))
        }
        Err(_) => None,
    }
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
                found = Some((saved_input(call, true), result.to_owned(), archived));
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
                let input =
                    saved_input(call, false).unwrap_or_else(|| "(input unavailable)".into());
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
        assert_eq!(output("search", "a:1:x\n"), "a:1:x");
    }

    #[test]
    fn long_results_show_a_few_lines_behind_a_gutter() {
        let log: String = (1..=20).map(|n| format!("line {n}\n")).collect();
        let text = output(
            "Bash",
            &format!("exit\nstdout:\n{log}\nstderr:\n[y/N] \x1b[2J\n"),
        );
        assert_eq!(
            text,
            "stdout\n       | line 1\n       | line 2\n       | ... 14 lines omitted ...\
             \n       | line 17\n       | line 18\n       | line 19\n       | line 20\
             \n         stderr\n       | [y/N] �[2J"
        );
        assert_eq!(
            output("search", "a:1:x\na:2:x\n"),
            "search\n       | a:1:x\n       | a:2:x"
        );
        assert_eq!(output("read_file", &log).lines().count(), 6);
    }

    #[test]
    fn live_patches_show_only_changed_lines_within_a_limit() -> Result<()> {
        let show = |args: Value| -> Result<String> {
            Ok(file_details(&FileCall::parse(
                "apply_patch",
                &args.to_string(),
            )?))
        };
        let name = progress::accent("apply_patch");
        assert_eq!(
            show(
                json!({"path":"a","old_text":"keep\nold\nend\n","new_text":"keep\nnew\nend\n",
                "more_edits":[{"path":"b","old_text":"x","new_text":"y"}]})
            )?,
            format!(
                "{name}  a  |  +2 -2  |  2 edits\n       | - old\n       | + new\n       | b\
                 \n       | - x\n       | + y"
            )
        );
        let text = show(json!({"path":"a","old_text":"x","new_text":"y\n".repeat(40)}))?;
        assert_eq!(text.lines().count(), 12, "{text}");
        assert!(text.ends_with("... 31 more changed lines ..."), "{text}");
        Ok(())
    }

    #[test]
    fn live_scripts_show_their_lines_and_the_history_index_stays_short() {
        let step = |command: &str| {
            input(&Step::Bash {
                id: "id".into(),
                command: command.into(),
            })
        };
        let bash = progress::accent("bash");
        assert_eq!(step("ls\n"), Some(format!("{bash}  ls")));
        assert_eq!(
            step("cd a\nls"),
            Some(format!("{bash}\n       | cd a\n       | ls"))
        );
        assert_eq!(bash_input("cd a\nls"), format!("{bash}  cd a↵ls"));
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
            (
                "read_file",
                json!({"path":"a","start_line":1,"end_line":2,"more_ranges":[
                    {"path":null,"start_line":5,"end_line":9},{"path":"b/c","start_line":1,"end_line":3}]}),
                "read_file  a:1-2,5-9, b/c:1-3",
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
            assert_eq!(saved_input(&saved, false), Some(expected));
            assert_eq!(saved_input(&saved, true), input(&step));
        }
        assert!(input(&Step::Answer("done".into())).is_none());
        Ok(())
    }

    #[test]
    fn a_refused_bash_call_stays_readable_and_marked() -> Result<()> {
        for raw in [
            r#"{"cmd":"ls"}"#,
            r#"{"command":" "}"#,
            r#"{"command":"true","extra":1}"#,
        ] {
            let mut session = Session::new("demo".into(), None, ["task".into()].into())?;
            session.agent.turns.push_back(vec![
                json!({"type":"function_call","call_id":"a","name":"bash","arguments":raw}),
                json!({"type":"function_call_output","call_id":"a","output":"Nothing ran"}),
            ]);
            let live = input(&Step::Invalid {
                id: "a".into(),
                name: "bash",
                arguments: raw.into(),
                reason: String::new(),
            })
            .unwrap();
            for (arg, result) in [("", false), ("1", true)] {
                let mut out = Vec::new();
                history(Path::new("unused"), Some(&session), arg, &mut out)?;
                let text = String::from_utf8(out)?;
                assert!(text.contains(&live), "{text}");
                assert_eq!(text.contains("Nothing ran"), result, "{text}");
            }
        }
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
