use super::*;

#[test]
fn export_result_requires_resume_and_excludes_execution() {
    for format in ["json", "markdown"] {
        assert!(
            Cli::try_parse_from(["onetool", "--resume", "demo", "--export-result", format]).is_ok()
        );
        assert!(
            Cli::try_parse_from([
                "onetool",
                "session",
                "demo",
                "--resume",
                "--export-result",
                format
            ])
            .is_ok()
        );
        assert!(Cli::try_parse_from(["onetool", "--export-result", format]).is_err());
        assert!(
            Cli::try_parse_from(["onetool", "session", "demo", "--export-result", format]).is_err()
        );
    }
    assert!(
        Cli::try_parse_from(["onetool", "--resume", "demo", "--export-result", "html"]).is_err()
    );
    for extra in [
        vec!["Edit"],
        vec!["--file", "tasks.md"],
        vec!["--publish", "always"],
        vec!["--mode", "auto"],
        vec!["-i"],
        vec!["--json"],
        vec!["--jsonl"],
        vec!["--export", "copy"],
    ] {
        let mut args = vec!["onetool", "--resume", "demo", "--export-result", "json"];
        args.extend(extra);
        assert!(Cli::try_parse_from(&args).is_err(), "{args:?}");
    }
}

async fn export(root: &Path, format: &str, success: bool) -> Result<String> {
    let run = invoke(
        root,
        &["--resume", "demo", "--export-result", format],
        "yes\n",
        &[],
        success,
    )
    .await?;
    assert!(run.requests.is_empty() && !run.stderr.contains("[y/N]"));
    if !success {
        assert!(run.stdout.is_empty());
        assert_eq!(run.code, 1);
    }
    Ok(run.stdout)
}

#[tokio::test]
async fn export_result_matches_live_checks_and_uses_saved_snapshot() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(
        host.join("test_case.py"),
        "import unittest\nclass Case(unittest.TestCase):\n def test_valid(self): self.assertTrue(True)\n",
    )?;
    let text = "Done Ω\n```\n# Not a heading\n<img src='example'>";
    let live = invoke(
        root,
        &[
            "--name",
            "demo",
            "--json",
            "--publish",
            "verified",
            "Edit note.txt",
        ],
        "",
        &[
            bash("edit", "echo private-tool-text > note.txt"),
            answer(text),
        ],
        true,
    )
    .await?;
    let state = root.join(".onetool/sessions/session-demo/state.json");
    let before = fs::read(&state)?;
    fs::write(host.join("note.txt"), "later edit")?;
    fs::remove_file(root.join(".onetool/session.json"))?;
    let json = export(root, "json", true).await?;
    assert_eq!(json, live.stdout);
    let result = record(json.trim_end())?;
    let md = export(root, "markdown", true).await?;
    for expected in [
        result["snapshot"].as_str().context("missing snapshot")?,
        "Verification: passed",
        "Publication: sync complete",
        "| Unittest | passed | 1 | 0 | 0 |",
        "1 added, 0 modified, 0 removed",
        "2468 input, 84 output",
        "1024 cached, unknown reasoning",
        "2 reported, 0 missing",
        "    Done Ω\n    ```\n    # Not a heading\n    <img",
    ] {
        assert!(md.contains(expected), "{expected} missing from {md}");
    }
    assert!(!md.contains("private-tool-text") && !json.contains("private-tool-text"));
    assert_eq!(fs::read(state)?, before);
    assert_eq!(fs::read(host.join("note.txt"))?, b"later edit");
    Ok(())
}

#[tokio::test]
async fn export_result_leaves_held_queue_and_delivery_untouched() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    fs::write(root.join("tasks.md"), "Edit a\n---\nExplain")?;
    let live = invoke(
        root,
        &[
            "--name",
            "demo",
            "--non-interactive",
            "--mode",
            "edit",
            "--jsonl",
            "--file",
            "../tasks.md",
        ],
        "",
        &[bash("write", "echo new > a"), answer("ready")],
        false,
    )
    .await?;
    assert_eq!(live.code, 3);
    let rows = events(
        &live,
        &[
            "session.started",
            "task.started",
            "task.result",
            "session.failed",
        ],
    )?;
    let state = root.join(".onetool/sessions/session-demo/state.json");
    let before = fs::read(&state)?;
    assert_eq!(
        record(export(root, "json", true).await?.trim_end())?,
        rows[2]["result"]
    );
    assert!(
        export(root, "markdown", true)
            .await?
            .contains("Publication: held")
    );
    assert_eq!(fs::read(&state)?, before);
    assert!(!root.join("project Ω/a").exists());
    let mut pending: Value = serde_json::from_slice(&before)?;
    pending["answer_pending"] = json!(true);
    let bytes = serde_json::to_vec(&pending)?;
    fs::write(&state, &bytes)?;
    export(root, "json", false).await?;
    assert_eq!(fs::read(state)?, bytes);
    Ok(())
}

#[tokio::test]
async fn export_result_distinguishes_zero_missing_and_legacy_usage() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    for (index, usage) in [json!({"input_tokens":0,"output_tokens":0}), Value::Null]
        .into_iter()
        .enumerate()
    {
        let reply = json!({"type":"response.completed","response":{"status":"completed","output":[answer("done")],"usage":usage}});
        let flags = if index == 0 {
            vec!["--name", "demo", "--isolated"]
        } else {
            vec!["--resume", "demo"]
        };
        let mut args = flags;
        args.extend(["--json", "Explain"]);
        let live = invoke(root, &args, "", &[reply], true).await?;
        let json = export(root, "json", true).await?;
        assert_eq!(json, live.stdout);
        assert_eq!(record(json.trim_end())?["task"], index + 1);
        let md = export(root, "markdown", true).await?;
        assert!(md.contains(if index == 0 {
            "0 input, 0 output"
        } else {
            "unknown input, unknown output"
        }));
    }
    let state = root.join(".onetool/sessions/session-demo/state.json");
    let mut saved: Value = serde_json::from_slice(&fs::read(&state)?)?;
    saved
        .as_object_mut()
        .context("checkpoint")?
        .remove("task_usage");
    fs::write(state, serde_json::to_vec(&saved)?)?;
    assert_eq!(
        record(export(root, "json", true).await?.trim_end())?["usage"],
        Value::Null
    );
    assert!(
        export(root, "markdown", true)
            .await?
            .contains("Usage: unavailable")
    );
    Ok(())
}

#[tokio::test]
async fn export_result_never_resumes_interrupted_work() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    invoke(
        root,
        &["--name", "demo", "--mode", "ask", "Explain"],
        "",
        &[answer("old")],
        true,
    )
    .await?;
    invoke(
        root,
        &["--resume", "demo", "--turns", "1", "Explain again"],
        "",
        &[bash("blocked", "echo no")],
        false,
    )
    .await?;
    let state = root.join(".onetool/sessions/session-demo/state.json");
    let bytes = fs::read(&state)?;
    export(root, "json", false).await?;
    export(root, "markdown", false).await?;
    assert_eq!(fs::read(state)?, bytes);
    Ok(())
}
