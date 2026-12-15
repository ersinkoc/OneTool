//! Local accounting, separate from model input and the context byte budget.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Usage {
    input: u64,
    output: u64,
    cached: Option<u64>,
    reasoning: Option<u64>,
    reported: u64,
    missing: u64,
}

impl Usage {
    // A task already in progress on an older checkpoint has no reliable subtotal.
    pub fn record_response(&mut self, task: Option<&mut Self>, usage: &Value) {
        self.record(usage);
        if let Some(task) = task {
            task.record(usage);
        }
    }

    // Cached and reasoning tokens are subsets of input and output, respectively.
    pub fn record(&mut self, usage: &Value) {
        let (Some(input), Some(output)) = (
            usage["input_tokens"].as_u64(),
            usage["output_tokens"].as_u64(),
        ) else {
            self.missing = self.missing.saturating_add(1);
            return;
        };
        self.reported = self.reported.saturating_add(1);
        self.input = self.input.saturating_add(input);
        self.output = self.output.saturating_add(output);
        for (sum, field) in [
            (
                &mut self.cached,
                &usage["input_tokens_details"]["cached_tokens"],
            ),
            (
                &mut self.reasoning,
                &usage["output_tokens_details"]["reasoning_tokens"],
            ),
        ] {
            if let Some(n) = field.as_u64() {
                *sum = Some(sum.unwrap_or_default().saturating_add(n));
            }
        }
    }

    // A missing report is not a measurement of zero tokens. Expose subtotals
    // only when at least one response provided both input and output.
    pub fn token_counts(&self) -> Value {
        serde_json::json!({
            "input": (self.reported > 0).then_some(self.input),
            "output": (self.reported > 0).then_some(self.output),
            "cached": self.cached,
            "reasoning": self.reasoning,
            "reported": self.reported,
            "missing": self.missing,
        })
    }

    // A new task has spent zero. A missing response total makes the sum a lower bound.
    pub fn complete_total(&self) -> Option<u64> {
        (self.missing == 0).then(|| self.input.saturating_add(self.output))
    }

    pub fn missing_reports(&self) -> u64 {
        self.missing
    }

    pub fn total_label(&self) -> String {
        if self.reported == 0 {
            return "usage unavailable".into();
        }
        let suffix = if self.missing == 0 { "" } else { " (partial)" };
        format!("{} tokens{suffix}", self.input.saturating_add(self.output))
    }

    pub fn summary(&self) -> String {
        self.line("TOTAL")
    }

    pub fn line(&self, label: &str) -> String {
        if self.reported == 0 {
            return format!("{label:<9}Token usage unavailable");
        }
        let mut line = format!(
            "{label:<9}{} tokens  |  {} in  |  {} out",
            self.input.saturating_add(self.output),
            self.input,
            self.output
        );
        for (count, label) in [(self.cached, "cached"), (self.reasoning, "reasoning")] {
            if let Some(n) = count {
                line.push_str(&format!("  |  {n} {label}"));
            }
        }
        if self.missing > 0 {
            line.push_str(&format!("  |  partial: {} unreported", self.missing));
        }
        line
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Task {
    calls: u64,
    failed: u64,
    last_failed: bool,
    #[serde(default)]
    file_calls: u64,
}

impl Task {
    pub fn calls(&self) -> u64 {
        self.calls
    }

    pub fn record(&mut self, success: bool) {
        self.record_tool(success, false);
    }

    pub fn record_tool(&mut self, success: bool, file_tool: bool) {
        if file_tool {
            self.file_calls = self.file_calls.saturating_add(1);
        }
        self.calls = self.calls.saturating_add(1);
        self.last_failed = !success;
        if !success {
            self.failed = self.failed.saturating_add(1);
        }
    }

    pub fn report(&self, status: &str, usage: &Usage) {
        let label = if self.file_calls == 0 {
            "Bash"
        } else {
            "Tools"
        };
        let last = if self.last_failed {
            "  |  last tool failed"
        } else {
            ""
        };
        eprintln!(
            "RESULT   {status}  |  {label}: {} calls, {} failed{last}",
            self.calls, self.failed
        );
        eprintln!("{}", usage.summary());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn usage_survives_reload_without_counting_subsets_twice() -> anyhow::Result<()> {
        let mut usage = Usage::default();
        usage.record(&Value::Null);
        assert!(usage.summary().contains("unavailable"));
        usage.record(&json!({"input_tokens":20,"output_tokens":8,"input_tokens_details":{"cached_tokens":12},"output_tokens_details":{"reasoning_tokens":5}}));
        let mut restored: Usage = serde_json::from_slice(&serde_json::to_vec(&usage)?)?;
        restored.record(&json!({"input_tokens":3,"output_tokens":0}));
        assert_eq!(
            restored.summary(),
            "TOTAL    31 tokens  |  23 in  |  8 out  |  12 cached  |  5 reasoning  |  partial: 1 unreported"
        );
        Ok(())
    }
}
