//! Cancellation can drop a future after accepting a tool but before saving its
//! result. Annotate only the last *durable* exchange, never that in-flight state.
use super::Session;
use std::path::Path;

pub(super) struct Pause<'a> {
    dir: &'a Path,
    metrics: super::metrics::Metrics,
    reason: Option<&'static str>,
    spend: Option<(crate::stats::Usage, Option<crate::stats::Usage>)>,
}

impl<'a> Pause<'a> {
    pub fn armed(dir: &'a Path, metrics: super::metrics::Metrics) -> Self {
        Self {
            dir,
            metrics,
            reason: Some("cancelled or deadline reached"),
            spend: None,
        }
    }

    // A task timeout can land after a complete model response but before the
    // corresponding command finishes. Keep its cost, never its partial work.
    pub fn record_spend(&mut self, session: &Session) {
        self.spend = Some((session.usage.clone(), session.task_usage.clone()));
    }

    pub fn finish(&mut self, error: Option<&anyhow::Error>) {
        self.reason = error.map(|err| {
            if let Some(stop) = err.downcast_ref::<super::budget::Stop>() {
                return stop.reason();
            }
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
            // A legacy timeout has accounting but no plan. Unrelated failures
            // (including rejected snapshots) must still leave legacy files alone.
            && (saved.plan.is_some() || self.spend.is_some())
        {
            self.metrics.stop();
            saved.metrics = self.metrics.clone();
            if let Some((usage, task)) = self.spend.take() {
                saved.usage = usage;
                saved.task_usage = task;
            }
            if let Some(plan) = &mut saved.plan {
                plan.pause = Some(reason.into());
            }
            if saved.save(self.dir).is_err() {
                eprintln!("Could not record pause reason; prior checkpoint retained");
            }
        }
    }
}
