//! One in-flight operation. Only interactive stderr gets an updating line.
use anyhow::Result;
use std::{
    future::Future,
    io::{self, IsTerminal, Write},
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
    format!(
        "BASH OUTPUT  |  #{index} (newest first)\n{}",
        quoted(output)
    )
}

pub fn quoted(output: &str) -> String {
    let mut text = String::new();
    let lines = output.lines().count();
    for (i, line) in output.lines().enumerate() {
        if lines > 20 && (6..lines - 14).contains(&i) {
            if i == 6 {
                text.push_str(&format!("  | ... {} lines omitted ...\n", lines - 20));
            }
            continue;
        }
        text.push_str("  | ");
        text.push_str(&snippet(line, 96));
        text.push('\n');
    }
    text
}

pub fn snippet(value: &str, limit: usize) -> String {
    let mut chars = value.chars().map(|c| match c {
        '\t' => ' ',
        '\n' => '↵',
        '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => '�',
        c if c.is_control() => '�',
        c => c,
    });
    let mut text: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        text.push_str("...");
    }
    text
}

pub fn path_label(path: &std::path::Path) -> String {
    let text = path.to_string_lossy();
    let display = if cfg!(windows) {
        text.strip_prefix(r"\\?\").unwrap_or(&text)
    } else {
        &text
    };
    display.replace(
        |c: char| c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'),
        "�",
    )
}

// Scoped to one coding invocation, including nested model and Docker waits.
// Direct diagnostics, explicit REPL views and approval prompts stay visible.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Quiet,
    Normal,
    Verbose,
}

tokio::task_local! { pub(crate) static LEVEL: Level; }

pub fn quiet() -> bool {
    LEVEL
        .try_with(|level| *level == Level::Quiet)
        .unwrap_or(false)
}

pub fn verbose() -> bool {
    LEVEL
        .try_with(|level| *level == Level::Verbose)
        .unwrap_or(false)
}

pub fn routine(message: std::fmt::Arguments<'_>) {
    if !quiet() {
        eprintln!("{message}");
    }
}

pub fn interactive() -> bool {
    io::stderr().is_terminal() && std::env::var_os("TERM").as_deref() != Some("dumb".as_ref())
}

fn live_timer(terminal: bool, columns: Option<usize>) -> bool {
    // Leave room for CLEAR without wrapping onto the next line.
    terminal && columns.is_none_or(|width| width > CLEAR.trim_matches('\r').len())
}

fn live() -> bool {
    live_timer(
        interactive(),
        std::env::var("COLUMNS").ok().and_then(|s| s.parse().ok()),
    )
}

pub fn accent(text: &str) -> String {
    let ansi = !cfg!(windows)
        || std::env::var_os("WT_SESSION").is_some()
        || std::env::var_os("TERM").is_some();
    styled(
        text,
        interactive() && ansi,
        std::env::var_os("NO_COLOR").is_some(),
    )
}

fn styled(text: &str, ansi: bool, no_color: bool) -> String {
    if ansi && !no_color {
        format!("\x1b[1;33m{text}\x1b[0m")
    } else {
        text.to_owned()
    }
}

pub fn bash_status(success: bool) -> String {
    let (mark, outcome) = if success {
        ("OK", "passed")
    } else {
        ("FAIL", "failed")
    };
    accent(&format!("{mark:<9}Bash: {outcome}"))
}

// Keep the changing area short enough for a split pane. Erase it before
// printing a permanent detail, including retries, or when Ctrl+C drops watch.
const CLEAR: &str = "\r              \r";

pub fn detail(message: std::fmt::Arguments<'_>) {
    if quiet() {
        return;
    }
    let clear = if live() { CLEAR } else { "" };
    eprintln!("{clear}{message}");
}

struct WaitLine(bool);

impl Drop for WaitLine {
    fn drop(&mut self) {
        if self.0 {
            let _ = write!(io::stderr(), "{CLEAR}");
        }
    }
}

fn clock(seconds: u64) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn waiting(label: &str, seconds: u64, live: bool) -> String {
    if live {
        format!("\r  ...  {}", clock(seconds))
    } else if seconds == 0 {
        format!("{label}: running\n")
    } else {
        format!("{label}: still running | elapsed {seconds}s\n")
    }
}

pub async fn watch<T>(label: &str, work: impl Future<Output = Result<T>>) -> Result<T> {
    if quiet() {
        return work.await;
    }
    let started = Instant::now();
    let live = live();
    let line = WaitLine(live);
    if live {
        eprintln!("  {}  {}", accent(">"), accent(label));
    }
    eprint!("{}", waiting(label, 0, live));
    tokio::pin!(work);
    loop {
        tokio::select! {
            result = &mut work => {
                let status = if result.is_ok() { "finished" } else { "failed" };
                drop(line);
                if live {
                    let mark = if result.is_ok() { "done" } else { "failed" };
                    eprintln!("       {} in {:.1}s", accent(mark), started.elapsed().as_secs_f64());
                } else {
                    eprintln!("{label}: {status} | elapsed {:.1}s", started.elapsed().as_secs_f64());
                }
                return result;
            }
            _ = tokio::time::sleep(Duration::from_secs(if live { 1 } else { 5 })) => {
                eprint!("{}", waiting(label, started.elapsed().as_secs(), live));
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
        if self.complete && quiet() {
            return;
        }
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
    fn elapsed_time_reuses_one_short_line_only_on_a_terminal() {
        let label = "Turn 16/96 | model";
        let mut screen = String::new();
        for elapsed in [0, 5, 65, 120, 185] {
            let frame = waiting(label, elapsed, true);
            assert!(frame.starts_with('\r') && !frame.contains('\n'));
            assert!(frame.len() < 30);
            screen.push_str(&frame);
            let plain = waiting(label, elapsed, false);
            assert!(plain.starts_with(label) && plain.ends_with('\n'));
            assert!(!plain.contains(['\r', '\x1b']));
        }
        assert_eq!(screen.rsplit('\r').next(), Some("  ...  03:05"));
    }

    #[test]
    fn terminal_color_and_narrow_timer_are_independent() {
        assert_eq!(styled("ok", true, true), "ok");
        assert_eq!(styled("ok", false, false), "ok");
        assert!(styled("ok", true, false).contains('\x1b'));
        for columns in [0, 8, 14] {
            let line = waiting("model", 15, live_timer(true, Some(columns)));
            assert!(line.ends_with('\n') && !line.contains('\r'));
        }
        assert!(live_timer(true, Some(15)) && live_timer(true, None));
        assert!(!live_timer(false, Some(100)));
    }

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
