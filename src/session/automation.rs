//! Invocation-local delivery. Never serialize a checkpoint, tool payload or
//! verifier diagnostic to the public wire format.
use super::{Policy, Session, verify};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::io::Write;

mod export;
pub(super) use export::Export;

impl Session {
    pub(super) fn print_last(&self, out: &mut impl Write) -> Result<()> {
        let clean = self
            .last_answer()?
            .replace(|c: char| c.is_control() && !matches!(c, '\n' | '\t'), "");
        writeln!(out, "{clean}")?;
        out.flush()?;
        Ok(())
    }
}

// One public projection for live JSON, JSONL and local result export.
fn task_result(session: &Session, name: &str) -> Result<Value> {
    let snapshot = verify::digest(&session.project)?;
    let plan = session.plan.as_ref();
    Ok(json!({
        "version": 1,
        "session": name,
        "task": session.completed,
        "answer": session.last_answer()?,
        "snapshot": snapshot,
        "verification": plan.map_or("unavailable", |p| p.status(&snapshot)),
        "checks": plan.map(|p| p.check_results(&snapshot)),
        "preserved": plan.and_then(|p| p.preserved_status(&snapshot)),
        "publication": session.publication_status(),
        "changes": session.change_counts().map(|c| json!({"added":c.added,"modified":c.modified,"removed":c.removed})),
        "usage": session.task_usage.as_ref().map(|u| u.token_counts()),
    }))
}

#[derive(Debug)]
pub(crate) struct ApprovalRequired(String);

impl std::fmt::Display for ApprovalRequired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "user-action-required: review publication in the original directory with onetool --resume {} --publish ask",
            self.0
        )
    }
}

impl std::error::Error for ApprovalRequired {}

pub(super) trait Delivery {
    fn can_prompt(&self) -> bool;
    fn check_hold(&self, _session: &Session) -> Result<()> {
        Ok(())
    }
    fn start_task(&mut self, _task: u64) -> Result<()> {
        Ok(())
    }
    fn deliver(&mut self, session: &Session) -> Result<()>;
}

impl<W: Write> Delivery for W {
    fn can_prompt(&self) -> bool {
        true
    }
    fn deliver(&mut self, session: &Session) -> Result<()> {
        session.print_last(self)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    Text,
    Json,
    Jsonl,
}

impl Format {
    pub(super) fn select(json: bool, jsonl: bool) -> Self {
        if json {
            Self::Json
        } else if jsonl {
            Self::Jsonl
        } else {
            Self::Text
        }
    }

    pub(super) fn can_prompt(self, non_interactive: bool) -> bool {
        self == Self::Text && !non_interactive
    }

    // Check both sides of a resume before changing a saved policy or publishing.
    pub(super) fn validate(
        self,
        saved: Option<&Session>,
        queued: usize,
        policy: Option<Policy>,
        non_interactive: bool,
        name: &str,
    ) -> Result<()> {
        if self.can_prompt(non_interactive) {
            return Ok(());
        }
        // Stop before an explicit retry can call resume_policy and prompt.
        // A pending delivery still owes its result; let it replay first.
        if non_interactive
            && let Some(s) = saved
            && s.held
            && policy.unwrap_or(s.policy) == Policy::Ask
            && !s.answer_pending
        {
            return Err(ApprovalRequired(name.to_owned()).into());
        }
        // A held text session can change policy without producing a new result.
        // JSON and JSONL still require work to deliver.
        if self == Self::Text && policy.is_some() && saved.is_some_and(|s| s.held) {
            return Ok(());
        }
        let pending = saved.map_or(0, |s| {
            s.pending.len() + usize::from(s.active.is_some()) + usize::from(s.answer_pending)
        });
        ensure!(
            pending + queued > 0,
            "no pending task; supply a prompt or --file"
        );
        ensure!(
            self != Self::Json || pending + queued == 1,
            "--json requires one task; use --jsonl for a queue"
        );
        ensure!(
            non_interactive || !saved.is_some_and(|s| s.held && policy == Some(Policy::Ask)),
            "retry held approval without --json or --jsonl"
        );
        Ok(())
    }
}

pub(super) struct Output<W> {
    writer: W,
    format: Format,
    non_interactive: bool,
    name: String,
    seq: u64,
    broken: bool,
}

impl<W: Write> Output<W> {
    pub(super) fn open(
        writer: W,
        format: Format,
        name: &str,
        resume: bool,
        non_interactive: bool,
    ) -> Result<Self> {
        let mut out = Self {
            writer,
            format,
            non_interactive,
            name: name.into(),
            seq: 0,
            broken: false,
        };
        out.event(
            if resume {
                "session.resumed"
            } else {
                "session.started"
            },
            None,
            None,
        )?;
        Ok(out)
    }

    fn line(&mut self, value: &Value) -> Result<()> {
        let mut bytes = serde_json::to_vec(value)?;
        bytes.push(b'\n');
        // Never append a failure event to a partial record.
        self.broken = true;
        self.writer.write_all(&bytes)?;
        self.writer.flush()?;
        self.broken = false;
        Ok(())
    }

    fn event(&mut self, kind: &str, task: Option<u64>, result: Option<Value>) -> Result<()> {
        if self.format == Format::Jsonl {
            self.seq += 1;
            self.line(&json!({"version":1,"session":self.name,"seq":self.seq,"event":kind,"task":task,"result":result}))?;
        }
        Ok(())
    }

    pub(super) fn finish(&mut self, run: Result<()>) -> Result<()> {
        if !self.broken {
            let event = if run.is_ok() {
                "session.finished"
            } else {
                "session.failed"
            };
            if let Err(error) = self.event(event, None, None) {
                return match run {
                    Ok(()) => Err(error),
                    // Exit code 3 promises a delivered answer and final event, so drop the type.
                    Err(task) if task.is::<ApprovalRequired>() => {
                        Err(error.context(task.to_string()))
                    }
                    Err(task) => {
                        Err(task.context(format!("also failed to write final event: {error}")))
                    }
                };
            }
        }
        run
    }
}

impl<W: Write> Delivery for Output<W> {
    fn can_prompt(&self) -> bool {
        self.format.can_prompt(self.non_interactive)
    }

    fn check_hold(&self, session: &Session) -> Result<()> {
        if self.non_interactive && session.held && session.policy == Policy::Ask {
            return Err(ApprovalRequired(self.name.clone()).into());
        }
        Ok(())
    }

    fn start_task(&mut self, task: u64) -> Result<()> {
        self.event("task.started", Some(task), None)
    }

    fn deliver(&mut self, session: &Session) -> Result<()> {
        if self.format == Format::Text {
            return self.writer.deliver(session);
        }
        let result = task_result(session, &self.name)?;
        if self.format == Format::Json {
            self.line(&result)
        } else {
            self.event("task.result", Some(session.completed), Some(result))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lost_final_event_is_not_reported_as_an_approval_stop() -> Result<()> {
        struct Closing(bool);
        impl Write for Closing {
            fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
                if self.0 {
                    return Err(std::io::ErrorKind::BrokenPipe.into());
                }
                Ok(data.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        for lost in [false, true] {
            let mut out = Output::open(Closing(false), Format::Jsonl, "demo", false, true)?;
            out.writer.0 = lost;
            let stop = out.finish(Err(ApprovalRequired("demo".into()).into()));
            let error = stop.expect_err("the stop stays an error");
            assert_eq!(error.is::<ApprovalRequired>(), !lost);
            assert!(format!("{error:#}").contains("user-action-required"));
        }
        Ok(())
    }

    #[tokio::test]
    async fn automation_flush_failure_keeps_pending_delivery() -> Result<()> {
        struct Broken(Vec<u8>);
        impl Write for Broken {
            fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
                self.0.write(data)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Err(std::io::ErrorKind::BrokenPipe.into())
            }
        }
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let mut s = Session::new("demo".into(), None, ["Explain".into()].into())?;
        s.complete(dir, "saved".into())?;
        let mut out = Output::open(Broken(Vec::new()), Format::Json, "demo", false, false)?;
        assert!(s.publish(dir, &mut out).await.is_err());
        let mut saved = Session::load(dir)?;
        assert!(saved.answer_pending);
        let mut retry = Output::open(Vec::new(), Format::Json, "demo", true, false)?;
        saved.publish(dir, &mut retry).await?;
        assert_eq!(retry.writer, out.writer.0);
        assert_eq!(
            serde_json::from_slice::<Value>(&retry.writer)?["answer"],
            "saved"
        );
        assert!(!Session::load(dir)?.answer_pending);
        Ok(())
    }
}
