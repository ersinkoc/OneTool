//! One in-flight operation, no background workers or terminal escape sequences.
use anyhow::Result;
use std::{
    future::Future,
    time::{Duration, Instant},
};

/// The local compaction budget is serialized JSON bytes, not provider tokens.
pub fn context(used: usize, budget: Option<usize>) -> String {
    let kib = used as f64 / 1024.0;
    let Some(limit) = budget.filter(|&n| n > 0) else {
        return format!("CONTEXT  {kib:.1} KiB  |  budget available on next request");
    };
    let percent = used.saturating_mul(100) / limit;
    let filled = percent.min(100) / 10;
    let signal = if used >= limit * 4 / 5 {
        "  ! compact at 80%"
    } else {
        ""
    };
    format!(
        "CONTEXT  [{}{}] {percent:>3}%  |  {kib:.1} / {:.1} KiB{signal}",
        "#".repeat(filled),
        "-".repeat(10 - filled),
        limit as f64 / 1024.0
    )
}

pub fn usage(usage: &serde_json::Value) -> Option<String> {
    let fields = [
        (&usage["input_tokens"], "in"),
        (&usage["input_tokens_details"]["cached_tokens"], "cached"),
        (&usage["output_tokens"], "out"),
        (
            &usage["output_tokens_details"]["reasoning_tokens"],
            "reasoning",
        ),
    ];
    let parts: Vec<_> = fields
        .into_iter()
        .filter_map(|(value, label)| value.as_u64().map(|n| format!("{n} {label}")))
        .collect();
    (!parts.is_empty()).then(|| format!("TOKENS   {}", parts.join("  |  ")))
}

/// Quote untrusted tool output, retaining the beginning and the diagnostic tail.
pub fn preview(output: &str, index: usize) -> String {
    let mut text = format!("BASH OUTPUT  |  #{index} (newest first)\n");
    let lines = output.lines().count();
    for (i, line) in output.lines().enumerate() {
        if lines > 20 && (6..lines - 14).contains(&i) {
            if i == 6 {
                text.push_str(&format!("  | ... {} lines omitted ...\n", lines - 20));
            }
            continue;
        }
        text.push_str("  | ");
        let mut chars = line.chars().map(|c| match c {
            '\t' => ' ',
            '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => '�',
            c if c.is_control() => '�',
            c => c,
        });
        text.extend(chars.by_ref().take(96));
        if chars.next().is_some() {
            text.push_str("...");
        }
        text.push('\n');
    }
    text
}

pub async fn watch<T>(label: &str, work: impl Future<Output = Result<T>>) -> Result<T> {
    let started = Instant::now();
    eprintln!("{label}: running");
    tokio::pin!(work);
    loop {
        tokio::select! {
            result = &mut work => {
                let status = if result.is_ok() { "finished" } else { "failed" };
                eprintln!("{label}: {status} | elapsed {:.1}s", started.elapsed().as_secs_f64());
                return result;
            }
            _ = tokio::time::sleep(Duration::from_secs(5)) => {
                eprintln!("{label}: still running | elapsed {}s", started.elapsed().as_secs());
            }
        }
    }
}

// A dropped prompt future (Ctrl+C or deadline) needs the same advice as an error.
pub struct Prompt<'a> {
    name: &'a str,
    started: Instant,
    complete: bool,
}

impl<'a> Prompt<'a> {
    pub fn start(name: &'a str) -> Self {
        Self {
            name,
            started: Instant::now(),
            complete: false,
        }
    }

    pub fn finish(mut self) {
        self.complete = true;
    }
}

impl Drop for Prompt<'_> {
    fn drop(&mut self) {
        use std::io::Write;
        let mut err = std::io::stderr().lock();
        let status = if self.complete { "complete" } else { "paused" };
        let _ = writeln!(
            err,
            "Prompt {status} | elapsed {:.1}s",
            self.started.elapsed().as_secs_f64()
        );
        if !self.complete {
            let _ = writeln!(
                err,
                "After fixing the error, resume from the original directory: onetool --resume {}",
                self.name
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_is_a_byte_budget_not_token_usage() {
        assert_eq!(
            context(32768, Some(65536)),
            "CONTEXT  [#####-----]  50%  |  32.0 / 64.0 KiB"
        );
        assert!(context(8192, Some(10240)).contains("80%  |  8.0 / 10.0 KiB  !"));
        assert!(context(12000, Some(10000)).contains("[##########] 120%"));
        assert!(!context(4096, None).contains('%'));
        assert!(usage(&serde_json::Value::Null).is_none());
        assert_eq!(
            usage(&serde_json::json!({"input_tokens":0})).as_deref(),
            Some("TOKENS   0 in")
        );
    }

    #[test]
    fn preview_bounds_untrusted_output_and_preserves_tail() {
        let output = format!(
            "\x1b[2J\r\u{202e}{}\n{}test failed",
            "界".repeat(200),
            "detail\n".repeat(50)
        );
        let text = preview(&output, 1);
        assert!(text.contains("32 lines omitted"));
        assert!(text.ends_with("  | test failed\n"));
        assert!(text.lines().all(|l| l.chars().count() <= 103));
        assert!(!text.contains(['\x1b', '\r', '\u{202e}']));
    }
}
