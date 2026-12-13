//! Cancellation can drop a future after accepting a tool but before saving its
//! result. Annotate only the last *durable* exchange, never that in-flight state.
use super::Session;
use std::path::Path;

pub(super) struct Pause<'a> {
    dir: &'a Path,
    reason: Option<&'static str>,
}

impl<'a> Pause<'a> {
    pub fn armed(dir: &'a Path) -> Self {
        Self {
            dir,
            reason: Some("cancelled or deadline reached"),
        }
    }

    pub fn finish(&mut self, error: Option<&anyhow::Error>) {
        self.reason = error.map(|err| {
            let message = format!("{err:#}");
            if message.contains("transport:") {
                "transport interrupted"
            } else if message.contains("turn budget") {
                "turn budget exhausted"
            } else if message.contains("loop:") {
                "repeated work"
            } else if message.contains("deadline") {
                "deadline reached"
            } else if message.contains("sandbox") || message.contains("Docker") {
                "environment unavailable"
            } else {
                "task interrupted"
            }
        });
    }
}

impl Drop for Pause<'_> {
    fn drop(&mut self) {
        let Some(reason) = self.reason else { return };
        if let Ok(mut saved) = Session::load(self.dir)
            && saved.active.is_some()
            && let Some(plan) = &mut saved.plan
        {
            plan.pause = Some(reason.into());
            if saved.save(self.dir).is_err() {
                eprintln!("Could not record pause reason; prior checkpoint retained");
            }
        }
    }
}
