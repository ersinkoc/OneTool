//! One meter per owned session. The transport and cancellation guard can update
//! counters without borrowing or committing the agent's in-flight exchange.
use serde::{Deserialize, Serialize};
use std::{cell::Cell, rc::Rc, time::Instant};

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
struct Sample {
    attempts: u64,
    retries: u64,
    partial: bool,
    task_ms: Option<u64>,
    #[serde(skip)]
    started: Option<Instant>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "Sample", into = "Sample")]
pub(super) struct Metrics(Rc<Cell<Sample>>);

impl From<Sample> for Metrics {
    fn from(sample: Sample) -> Self {
        Self(Rc::new(Cell::new(sample)))
    }
}

impl From<Metrics> for Sample {
    fn from(metrics: Metrics) -> Self {
        let mut sample = metrics.0.get();
        if let Some(start) = sample.started.take() {
            let ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
            sample.task_ms = sample.task_ms.map(|n| n.saturating_add(ms));
        }
        sample
    }
}

impl Metrics {
    pub fn legacy() -> Self {
        Sample {
            partial: true,
            ..Sample::default()
        }
        .into()
    }

    pub fn new() -> Self {
        Sample {
            task_ms: Some(0),
            ..Sample::default()
        }
        .into()
    }

    pub fn reset_task(&self) {
        self.0.set(Sample {
            task_ms: Some(0),
            started: None,
            ..self.0.get()
        });
    }

    pub fn begin(&self) {
        let mut s = self.0.get();
        s.started = Some(Instant::now());
        self.0.set(s);
    }

    pub fn stop(&self) {
        self.0.set(self.clone().into());
    }

    pub fn attempt(&self, retry: bool) {
        let mut s = self.0.get();
        s.attempts = s.attempts.saturating_add(1);
        s.retries = s.retries.saturating_add(u64::from(retry));
        self.0.set(s);
    }

    pub fn elapsed_ms(&self) -> Option<u64> {
        Sample::from(self.clone()).task_ms
    }

    pub fn duration(&self) -> String {
        self.elapsed_ms()
            .map_or_else(|| "duration unavailable".into(), |n| format!("{n} ms"))
    }

    pub fn calls(&self) -> String {
        let s = self.0.get();
        let note = if s.partial { " (since upgrade)" } else { "" };
        format!("{} attempts, {} retries{note}", s.attempts, s.retries)
    }
}
