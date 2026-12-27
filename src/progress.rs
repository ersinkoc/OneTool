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
    for line in excerpt(output, 6, 14) {
        text.push_str("  | ");
        text.push_str(&line);
        text.push('\n');
    }
    text
}

/// Untrusted prose, wrapped at spaces instead of cut, at most 16 rows. Every row
/// sits behind a gutter, so none can pass for a status line or a prompt.
pub fn prose(text: &str) -> String {
    const WIDTH: usize = 96;
    const ROWS: usize = 16;
    let mut rows = Vec::new();
    for line in text.trim().lines() {
        let mut row = String::new();
        for word in line.split_whitespace() {
            if !row.is_empty() && row.chars().count() + 1 + word.chars().count() > WIDTH {
                rows.push(std::mem::take(&mut row));
            }
            if !row.is_empty() {
                row.push(' ');
            }
            row.push_str(word);
        }
        rows.push(row);
        if rows.len() > ROWS {
            rows.truncate(ROWS);
            rows.push("...".into());
            break;
        }
    }
    rows.iter()
        .map(|row| format!("  | {}\n", snippet(row, WIDTH)))
        .collect()
}

/// The first and last lines of untrusted text, each cleaned and shortened.
pub fn excerpt(text: &str, head: usize, tail: usize) -> Vec<String> {
    let lines = text.lines().count();
    let omitted = lines.saturating_sub(head + tail);
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if omitted > 0 && (head..lines - tail).contains(&i) {
            if i == head {
                out.push(format!("... {omitted} lines omitted ..."));
            }
            continue;
        }
        out.push(snippet(line, 96));
    }
    out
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

/// Colour repeats what the text already says; it never carries meaning alone.
#[derive(Clone, Copy)]
pub enum Ink {
    Accent,
    Added,
    Removed,
    Dim,
}

pub fn accent(text: &str) -> String {
    paint(text, Ink::Accent)
}

pub fn paint(text: &str, ink: Ink) -> String {
    styled(text, ink, color())
}

fn color() -> bool {
    let ansi = !cfg!(windows)
        || std::env::var_os("WT_SESSION").is_some()
        || std::env::var_os("TERM").is_some();
    interactive() && ansi && std::env::var_os("NO_COLOR").is_none()
}

fn styled(text: &str, ink: Ink, color: bool) -> String {
    if !color || text.is_empty() {
        return text.to_owned();
    }
    let code = match ink {
        Ink::Accent => "1;33",
        Ink::Added => "32",
        Ink::Removed => "31",
        Ink::Dim => "2",
    };
    format!("\x1b[{code}m{text}\x1b[0m")
}

/// Colour a rendered review, whose source lines always start with `+` or `-`.
pub fn diff(review: &str) -> String {
    colored_diff(review, color())
}

fn colored_diff(review: &str, color: bool) -> String {
    review
        .split_inclusive('\n')
        .map(|line| {
            let (text, end) = line.strip_suffix('\n').map_or((line, ""), |t| (t, "\n"));
            let ink = match text.as_bytes().first() {
                Some(b'+') => Ink::Added,
                Some(b'-') => Ink::Removed,
                Some(b'@' | b'\\' | b'.') => Ink::Dim,
                _ => return line.to_owned(),
            };
            styled(text, ink, color) + end
        })
        .collect()
}

pub fn bash_status(success: bool) -> String {
    let (mark, outcome, ink) = if success {
        ("OK", "passed", Ink::Added)
    } else {
        ("FAIL", "failed", Ink::Removed)
    };
    paint(&format!("{mark:<9}Bash: {outcome}"), ink)
}

// Keep the changing area short enough for a split pane. Erase it before
// printing a permanent detail, including retries, or when Ctrl+C drops watch.
const CLEAR: &str = "\r              \r";

pub fn detail(message: std::fmt::Arguments<'_>) {
    if !quiet() {
        eprintln!("{}", over_timer(message, live()));
    }
}

/// A warning that stays visible with `--quiet`, which has no timer to erase.
pub fn warn(message: std::fmt::Arguments<'_>) {
    eprintln!("{}", over_timer(message, live() && !quiet()));
}

fn over_timer(message: std::fmt::Arguments<'_>, live: bool) -> String {
    let clear = if live { CLEAR } else { "" };
    format!("{clear}{message}")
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
        for ink in [Ink::Accent, Ink::Added, Ink::Removed, Ink::Dim] {
            assert_eq!(styled("ok", ink, false), "ok");
            let text = styled("ok", ink, true);
            assert!(text.starts_with("\x1b[") && text.ends_with("mok\x1b[0m"));
        }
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
    fn messages_replace_the_timer_instead_of_joining_it() {
        let timer = waiting("model", 0, true);
        let text = over_timer(format_args!("Warning: x"), true);
        assert_eq!(text.rsplit('\r').next(), Some("Warning: x"));
        let blank = text.trim_start_matches('\r').split('\r').next();
        assert!(
            blank.is_some_and(|s| s.trim().is_empty() && s.len() >= timer.trim_matches('\r').len())
        );
        assert_eq!(over_timer(format_args!("Warning: x"), false), "Warning: x");
    }

    #[test]
    fn diff_colors_changed_lines_and_leaves_text_alone() {
        let review = "SANDBOX  1 modified\n  M  a\n@@ -1 +1 @@\n-old\n+new\n";
        assert_eq!(colored_diff(review, false), review);
        assert_eq!(
            colored_diff(review, true),
            "SANDBOX  1 modified\n  M  a\n\x1b[2m@@ -1 +1 @@\x1b[0m\n\x1b[31m-old\x1b[0m\n\x1b[32m+new\x1b[0m\n"
        );
    }

    #[test]
    fn excerpt_keeps_both_ends_and_cleans_each_line() {
        assert!(excerpt("", 2, 4).is_empty());
        assert_eq!(excerpt("1\n2\n3", 1, 2), ["1", "2", "3"]);
        assert_eq!(
            excerpt("1\n2\n3\n4\n5\x1b[2J", 1, 2),
            ["1", "... 2 lines omitted ...", "4", "5�[2J"]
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

    #[test]
    fn prose_wraps_and_stays_behind_the_gutter() {
        assert_eq!(
            prose(" One.\n\nPublish? [y/N]\x1b[2J "),
            "  | One.\n  | \n  | Publish? [y/N]\u{fffd}[2J\n"
        );
        let long = prose(&"word ".repeat(1000));
        assert_eq!(long.lines().count(), 17);
        assert!(
            long.lines()
                .all(|l| l.starts_with("  | ") && l.chars().count() <= 100)
        );
        assert!(long.ends_with("  | ...\n"));
        assert_eq!(
            prose(&"x".repeat(200)),
            format!("  | {}...\n", "x".repeat(96))
        );
    }
}
