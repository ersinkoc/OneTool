//! Reduce repetitive runner progress in the outgoing request, not the checkpoint.
use serde_json::Value;

pub(super) fn shorten(input: &mut [Value]) {
    let mut bash = None;
    for item in input {
        let pending = bash.take();
        if item["type"] == "function_call" && item["name"] == "bash" {
            bash = item["call_id"].as_str();
        } else if item["type"] == "function_call_output"
            && pending.is_some()
            && pending == item["call_id"].as_str()
            && let Some(shorter) = item["output"].as_str().and_then(summarize)
        {
            item["output"] = Value::String(shorter);
        }
    }
}

// Match only simple progress records. In particular, keep path dependencies,
// failed/ignored tests, source locations, stream boundaries and totals intact.
fn progress(line: &str) -> Option<&'static str> {
    let line = line.trim_end_matches(['\r', '\n']);
    let ident = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_');
    if let Some(name) = line.strip_suffix(" ... ok") {
        if let Some(test) = name.strip_prefix("test ")
            && test.split("::").all(ident)
        {
            return Some("passing test");
        }
        if let Some((method, qualified)) = name.strip_suffix(')').and_then(|s| s.split_once(" ("))
            && method.starts_with("test")
            && ident(method)
            && qualified.split('.').all(ident)
        {
            return Some("passing test");
        }
    }
    let mut fields = line.split_ascii_whitespace();
    if matches!(fields.next(), Some("Compiling" | "Checking" | "Fresh"))
        && fields.next()?.split('-').all(ident)
        && let Some(version) = fields.next()?.strip_prefix('v')
        && fields.next().is_none()
    {
        let mut parts = version.split('.');
        if parts
            .by_ref()
            .take(3)
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .count()
            == 3
            && parts.next().is_none()
        {
            return Some("build progress");
        }
    }
    None
}

fn summarize(output: &str) -> Option<String> {
    if output.len() < 2048 {
        return None;
    }
    let (status, streams) = output.split_once("\nstdout:\n")?;
    // Newer results add one `result:` line below the status.
    let status = status
        .split_once("\nresult: {")
        .map_or(status, |(status, _)| status);
    status
        .strip_prefix("exit status: ")
        .or_else(|| status.strip_prefix("exit code: "))?
        .parse::<i32>()
        .ok()?;
    if !streams.contains("\nstderr:\n") {
        return None;
    }

    let mut lines = output.split_inclusive('\n').peekable();
    let mut summary = String::new();
    while let Some(first) = lines.next() {
        summary.push_str(first);
        let Some(kind) = progress(first) else {
            continue;
        };
        let start = summary.len();
        let mut count = 0;
        let mut last = "";
        while let Some(line) = lines.next_if(|line| progress(line) == Some(kind)) {
            summary.push_str(line);
            last = line;
            count += 1;
        }
        if count >= 5 {
            let notice = format!("[OneTool: {} {kind} lines omitted]\n", count - 1);
            if notice.len() + last.len() < summary.len() - start {
                summary.truncate(start);
                summary.push_str(&notice);
                summary.push_str(last);
            }
        }
    }
    (summary.len() < output.len()).then_some(summary)
}
