use super::*;

#[test]
fn task_budget_flags_are_bounded_and_session_only() {
    for flag in ["--task-seconds", "--tokens", "--repairs"] {
        assert!(Cli::try_parse_from(["onetool", flag, "1", "Explain"]).is_ok());
        assert!(
            Cli::try_parse_from(["onetool", "session", "meter", "--resume", flag, "1"]).is_ok()
        );
        assert!(Cli::try_parse_from(["onetool", "run", flag, "1", "Explain"]).is_err());
    }
    for (flag, value) in [
        ("--task-seconds", "0"),
        ("--tokens", "0"),
        ("--repairs", "3"),
    ] {
        assert!(Cli::try_parse_from(["onetool", flag, value]).is_err());
    }
}

fn state(root: &Path) -> std::path::PathBuf {
    root.join(".onetool/sessions/session-meter/state.json")
}

#[tokio::test]
async fn task_budget_tokens_pause_and_reset_only_on_next_prompt() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    fs::write(root.join("tasks.md"), "Explain one\n---\nExplain two")?;
    let first = invoke(
        root,
        &[
            "--name",
            "meter",
            "--mode",
            "ask",
            "--tokens",
            "1276",
            "--jsonl",
            "--file",
            "../tasks.md",
        ],
        "",
        &[bash("a", "true")],
        false,
    )
    .await?;
    assert!(
        first.stderr.contains("token budget exhausted"),
        "{}",
        first.stderr
    );
    assert!(first.stdout.contains("session.failed") && !first.stdout.contains("task.result"));
    let saved: Value = serde_json::from_slice(&fs::read(state(root))?)?;
    assert_eq!(saved["pending"], json!(["Explain two"]));
    assert_eq!(saved["task_usage"]["reported"], 1);
    assert_eq!(saved["plan"]["pause"], "token budget exhausted");
    let blocked = invoke(
        root,
        &["--resume", "meter", "--tokens", "1276"],
        "",
        &[],
        false,
    )
    .await?;
    assert!(blocked.stderr.contains("token budget exhausted") && blocked.stdout.is_empty());
    // Cached tokens are a subset, not extra spend. A last answer can cross the cap.
    let run = invoke(
        root,
        &["--resume", "meter", "--tokens", "1277", "--jsonl"],
        "",
        &[answer("one"), bash("b", "false"), answer("two")],
        true,
    )
    .await?;
    let rows = run
        .stdout
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    let results: Vec<_> = rows
        .iter()
        .filter(|r| r["event"] == "task.result")
        .map(|r| &r["result"])
        .collect();
    assert_eq!(results.len(), 2);
    for result in results {
        assert_eq!(result["usage"]["reported"], 2);
        assert_eq!(result["usage"]["input"], 2468);
    }
    Ok(())
}

#[tokio::test]
async fn task_budget_missing_usage_and_local_display() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let args = [
        "--name",
        "meter",
        "--tokens",
        "10",
        "--task-seconds",
        "60",
        "--repairs",
        "0",
        "--turns",
        "3",
    ];
    let empty = invoke(root, &args, "/budget\n/exit\n", &[], true).await?;
    assert!(empty.stderr.contains("BUDGET") && empty.stderr.contains("No task yet"));
    assert!(!state(root).exists());
    let response = json!({"type":"response.completed", "response":{"status":"completed", "output":[bash("blocked", "true")]}});
    let run = invoke(
        root,
        &[
            "--name", "meter", "--mode", "ask", "--tokens", "10", "Explain",
        ],
        "",
        &[response],
        false,
    )
    .await?;
    assert!(
        run.stderr.contains("token usage unavailable"),
        "{}",
        run.stderr
    );
    let retry = invoke(
        root,
        &["--resume", "meter", "--tokens", "9999"],
        "",
        &[],
        false,
    )
    .await?;
    assert!(retry.stderr.contains("token usage unavailable"));
    invoke(root, &["--resume", "meter"], "", &[answer("ok")], true).await?;
    let before = fs::read(state(root))?;
    let view = invoke(
        root,
        &[
            "--resume",
            "meter",
            "--tokens",
            "9999",
            "--repairs",
            "0",
            "--task-seconds",
            "60",
            "--turns",
            "3",
        ],
        "/budget\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(view.stdout.is_empty());
    for part in [
        "BUDGET",
        "1276 tokens (partial)",
        "1 missing",
        "--tokens 9999",
        "--repairs 0",
        "--task-seconds 60",
        "--turns 3",
    ] {
        assert!(view.stderr.contains(part), "{part}: {}", view.stderr);
    }
    assert_eq!(fs::read(state(root))?, before);
    Ok(())
}

#[tokio::test]
async fn task_budget_time_and_legacy_counters_block_before_inference() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    invoke(
        root,
        &[
            "--name", "meter", "--mode", "ask", "--turns", "1", "Explain",
        ],
        "",
        &[bash("a", "true")],
        false,
    )
    .await?;
    let path = state(root);
    let mut saved: Value = serde_json::from_slice(&fs::read(&path)?)?;
    saved["metrics"]["task_ms"] = json!(1000);
    fs::write(&path, serde_json::to_vec(&saved)?)?;
    let stop = invoke(
        root,
        &["--resume", "meter", "--task-seconds", "1"],
        "",
        &[],
        false,
    )
    .await?;
    assert!(
        stop.stderr.contains("time budget exhausted"),
        "{}",
        stop.stderr
    );
    let obj = saved.as_object_mut().context("missing state")?;
    obj.remove("metrics");
    obj.remove("task_usage");
    fs::write(&path, serde_json::to_vec(&saved)?)?;
    for (flag, phrase) in [
        ("--tokens", "token usage unavailable"),
        ("--task-seconds", "duration unavailable"),
    ] {
        let stop = invoke(root, &["--resume", "meter", flag, "10"], "", &[], false).await?;
        assert!(stop.stderr.contains(phrase), "{}", stop.stderr);
    }
    let resumed = invoke(
        root,
        &["--resume", "meter", "-i"],
        "/budget\n/exit\n",
        &[answer("done")],
        true,
    )
    .await?;
    assert!(
        resumed.stderr.contains("usage unavailable")
            && resumed.stderr.contains("duration unavailable")
    );
    Ok(())
}

#[tokio::test]
async fn task_budget_repair_pause_withholds_answer_and_publication() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(
        host.join("test_case.py"),
        "import unittest, value\nclass Case(unittest.TestCase):\n def test_valid(self): self.assertEqual(value.n, 42)\n",
    )?;
    let file = host.join("value.py");
    fs::write(&file, "n=42\n")?;
    let first = invoke(
        root,
        &[
            "--mode",
            "auto",
            "--name",
            "meter",
            "--repairs",
            "0",
            "Edit value.py",
        ],
        "",
        &[bash("edit", "echo n=41 > value.py"), answer("premature")],
        false,
    )
    .await?;
    assert!(
        first.stderr.contains("repair budget exhausted") && first.stdout.is_empty(),
        "{}",
        first.stderr
    );
    let retry = invoke(
        root,
        &["--resume", "meter", "--repairs", "0"],
        "",
        &[],
        false,
    )
    .await?;
    assert!(retry.stderr.contains("repair budget exhausted"));
    assert_eq!(fs::read(&file)?, b"n=42\n");
    let done = invoke(
        root,
        &["--resume", "meter", "--repairs", "1", "--json"],
        "",
        &[bash("repair", "echo 'n = 42' > value.py"), answer("fixed")],
        true,
    )
    .await?;
    assert!(done.requests[0].to_string().contains("Repair the cause"));
    let result: Value = serde_json::from_str(&done.stdout)?;
    assert_eq!(result["answer"], "fixed");
    assert_eq!(result["verification"], "passed");
    assert_eq!(result["usage"]["reported"], 4);
    assert_eq!(fs::read(file)?, b"n = 42\n");
    Ok(())
}
