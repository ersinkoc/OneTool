//! Local terminal commands are never model inputs or Bash commands.
use super::{Session, chain, valid_name, validate};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::VecDeque,
    fs,
    io::{self, BufRead, Read, Write},
    path::Path,
};

const HELP: &str = "Enter a task and press Enter. Each answer returns here.
  /sessions      List saved session names
  /resume NAME   Switch to a checkpoint and continue unfinished tasks
  /last          Print the last completed answer again
  /status        Show this session's progress
  /tasks FILE    Run a UTF-8 prompt list (separate tasks with --- lines)
  /export DIR    Copy project files to a new directory
  /exit          Leave the session (also EOF)
Use // to send a prompt starting with /. Paths may contain spaces; omit quotes.";

pub(super) enum Event {
    Tasks(VecDeque<String>),
    Resume(String, Box<Session>),
    Exit,
}

pub(super) fn command(line: &str, root: &Path, session: Option<&Session>) -> Result<Option<Event>> {
    let line = line.trim();
    let (cmd, arg) = line
        .split_once(char::is_whitespace)
        .map_or((line, ""), |(c, a)| (c, a.trim()));
    match (cmd, arg) {
        ("", _) => (),
        ("/exit" | "/quit", "") => return Ok(Some(Event::Exit)),
        ("/help", "") => eprintln!("{HELP}"),
        ("/last", "") => session
            .context("no completed answer yet")?
            .print_last(&mut io::stdout())?,
        ("/status", "") => match session {
            Some(s) => eprintln!("Answered: {}  Compactions: {}", s.completed, s.compactions),
            None => eprintln!("New session. Send a task to create its first checkpoint."),
        },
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
            let saved = Session::load(&root.join(format!("session-{name}")))?;
            return Ok(Some(Event::Resume(name.into(), Box::new(saved))));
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

pub(super) async fn read(name: &str, root: &Path, session: Option<&Session>) -> Result<Event> {
    loop {
        eprint!("onetool[{name}]> ");
        io::stderr().flush()?;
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
        if size == 0 {
            return Ok(Event::Exit);
        }
        match command(&line, root, session) {
            Ok(Some(event)) => return Ok(event),
            Ok(None) => (),
            Err(error) => eprintln!("{error:#}"),
        }
    }
}
