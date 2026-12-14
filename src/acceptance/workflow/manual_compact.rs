use super::*;

async fn history(root: &Path) -> Result<()> {
    let run = invoke(
        root,
        &["--name", "manual", "-i", "Read-only: explain the code"],
        "Decision: keep UTF-8\nRead-only: inspect note\n/exit\n",
        &[
            answer(&"older reply ".repeat(300)),
            answer("acknowledged"),
            file_call(
                "recent",
                "read_file",
                json!({"path":"note.txt","start_line":1,"end_line":1}),
            ),
            answer("latest reply"),
        ],
        true,
    )
    .await?;
    assert_eq!(run.requests.len(), 4);
    Ok(())
}

#[tokio::test]
async fn manual_compact_keeps_last_pair_evidence_and_session_accounting() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    fs::write(root.join("project Ω/note.txt"), "recent content")?;
    history(root).await?;
    let dir = root.join(".onetool/sessions/session-manual");
    let path = dir.join("state.json");
    let old: Value = serde_json::from_slice(&fs::read(&path)?)?;
    let run = invoke(
        root,
        &["--resume", "manual", "--context-kib", "64"],
        "/compact\n/context\n/last\n/compact\n/exit\n",
        &[answer("short notes")],
        true,
    )
    .await?;
    assert_eq!(run.stdout, "latest reply\n");
    let report = run
        .stderr
        .lines()
        .find(|line| line.contains("history-0.json"))
        .context("missing compact report")?;
    eprintln!("{report}");
    assert!(
        run.stderr.contains("COMPACT") && run.stderr.contains("Nothing to compact"),
        "{}",
        run.stderr
    );
    let request = &run.requests[0];
    assert!(request.get("tools").is_none());
    assert!(serde_json::to_vec(request)?.len() <= 65536);
    let transcript = request["input"][0]["content"]
        .as_str()
        .context("missing transcript")?;
    assert!(transcript.contains("older reply"));
    assert!(!transcript.contains("recent content") && !transcript.contains("latest reply"));
    let bytes = fs::read(&path)?;
    let saved: Value = serde_json::from_slice(&bytes)?;
    for key in [
        "completed",
        "task_usage",
        "plan",
        "project",
        "structured",
        "pending",
        "task_stats",
    ] {
        assert_eq!(saved[key], old[key], "{key}");
    }
    assert_eq!(saved["compactions"], 1);
    assert_eq!(saved["metrics"]["attempts"], 5);
    assert_eq!(saved["usage"]["reported"], 5);
    assert_eq!(
        saved["agent"]["base"]["input"][0],
        old["agent"]["base"]["input"][0]
    );
    assert_eq!(saved["agent"]["base"]["input"][1]["role"], "assistant");
    assert_eq!(saved["agent"]["seen"], old["agent"]["seen"]);
    let turns = old["agent"]["turns"].as_array().context("missing turns")?;
    assert_eq!(saved["agent"]["turns"], json!(&turns[turns.len() - 2..]));
    let archive: Value = serde_json::from_slice(&fs::read(dir.join("history-0.json"))?)?;
    assert_eq!(archive[1], old["agent"]["turns"]);
    let view = invoke(
        root,
        &["--resume", "manual"],
        "/last\n/context\n/compact\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert_eq!(view.stdout, "latest reply\n");
    assert!(view.stderr.contains("keep UTF-8") && view.stderr.contains("Nothing to compact"));
    assert_eq!(fs::read(&path)?, bytes);
    let follow = invoke(
        root,
        &["--resume", "manual", "Read-only: continue"],
        "",
        &[answer("done")],
        true,
    )
    .await?;
    let input = follow.requests[0]["input"].to_string();
    assert!(
        input.contains("short notes")
            && input.contains("keep UTF-8")
            && input.contains("recent content")
    );
    assert!(!input.contains("older reply"));
    Ok(())
}

#[tokio::test]
async fn manual_compact_rejects_bad_summaries_and_allows_retry() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    history(root).await?;
    let dir = root.join(".onetool/sessions/session-manual");
    let path = dir.join("state.json");
    let before = fs::read(&path)?;
    for bad in [
        bash("invalid", "touch unexpected.txt"),
        answer(" "),
        answer(&"x".repeat(6000)),
    ] {
        let failed = invoke(
            root,
            &["--resume", "manual"],
            "/compact\n/last\n/exit\n",
            &[bad],
            true,
        )
        .await?;
        assert_eq!(failed.stdout, "latest reply\n");
        assert!(
            failed.stderr.contains("checkpoint retained"),
            "{}",
            failed.stderr
        );
        assert!(!failed.stderr.contains("Bash: passed"));
        assert_eq!(fs::read(&path)?, before);
        assert!(!dir.join("history-0.json").exists());
    }
    let retry = invoke(
        root,
        &["--resume", "manual"],
        "/compact\n/exit\n",
        &[answer("short")],
        true,
    )
    .await?;
    assert!(retry.stdout.is_empty());
    assert!(dir.join("history-0.json").exists());
    Ok(())
}

#[tokio::test]
async fn manual_compact_empty_session_is_local() -> Result<()> {
    let tmp = fixture()?;
    let run = invoke(
        tmp.path(),
        &["--name", "blank"],
        "/compact\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(run.stderr.contains("No task yet."), "{}", run.stderr);
    assert!(
        !tmp.path()
            .join(".onetool/sessions/session-blank/state.json")
            .exists()
    );
    Ok(())
}
