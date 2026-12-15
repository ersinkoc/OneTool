//! Local terminal commands are never model inputs or Bash commands.
use super::{Session, chain, valid_name, validate};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::VecDeque,
    fs,
    io::{self, BufRead, Read, Write},
    path::Path,
};

mod storage;

const HELP: &str = "Enter a task and press Enter. Each answer returns here.
  /sessions      List saved session names
  /storage [NAME] Show saved session sizes and read-only cleanup preview
  /resume NAME   Switch to a checkpoint and continue unfinished tasks
  /checkpoints   List this session's pre-sync backups
  /restore N [apply] Preview affected paths; apply asks before writing
  /undo N        Preview reversing publication N (no writes)
  /redo N        Preview reapplying N after restore (no writes)
  /last          Print the last completed answer again
  /plan          Show saved workflow, criteria and checks
  /checks        Review required and manual checks (commands may be private)
  /context       Inspect budget and sourced notes (may show private text)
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

pub(super) enum Event {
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
    match (cmd, arg) {
        ("", _) => (),
        ("/exit" | "/quit", "") => return Ok(Some(Event::Exit)),
        ("/help", "") => eprintln!("{HELP}"),
        ("/budget", "") => limits.context("missing invocation limits")?.show(session),
        ("/plan", "") => session.context("No task yet.")?.show_plan()?,
        ("/checks", "") => session.context("No task yet.")?.show_checks()?,
        ("/map", words) => {
            let s = session.context("No snapshot yet. Submit a task first.")?;
            let query = if words.is_empty() {
                s.active
                    .as_deref()
                    .or_else(|| s.plan.as_ref().map(|plan| plan.goal.as_str()))
                    .unwrap_or_default()
            } else {
                words
            };
            eprint!("{}", s.project.project_map(query)?);
        }
        ("/context", "") => {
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
            }
        }
        ("/compact", "") => {
            let saved = session.context("No task yet.")?;
            ensure!(
                saved.agent.coding_tools(),
                "/compact requires a four-tool session"
            );
            if saved.agent.turns.len() <= super::compact::KEEP_RECENT {
                eprintln!("COMPACT  Nothing to compact; keeping the two newest groups.");
            } else {
                return Ok(Some(Event::Compact));
            }
        }
        ("/memory", args) => {
            return super::memory::command(root, name, session, args);
        }
        ("/verify", command) => {
            session.context("No snapshot yet. Submit a task first.")?;
            return Ok(Some(Event::Verify(command.to_owned())));
        }
        ("/last", "") => session
            .context("no completed answer yet")?
            .print_last(&mut io::stdout())?,
        ("/usage", "") => match session {
            None => eprintln!("No task yet. Submit a task to see token usage."),
            Some(s) => {
                let task = s.task_usage.as_ref().map_or_else(
                    || {
                        "TASK     Unavailable for this checkpoint; starts with the next task."
                            .into()
                    },
                    |usage| usage.line("TASK"),
                );
                eprintln!("{task}\n{}", s.usage.line("SESSION"));
            }
        },
        ("/status", "") => match session {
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
        },
        ("/changes", "") | ("/diff", _) => {
            let saved = session.context("No task yet. Send a task before reviewing changes.")?;
            let preview = (cmd == "/diff").then_some(arg);
            saved.review_preserved()?;
            if saved.held {
                eprint!("{}", saved.pending_preview(preview)?);
                return Ok(None);
            }
            let review = saved.review.as_ref().context(
                "No baseline saved for this task. Review is available after the next task.",
            )?;
            eprint!("{}", review.render(&saved.project, preview)?);
        }
        ("/history", arg) => super::activity::history(session, arg, &mut io::stderr())?,
        ("/output", arg) => show_output(session, arg, &mut io::stderr())?,
        ("/storage", name) => storage::report(root, name, &mut io::stderr())?,
        ("/checkpoints", "") => {
            if session.is_some() {
                return Ok(Some(Event::Checkpoints));
            }
            eprintln!("CHECKPOINTS  No saved session yet.");
        }
        ("/restore" | "/undo" | "/redo", args) => {
            session.context("No saved session yet.")?;
            let usage = match cmd {
                "/undo" => "usage: /undo N",
                "/redo" => "usage: /redo N",
                _ => "usage: /restore N [apply]",
            };
            let mut words = args.split_whitespace();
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
            return Ok(Some(event));
        }
        ("/sessions", "") => {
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
        }
        ("/resume", name) => {
            ensure!(valid_name(name), "usage: /resume NAME");
            let owner = super::claim(root, name)?;
            let saved = Session::load(&root.join(format!("session-{name}")))?;
            return Ok(Some(Event::Resume(name.into(), Box::new(saved), owner)));
        }
        ("/tasks", file) if !file.is_empty() => {
            return Ok(Some(Event::Tasks(chain(Path::new(file))?)));
        }
        ("/export", dest) if !dest.is_empty() => {
            session
                .context("no project yet")?
                .project
                .export(Path::new(dest))?;
            eprintln!("Project exported.");
        }
        _ if cmd.starts_with('/') && !cmd.starts_with("//") => {
            bail!("unknown or incomplete command; type /help")
        }
        _ => {
            let prompt = line.strip_prefix("//").map_or(line, |_| &line[1..]);
            validate(prompt)?;
            return Ok(Some(Event::Tasks([prompt.to_owned()].into())));
        }
    }
    Ok(None)
}

pub(super) async fn input_line() -> Result<String> {
    // Blocking stdin must not prevent Ctrl+C or the session deadline.
    let (send, recv) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let result = io::stdin()
            .lock()
            .take(16387)
            .read_line(&mut line)
            .map(|size| (size, line));
        let _ = send.send(result);
    });
    let (size, line) = recv.await??;
    ensure!(size < 16387, "interactive input exceeds 16384 bytes");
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
            Err(error) => eprintln!("{error:#}"),
        }
    }
}
