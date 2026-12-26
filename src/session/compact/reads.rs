//! Rebuild references from the final request, never from archived turns or summaries.
use crate::{agent::REPEAT_NOTICE, tools::FileCall};
use serde_json::Value;
use std::collections::HashMap;

pub(super) fn shorten(input: &mut [Value]) {
    let mut anchors = HashMap::new();
    let mut replacements = Vec::new();
    for (index, pair) in input.windows(2).enumerate() {
        let [call, result] = pair else { continue };
        // A new task can import host edits. Any mutating tool is a barrier,
        // even if the observed lines happen to be identical afterwards.
        if call["role"] == "user" {
            anchors.clear();
        }
        if call["type"] != "function_call" || call["name"] == "search" {
            continue;
        }
        if call["name"] != "read_file" {
            anchors.clear();
            continue;
        }
        let (Some(id), Some(args), Some(output)) = (
            call["call_id"].as_str(),
            call["arguments"].as_str(),
            result["output"].as_str(),
        ) else {
            continue;
        };
        if result["type"] != "function_call_output"
            || result["call_id"] != id
            || id.is_empty()
            || id.len() > 256
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        {
            continue;
        }
        let Ok(FileCall::ReadFile(read)) = FileCall::parse("read_file", args) else {
            continue;
        };
        // Outlines skip lines, so their rows cannot prove a full read.
        if read.outline() {
            continue;
        }
        let ranges: Vec<_> = read
            .ranges()
            .map(|(path, start, end)| (path.to_owned(), start, end))
            .collect();
        let body = output.strip_suffix(REPEAT_NOTICE).unwrap_or(output);
        // The helper emits numbered rows only for a successful read. Errors,
        // EOF and its unnumbered truncation marker must stay verbatim.
        // Only headers and end markers join them when a call reads several files.
        let several = read.several_files();
        let mut numbers = ranges.iter().flat_map(|(_, start, end)| *start..=*end);
        if !body.split('\n').all(|line| {
            if several {
                return line.starts_with("== ")
                    || line.starts_with("[end of file at line ")
                    || line
                        .split_once(": ")
                        .is_some_and(|(n, _)| n.parse::<u32>().is_ok());
            }
            line.split_once(": ").is_some_and(|(n, _)| {
                numbers
                    .next()
                    .is_some_and(|expected| n.parse::<u32>() == Ok(expected))
            })
        }) {
            continue;
        }
        if let Some(&(previous, anchor)) = anchors.get(&ranges)
            && previous == body
        {
            let mut reference = format!("[OneTool: same lines as read_file call {anchor}]");
            if reference.len() < body.len() {
                if body != output {
                    reference.push_str(REPEAT_NOTICE);
                }
                replacements.push((index + 1, reference));
            }
        } else {
            anchors.insert(ranges, (body, id));
        }
    }
    // Keep comparisons against original results and never chain references.
    for (index, reference) in replacements {
        if let Some(result) = input.get_mut(index) {
            result["output"] = Value::String(reference);
        }
    }
}
