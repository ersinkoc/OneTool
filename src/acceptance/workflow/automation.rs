use super::*;

mod export;
mod preserved;

#[test]
fn automation_flags_are_session_only() {
    for flag in ["--json", "--jsonl"] {
        assert!(Cli::try_parse_from(["onetool", flag, "Explain"]).is_ok());
        assert!(Cli::try_parse_from(["onetool", "session", "demo", flag, "Explain"]).is_ok());
        assert!(Cli::try_parse_from(["onetool", "run", flag, "Explain"]).is_err());
        assert!(Cli::try_parse_from(["onetool", flag, "-i", "Explain"]).is_err());
    }
    assert!(Cli::try_parse_from(["onetool", "--json", "--jsonl", "Explain"]).is_err());
}

// Expose only synthetic fixture stdout to tests/automation.ps1 via --nocapture.
fn record(line: &str) -> serde_json::Result<Value> {
    let value = serde_json::from_str(line)?;
    eprintln!("\nWIRE {line}");
    Ok(value)
}

fn events(run: &Run, expected: &[&str]) -> Result<Vec<Value>> {
    let rows = run
        .stdout
        .lines()
        .map(record)
        .collect::<serde_json::Result<Vec<Value>>>()?;
    assert_eq!(rows.len(), expected.len(), "{}", run.stdout);
    for (index, (row, kind)) in rows.iter().zip(expected).enumerate() {
        assert_eq!(row["version"], 1);
        assert_eq!(row["seq"], index + 1);
        assert_eq!(row["event"], *kind);
        assert_eq!(row["session"], "demo");
    }
    Ok(rows)
}

#[tokio::test]
async fn automation_json_reports_only_current_required_checks() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    fs::write(
        root.join("project Ω/test_case.py"),
        "import unittest\nclass Case(unittest.TestCase):\n def test_valid(self): self.assertTrue(True)\n",
    )?;
    let run = invoke(
        root,
        &["--json", "--publish", "verified", "Edit note.txt"],
        "",
        &[bash("edit", "echo content > note.txt"), answer("done")],
        true,
    )
    .await?;
    let result = record(run.stdout.trim_end())?;
    assert_eq!(result["publication"], "sync complete");
    assert_eq!(result["verification"], "passed");
    assert_eq!(
        result["checks"],
        json!([{"suite":"Unittest","outcome":"passed","counts":{"passed":1,"failed":0,"skipped":0}}])
    );
    assert_eq!(fs::read(root.join("project Ω/note.txt"))?, b"content\n");
    Ok(())
}

#[tokio::test]
async fn automation_json_preserves_unknown_and_zero() -> Result<()> {
    for (usage, count) in [
        (Value::Null, Value::Null),
        (json!({"input_tokens":0, "output_tokens":0}), json!(0)),
    ] {
        let tmp = fixture()?;
        let text = "quoted \"answer\"\nΩ";
        let reply = json!({"type":"response.completed","response":{"status":"completed","output":[answer(text)],"usage":usage}});
        let run = invoke(
            tmp.path(),
            &[
                "--json",
                "--isolated",
                "--name",
                "demo",
                "Explain private prompt",
            ],
            "",
            &[reply],
            true,
        )
        .await?;
        assert_eq!(run.stdout.lines().count(), 1);
        assert!(!run.stdout.contains("private prompt"));
        let result = record(run.stdout.trim_end())?;
        assert_eq!(result["version"], 1);
        assert_eq!(result["session"], "demo");
        assert_eq!(result["task"], 1);
        assert_eq!(result["answer"], text);
        assert_eq!(result["publication"], "isolated");
        assert_eq!(
            result["changes"],
            json!({"added":0,"modified":0,"removed":0})
        );
        assert_eq!(result["usage"].get("input"), Some(&count));
        assert_eq!(result["usage"].get("output"), Some(&count));
        assert_eq!(result["usage"].get("cached"), Some(&Value::Null));
        assert!(result["snapshot"].is_string());
        assert!(run.stderr.contains("PROMPT"));
    }
    Ok(())
}

#[tokio::test]
async fn automation_jsonl_resume_keeps_task_order_and_holds_approval() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(root.join("queue.md"), "Edit a\n---\nExplain the change")?;
    let invalid = invoke(
        root,
        &["--json", "--file", "../queue.md", "--name", "demo"],
        "",
        &[],
        false,
    )
    .await?;
    assert_eq!(invalid.code, 1);
    assert!(invalid.stderr.contains("--jsonl") && invalid.stdout.is_empty());
    let first = invoke(
        root,
        &[
            "session",
            "demo",
            "--jsonl",
            "--publish",
            "ask",
            "--turns",
            "1",
            "--file",
            "../queue.md",
        ],
        "yes\n",
        &[bash("once", "echo private > a")],
        false,
    )
    .await?;
    events(
        &first,
        &["session.started", "task.started", "session.failed"],
    )?;
    assert_eq!(first.code, 1);
    assert!(!first.stdout.contains("private"));
    let resume = invoke(
        root,
        &["--jsonl", "--resume", "demo"],
        "yes\n",
        &[answer("one"), answer("two")],
        true,
    )
    .await?;
    let rows = events(
        &resume,
        &[
            "session.resumed",
            "task.started",
            "task.result",
            "task.started",
            "task.result",
            "session.finished",
        ],
    )?;
    assert_eq!(resume.code, 0);
    assert_eq!(rows[1]["task"], 1);
    assert_eq!(rows[2]["result"]["task"], 1);
    assert_eq!(rows[2]["result"]["answer"], "one");
    assert_eq!(rows[2]["result"]["usage"]["input"], 2468);
    assert_eq!(rows[2]["result"]["changes"]["added"], 1);
    assert_eq!(rows[2]["result"]["publication"], "held");
    assert_eq!(rows[3]["task"], 2);
    assert_eq!(rows[4]["result"]["task"], 2);
    assert_eq!(rows[4]["result"]["answer"], "two");
    assert_eq!(rows[4]["result"]["usage"]["input"], 1234);
    assert!(!resume.stderr.contains("[y/N]") && !resume.stdout.contains("private"));
    assert!(!host.join("a").exists());
    let idle = invoke(root, &["--resume", "demo", "--json"], "", &[], false).await?;
    assert!(idle.stdout.is_empty() && idle.stderr.contains("no pending task"));
    Ok(())
}

mod unattended;
