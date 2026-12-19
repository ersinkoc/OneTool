//! Local result export runs under the session lock, before any work resumes.
use super::{Session, task_result};
use crate::project::sync::sidecar;
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{io::Write, path::Path};

#[derive(Clone, Copy, clap::ValueEnum)]
pub(in crate::session) enum Export {
    Json,
    Markdown,
}

impl Export {
    pub(in crate::session) fn write(
        self,
        dir: &Path,
        name: &str,
        out: &mut impl Write,
    ) -> Result<()> {
        let bytes =
            sidecar(dir, "state.json", 32 * 1024 * 1024)?.context("missing session checkpoint")?;
        let saved = Session::decode(&bytes)?;
        ensure!(
            saved.completed > 0 && saved.active.is_none(),
            "no completed result for the current snapshot"
        );
        ensure!(
            !saved.answer_pending && !saved.sync_conflict,
            "finish pending publication or delivery before exporting a result"
        );
        // A restore retains the conversation, but clears the plan for the old
        // snapshot. Legacy Bash-only sessions never had a plan.
        ensure!(
            !saved.agent.coding_tools() || saved.plan.is_some(),
            "no task result associated with this snapshot"
        );
        let result = task_result(&saved, name)?;
        match self {
            Self::Json => writeln!(out, "{result}")?,
            Self::Markdown => markdown(&result, out)?,
        }
        out.flush()?;
        Ok(())
    }
}

fn count(value: &Value) -> String {
    value
        .as_u64()
        .map_or_else(|| "unknown".into(), |n| n.to_string())
}

fn markdown(result: &Value, out: &mut impl Write) -> Result<()> {
    let field = |key: &str| result[key].as_str().context("missing task result field");
    writeln!(
        out,
        "# OneTool · `{}` · Task {}\n",
        field("session")?,
        result["task"]
    )?;
    writeln!(out, "- Result version: {}", result["version"])?;
    writeln!(out, "- Snapshot: `{}`", field("snapshot")?)?;
    writeln!(out, "- Verification: {}", field("verification")?)?;
    if let Some(status) = result["preserved"].as_str() {
        writeln!(out, "- Preserved regressions: {status}")?;
    }
    writeln!(out, "- Publication: {}", field("publication")?)?;
    let changes = &result["changes"];
    if changes.is_null() {
        writeln!(out, "- Sandbox changes: unavailable")?;
    } else {
        writeln!(
            out,
            "- Sandbox changes: {} added, {} modified, {} removed",
            changes["added"], changes["modified"], changes["removed"]
        )?;
    }
    let usage = &result["usage"];
    if usage.is_null() {
        writeln!(out, "- Usage: unavailable")?;
    } else {
        writeln!(
            out,
            "- Tokens: {} input, {} output (subsets: {} cached, {} reasoning)",
            count(&usage["input"]),
            count(&usage["output"]),
            count(&usage["cached"]),
            count(&usage["reasoning"])
        )?;
        writeln!(
            out,
            "- Responses: {} reported, {} missing",
            usage["reported"], usage["missing"]
        )?;
    }
    writeln!(out, "\n## Required checks\n")?;
    match result["checks"].as_array() {
        None => writeln!(out, "Unavailable.")?,
        Some(checks) if checks.is_empty() => writeln!(out, "No suites selected.")?,
        Some(checks) => {
            writeln!(out, "| Suite | Outcome | Passed | Failed | Skipped |")?;
            writeln!(out, "| --- | --- | ---: | ---: | ---: |")?;
            for check in checks {
                let counts = &check["counts"];
                writeln!(
                    out,
                    "| {} | {} | {} | {} | {} |",
                    check["suite"].as_str().context("missing suite")?,
                    check["outcome"].as_str().unwrap_or("unknown"),
                    count(&counts["passed"]),
                    count(&counts["failed"]),
                    count(&counts["skipped"])
                )?;
            }
        }
    }
    // Indent each line so a fence in the answer cannot close the literal
    // block to introduce links, HTML or fabricated report sections.
    writeln!(out, "\n## Answer\n")?;
    for line in field("answer")?.lines() {
        let clean = line.replace(
            |c: char| {
                (c.is_control() && c != '\t')
                    || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            },
            "�",
        );
        writeln!(out, "    {clean}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn render(result: &Value) -> Result<String> {
        let mut out = Vec::new();
        markdown(result, &mut out)?;
        Ok(String::from_utf8(out)?)
    }

    #[test]
    fn markdown_marks_missing_evidence_unavailable() -> Result<()> {
        let mut result = json!({
            "session": "demo", "task": 1, "version": 1, "snapshot": "s1",
            "verification": "unavailable", "publication": "held",
            "changes": null, "usage": null, "checks": null, "answer": "Done",
        });
        let text = render(&result)?;
        for line in [
            "- Sandbox changes: unavailable",
            "- Usage: unavailable",
            "## Required checks\n\nUnavailable.",
        ] {
            assert!(text.contains(line), "{line:?} in {text}");
        }
        assert!(!text.contains("Preserved regressions"));
        result["checks"] = json!([]);
        assert!(render(&result)?.contains("No suites selected."));
        result["checks"] = json!([{"outcome": "passed"}]);
        assert!(
            render(&result).is_err(),
            "a check without a suite is refused"
        );
        if let Some(fields) = result.as_object_mut() {
            fields.remove("snapshot");
        }
        assert!(render(&result).is_err(), "a missing field is refused");
        Ok(())
    }
}
