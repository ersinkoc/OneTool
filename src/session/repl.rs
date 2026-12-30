//! Local terminal commands are never model inputs or Bash commands.
use super::{Session, chain, valid_name, validate};
use crate::project::sync::Only;
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::VecDeque,
    fs,
    io::{self, BufRead, Read, Write},
    path::Path,
};

// One prompt plus room to detect an over-long line (newline or CRLF and one byte).
const LINE_BYTES: usize = crate::limits::PROMPT_BYTES + 3;

mod storage;

const HELP: &str = "Enter a task and press Enter. Each answer returns here.
  /sessions      List saved session names
  /storage [NAME] Show saved session sizes and read-only cleanup preview
  /resume NAME   Switch to a checkpoint and continue unfinished tasks
  /only [PATH]   Show or change the part of the project that tasks work on
                 /only + PATH adds, /only - PATH removes, /only . is everything
  /checkpoints   List this session's pre-sync backups
  /restore N [apply] Preview affected paths; apply asks before writing
  /undo N        Preview reversing publication N (no writes)
  /redo N        Preview reapplying N after restore (no writes)
  /last          Print the last completed answer again
  /plan          Show saved workflow, criteria and checks
  /checks        Review required and manual checks (commands may be private)
  /context       Inspect budget and sourced notes (may show private text)
  /instructions  Show AGENTS.md sources and scopes (--agents-md sends them)
  /compact       Summarize older history with the model (uses session tokens)
  /map [WORDS]   Rank saved paths by task or keywords (paths may be private)
  /verify [CMD]  Run offline checks or a Bash command on a disposable snapshot copy
  /changes       List files changed by the last task
  /diff [PATH]   Preview the last task's edits (may show private text)
  /status        Show task outcome, model, sync mode, context and task counts
  /memory        Manage local project notes and checks; show may reveal private text
  /budget        Show task spending and limits for this invocation
  /usage         Show reported tokens for the current or last task and the session
  /history [N]   Recent tool inputs, or input and result N (newest first; may be private)
  /output list   List recent Bash exit codes, newest first
  /output [N]    Preview result N (default 1, newest; may be private)
  /tasks FILE    Run a UTF-8 prompt list (separate tasks with --- lines)
  /export DIR    Copy project files to a new directory
  /exit          Leave the session (also EOF)
Use // to send a prompt starting with /. Paths may contain spaces; omit quotes.";

pub(super) fn welcome(cwd: &Path, sync: bool, policy: super::Policy) {
    let title = crate::progress::accent("OneTool");
    eprintln!(
        "\n{title}  {}  |  Offline Docker",
        env!("CARGO_PKG_VERSION")
    );
    if sync {
        eprintln!("PROJECT  {}", crate::progress::path_label(cwd));
        if policy.automatic() {
            eprintln!(
                "SYNC     Eligible edits apply after each answer.\n         Use --isolated for no host changes."
            );
        } else {
            eprintln!("SYNC     --publish {}", policy.name());
        }
    } else {
        eprintln!("PROJECT  Isolated  |  /export saves a copy");
    }
    eprintln!("\n/status   /history   /output list   /help   /exit\n");
}

fn context(session: &Session, budget: Option<usize>) -> Result<String> {
    let used = serde_json::to_vec(&session.agent.assembled()?)?.len();
    Ok(crate::progress::context(used, budget))
}

fn show_output(session: Option<&Session>, arg: &str, out: &mut impl Write) -> Result<()> {
    let results: Vec<_> = session
        .into_iter()
        .flat_map(|s| s.agent.turns.iter().rev())
        .filter(|turn| {
            turn.iter()
                .any(|item| item["type"] == "function_call" && item["name"] == "bash")
        })
        .flatten()
        .filter(|item| item["type"] == "function_call_output")
        .filter_map(|item| item["output"].as_str())
        .collect();
    let count = results.len();
    if results.is_empty() {
        writeln!(out, "No Bash result in retained history.")?;
    } else if arg == "list" {
        writeln!(out, "BASH HISTORY  |  {count} retained, newest first")?;
        for (i, result) in results.iter().take(10).enumerate() {
            // ExitStatus uses different labels on Windows and Unix. Never echo an arbitrary line.
            let code = result
                .lines()
                .next()
                .and_then(|line| {
                    line.strip_prefix("exit code: ")
                        .or_else(|| line.strip_prefix("exit status: "))
                })
                .and_then(|code| code.parse::<i32>().ok());
            let label = code.map_or_else(|| "status unknown".to_owned(), |n| format!("exit {n}"));
            writeln!(out, "  /output {}  |  {label}", i + 1)?;
        }
        if count > 10 {
            writeln!(out, "  Older results: /output 11 through /output {count}")?;
        }
    } else {
        let n = if arg.is_empty() {
            1
        } else {
            arg.parse::<std::num::NonZeroUsize>()
                .ok()
                .context("usage: /output [list | positive number]")?
                .get()
        };
        let result = results
            .get(n - 1)
            .with_context(|| format!("Only {count} Bash results retained. Use /output list."))?;
        write!(out, "{}", crate::progress::preview(result, n))?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) enum Direction {
    Undo,
    Redo,
}

impl Direction {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Undo => "UNDO",
            Self::Redo => "REDO",
        }
    }
}

/// The current selection; none in an isolated session.
pub(super) fn selection(only: Option<&Only>) {
    match only {
        Some(only) => eprintln!("ONLY     {only}"),
        None => eprintln!("ONLY     Isolated session: no project files"),
    }
}

/// The selection after a change, with its size if it is another one.
pub(super) fn selected(only: &Only, size: Option<(usize, usize)>) {
    match size {
        Some((files, bytes)) => eprintln!(
            "ONLY     {only}  |  {files} files, {:.1} MiB  |  from the next task",
            bytes as f64 / (1024.0 * 1024.0)
        ),
        None => eprintln!("ONLY     {only}  |  unchanged"),
    }
}

/// Whether /only or /resume went through. The prompt stays open after a refusal.
/// Piped input stops instead: its next line would run on files that the refused
/// command meant to leave out, or in the session that it meant to leave.
pub(super) fn allowed(label: &str, result: Result<()>) -> Result<bool> {
    settle(label, result, io::IsTerminal::is_terminal(&io::stdin()))
}

pub(super) fn settle(label: &str, result: Result<()>, terminal: bool) -> Result<bool> {
    let Err(error) = result else {
        return Ok(true);
    };
    if !terminal {
        return Err(error.context(format!("{label} blocked")));
    }
    eprintln!("{label:<8} {error:#}");
    Ok(false)
}

pub(super) enum Event {
    /// The argument of /only; empty only before the first task.
    Only(String),
    Preview(u64, Direction),
    Tasks(VecDeque<String>),
    Verify(String),
    Checkpoints,
    Restore(u64, bool),
    Compact,
    Resume(String, Box<Session>, fs::File),
    Exit,
}

#[cfg(test)]
pub(super) fn command(line: &str, root: &Path, session: Option<&Session>) -> Result<Option<Event>> {
    dispatch(line, root, session, None, "test")
}

struct Request<'a> {
    root: &'a Path,
    session: Option<&'a Session>,
    limits: Option<&'a super::Limits>,
    name: &'a str,
    cmd: &'a str,
    arg: &'a str,
    budget: Option<usize>,
}

enum Arguments {
    None,
    Optional,
    Required,
}
type Handler = fn(Request<'_>) -> Result<Option<Event>>;
const COMMANDS: &[(&str, Arguments, Handler)] = &[
    ("/exit", Arguments::None, handle_exit),
    ("/quit", Arguments::None, handle_exit),
    ("/help", Arguments::None, handle_help),
    ("/budget", Arguments::None, handle_budget),
    ("/plan", Arguments::None, handle_plan),
    ("/checks", Arguments::None, handle_checks),
    ("/map", Arguments::Optional, handle_map),
    ("/context", Arguments::None, handle_context),
    ("/instructions", Arguments::None, handle_instructions),
    ("/compact", Arguments::None, handle_compact),
    ("/memory", Arguments::Optional, handle_memory),
    ("/verify", Arguments::Optional, handle_verify),
    ("/last", Arguments::None, handle_last),
    ("/usage", Arguments::None, handle_usage),
    ("/status", Arguments::None, handle_status),
    ("/only", Arguments::Optional, handle_only),
    ("/changes", Arguments::None, handle_changes),
    ("/diff", Arguments::Optional, handle_changes),
    ("/history", Arguments::Optional, handle_history),
    ("/output", Arguments::Optional, handle_output),
    ("/storage", Arguments::Optional, handle_storage),
    ("/checkpoints", Arguments::None, handle_checkpoints),
    ("/restore", Arguments::Optional, handle_restore),
    ("/undo", Arguments::Optional, handle_restore),
    ("/redo", Arguments::Optional, handle_restore),
    ("/sessions", Arguments::None, handle_sessions),
    ("/resume", Arguments::Optional, handle_resume),
    ("/tasks", Arguments::Required, handle_tasks),
    ("/export", Arguments::Required, handle_export),
];

fn dispatch(
    line: &str,
    root: &Path,
    session: Option<&Session>,
    limits: Option<&super::Limits>,
    name: &str,
) -> Result<Option<Event>> {
    let budget = limits.zip(session).map(|(l, s)| l.budget(s.agent.budget));
    let line = line.trim();
    let (cmd, arg) = line
        .split_once(char::is_whitespace)
        .map_or((line, ""), |(c, a)| (c, a.trim()));
    if cmd.is_empty() {
        return Ok(None);
    }
    if !cmd.starts_with('/') || cmd.starts_with("//") {
        let prompt = line.strip_prefix("//").map_or(line, |_| &line[1..]);
        validate(prompt)?;
        return Ok(Some(Event::Tasks([prompt.to_owned()].into())));
    }
    let Some((_, _, handle)) = COMMANDS.iter().find(|(key, args, _)| {
        *key == cmd
            && match args {
                Arguments::None => arg.is_empty(),
                Arguments::Optional => true,
                Arguments::Required => !arg.is_empty(),
            }
    }) else {
        bail!("unknown or incomplete command; type /help")
    };
    handle(Request {
        root,
        session,
        limits,
        name,
        cmd,
        arg,
        budget,
    })
}

fn handle_exit(_: Request<'_>) -> Result<Option<Event>> {
    Ok(Some(Event::Exit))
}

fn handle_help(_: Request<'_>) -> Result<Option<Event>> {
    eprintln!("{HELP}");
    Ok(None)
}

fn handle_budget(req: Request<'_>) -> Result<Option<Event>> {
    let Request {
        session, limits, ..
    } = req;
    limits.context("missing invocation limits")?.show(session);
    Ok(None)
}

fn handle_plan(req: Request<'_>) -> Result<Option<Event>> {
    let Request { session, .. } = req;
    session.context("No task yet.")?.show_plan()?;
    Ok(None)
}

fn handle_checks(req: Request<'_>) -> Result<Option<Event>> {
    let Request { session, .. } = req;
    session.context("No task yet.")?.show_checks()?;
    Ok(None)
}

fn handle_map(req: Request<'_>) -> Result<Option<Event>> {
    let Request { session, arg, .. } = req;
    let s = session.context("No snapshot yet. Submit a task first.")?;
    let query = if arg.is_empty() {
        s.active
            .as_deref()
            .or_else(|| s.plan.as_ref().map(|plan| plan.goal.as_str()))
            .unwrap_or_default()
    } else {
        arg
    };
    eprint!("{}", s.project.project_map(query)?);
    Ok(None)
}

fn handle_context(req: Request<'_>) -> Result<Option<Event>> {
    let Request {
        session, budget, ..
    } = req;
    let s = session.context("No task yet.")?;
    let used = serde_json::to_vec(&s.agent.assembled()?)?.len();
    let limit = budget.map_or_else(|| "unknown budget".into(), |n| format!("{n} bytes"));
    eprintln!(
        "CONTEXT  {used} bytes / {limit} | {} retained groups | {} compactions",
        s.agent.turns.len(),
        s.compactions
    );
    if let Some(facts) = &s.structured {
        facts.show();
    };
    Ok(None)
}

fn handle_instructions(req: Request<'_>) -> Result<Option<Event>> {
    let Request {
        session, limits, ..
    } = req;
    let s = session.context("No task yet.")?;
    eprint!(
        "{}",
        super::guidance::report(s, limits.is_some_and(|l| l.agents_md))?
    );
    Ok(None)
}

fn handle_compact(req: Request<'_>) -> Result<Option<Event>> {
    let Request { session, .. } = req;
    let saved = session.context("No task yet.")?;
    ensure!(
        saved.agent.coding_tools(),
        "/compact requires a four-tool session"
    );
    if saved.agent.turns.len() <= super::compact::KEEP_RECENT {
        eprintln!("COMPACT  Nothing to compact; keeping the two newest groups.");
    } else {
        return Ok(Some(Event::Compact));
    };
    Ok(None)
}

fn handle_memory(req: Request<'_>) -> Result<Option<Event>> {
    let Request {
        session,
        root,
        name,
        arg,
        ..
    } = req;
    super::memory::command(root, name, session, arg)
}

fn handle_verify(req: Request<'_>) -> Result<Option<Event>> {
    let Request { session, arg, .. } = req;
    session.context("No snapshot yet. Submit a task first.")?;
    Ok(Some(Event::Verify(arg.to_owned())))
}

fn handle_last(req: Request<'_>) -> Result<Option<Event>> {
    let Request { session, .. } = req;
    session
        .context("no completed answer yet")?
        .print_last(&mut io::stdout())?;
    Ok(None)
}

fn handle_usage(req: Request<'_>) -> Result<Option<Event>> {
    let Request { session, .. } = req;
    match session {
        None => eprintln!("No task yet. Submit a task to see token usage."),
        Some(s) => {
            let task = s.task_usage.as_ref().map_or_else(
                || "TASK     Unavailable for this checkpoint; starts with the next task.".into(),
                |usage| usage.line("TASK"),
            );
            eprintln!("{task}\n{}", s.usage.line("SESSION"));
        }
    };
    Ok(None)
}

fn handle_status(req: Request<'_>) -> Result<Option<Event>> {
    let Request {
        session, budget, ..
    } = req;
    match session {
        Some(s) => {
            let model = s.agent.base["model"]
                .as_str()
                .filter(|id| crate::api::valid_slug(id))
                .unwrap_or("unknown");
            let mode = if s.workspace.is_some() {
                "sync"
            } else {
                "isolated"
            };
            eprintln!("SESSION  {model}  |  {mode}  |  Offline Docker");
            if !s.policy.automatic() {
                eprintln!("SYNC     --publish {}", s.policy.name());
            }
            if let Some(w) = s.workspace.as_ref().filter(|w| !w.only().is_empty()) {
                eprintln!("ONLY     {}", w.only());
            }
            let names = if s.agent.coding_tools() {
                "bash  read_file  search  apply_patch"
            } else {
                "bash (legacy)"
            };
            eprintln!("TOOLS    {names}");
            eprintln!(
                "TASKS    Answered: {}  |  Queued: {}  |  Compactions: {}",
                s.completed,
                s.pending.len(),
                s.compactions
            );
            s.report_outcome()?;
            eprintln!("{}", s.usage.summary());
            eprintln!("{}", context(s, budget)?);
        }
        None => eprintln!(
            "SESSION  New  |  no checkpoint yet\nMODEL    Selected on the first task\nTASKS    Answered: 0  |  Queued: 0"
        ),
    };
    Ok(None)
}

fn handle_only(req: Request<'_>) -> Result<Option<Event>> {
    let Request { session, arg, .. } = req;
    match session {
        Some(s) if arg.is_empty() => {
            selection(s.workspace.as_ref().map(|w| w.only()));
            Ok(None)
        }
        _ => Ok(Some(Event::Only(arg.to_owned()))),
    }
}

fn handle_changes(req: Request<'_>) -> Result<Option<Event>> {
    let Request {
        session, cmd, arg, ..
    } = req;
    let saved = session.context("No task yet. Send a task before reviewing changes.")?;
    let preview = (cmd == "/diff").then_some(arg);
    saved.review_preserved()?;
    if saved.held {
        eprint!(
            "{}",
            crate::progress::diff(&saved.pending_preview(preview)?)
        );
        return Ok(None);
    }
    let review = saved
        .review
        .as_ref()
        .context("No baseline saved for this task. Review is available after the next task.")?;
    eprint!(
        "{}",
        crate::progress::diff(&review.render(&saved.project, preview)?)
    );
    Ok(None)
}

fn handle_history(req: Request<'_>) -> Result<Option<Event>> {
    let Request {
        root,
        session,
        name,
        arg,
        ..
    } = req;
    let dir = root.join(format!("session-{name}"));
    super::activity::history(&dir, session, arg, &mut io::stderr())?;
    Ok(None)
}

fn handle_output(req: Request<'_>) -> Result<Option<Event>> {
    let Request { session, arg, .. } = req;
    show_output(session, arg, &mut io::stderr())?;
    Ok(None)
}

fn handle_storage(req: Request<'_>) -> Result<Option<Event>> {
    let Request { root, arg, .. } = req;
    storage::report(root, arg, &mut io::stderr())?;
    Ok(None)
}

fn handle_checkpoints(req: Request<'_>) -> Result<Option<Event>> {
    let Request { session, .. } = req;
    if session.is_some() {
        return Ok(Some(Event::Checkpoints));
    }
    eprintln!("CHECKPOINTS  No saved session yet.");
    Ok(None)
}

fn handle_restore(req: Request<'_>) -> Result<Option<Event>> {
    let Request {
        session, cmd, arg, ..
    } = req;
    session.context("No saved session yet.")?;
    let usage = match cmd {
        "/undo" => "usage: /undo N",
        "/redo" => "usage: /redo N",
        _ => "usage: /restore N [apply]",
    };
    let mut words = arg.split_whitespace();
    let raw = words.next().context(usage)?;
    let id = raw
        .parse::<u64>()
        .ok()
        .filter(|n| *n > 0 && n.to_string() == raw)
        .context(usage)?;
    let event = match (cmd, words.next()) {
        ("/undo", None) => Event::Preview(id, Direction::Undo),
        ("/redo", None) => Event::Preview(id, Direction::Redo),
        ("/restore", None) => Event::Restore(id, false),
        ("/restore", Some("apply")) if words.next().is_none() => Event::Restore(id, true),
        _ => anyhow::bail!(usage),
    };
    Ok(Some(event))
}

fn handle_sessions(req: Request<'_>) -> Result<Option<Event>> {
    let Request { root, .. } = req;
    let mut names = Vec::new();
    if root.try_exists()? {
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            if let Some(name) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.strip_prefix("session-"))
                && valid_name(name)
                && entry.file_type()?.is_dir()
                && entry.path().join("state.json").is_file()
            {
                names.push(name.to_owned());
            }
        }
    }
    names.sort();
    eprintln!("Saved sessions ({}): {}", names.len(), names.join(", "));
    Ok(None)
}

fn handle_resume(req: Request<'_>) -> Result<Option<Event>> {
    let Request { root, arg, .. } = req;
    ensure!(valid_name(arg), "usage: /resume NAME");
    let owner = super::claim(root, arg)?;
    let saved = Session::load(&root.join(format!("session-{arg}")))?;
    Ok(Some(Event::Resume(arg.into(), Box::new(saved), owner)))
}

fn handle_tasks(req: Request<'_>) -> Result<Option<Event>> {
    let Request { arg, .. } = req;
    Ok(Some(Event::Tasks(chain(Path::new(arg))?)))
}

fn handle_export(req: Request<'_>) -> Result<Option<Event>> {
    let Request { session, arg, .. } = req;
    session
        .context("no project yet")?
        .project
        .export(Path::new(arg))?;
    eprintln!("Project exported.");
    Ok(None)
}

pub(super) async fn input_line() -> Result<String> {
    // Blocking stdin must not prevent Ctrl+C or the session deadline.
    let (send, recv) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let result = io::stdin()
            .lock()
            .take(LINE_BYTES as u64)
            .read_line(&mut line)
            .map(|size| (size, line));
        let _ = send.send(result);
    });
    let (size, line) = recv.await??;
    ensure!(
        size < LINE_BYTES,
        "interactive input exceeds {} bytes",
        crate::limits::PROMPT_BYTES
    );
    Ok(line)
}

pub(super) async fn read(
    name: &str,
    root: &Path,
    session: Option<&Session>,
    limits: &super::Limits,
) -> Result<Event> {
    let budget = session.map(|s| limits.budget(s.agent.budget));
    if !crate::progress::quiet()
        && let Some(s) = session
    {
        eprintln!("\n{}", context(s, budget)?);
    }
    loop {
        if crate::progress::interactive() {
            eprint!("{name}  {} ", crate::progress::accent(">"));
        } else {
            eprint!("onetool[{name}]> ");
        }
        io::stderr().flush()?;
        let line = input_line().await?;
        if line.is_empty() {
            return Ok(Event::Exit);
        }
        match dispatch(&line, root, session, Some(limits), name) {
            Ok(Some(event)) => return Ok(event),
            Ok(None) => (),
            // An unknown name too: the next piped line was meant for that session.
            Err(error) if line.split_whitespace().next() == Some("/resume") => {
                allowed("RESUME", Err(error))?;
            }
            Err(error) => eprintln!("{error:#}"),
        }
    }
}
