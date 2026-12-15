use super::*;

#[test]
fn terminal_flags_are_exclusive_and_session_only() {
    for flag in ["--quiet", "--verbose"] {
        assert!(Cli::try_parse_from(["onetool", flag, "Explain"]).is_ok());
        assert!(Cli::try_parse_from(["onetool", "session", "demo", flag]).is_ok());
        assert!(Cli::try_parse_from(["onetool", "run", flag, "Explain"]).is_err());
    }
    assert!(Cli::try_parse_from(["onetool", "--quiet", "--verbose"]).is_err());
}

#[tokio::test]
async fn terminal_quiet_keeps_approval_and_keyboard_commands() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let run = invoke(
        root,
        &["--quiet", "--mode", "edit", "-i", "Edit note.txt"],
        "\r\n/help\r\n/status\r\n/diff\r\n/exit\r\n",
        &[bash("write", "echo new > note.txt"), answer("done")],
        true,
    )
    .await?;
    assert_eq!(run.stdout, "done\n");
    let log = &run.stderr;
    let (progress, commands) = log.split_once("[y/N]").context("missing approval")?;
    assert!(progress.contains("note.txt"));
    assert!(commands.contains("Publication held") && commands.contains("publication: held"));
    assert!(commands.contains("/sessions") && commands.contains("note.txt"));
    assert!(!root.join("project Ω/note.txt").exists());
    for text in [
        "Turn 1",
        "Checkpoint saved",
        "TOKENS",
        "PROMPT   ",
        "PLAN     ",
        "\x1b",
    ] {
        assert!(!log.contains(text), "{log}");
    }
    Ok(())
}

#[tokio::test]
async fn terminal_verbose_pipes_keep_previews_private_and_resume_normally() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let run = invoke(
        root,
        &[
            "session",
            "details",
            "--verbose",
            "--json",
            "--isolated",
            "Edit a file",
        ],
        "",
        &[bash("edit", "echo private-marker > a"), answer("ready")],
        true,
    )
    .await?;
    let result: Value = serde_json::from_str(&run.stdout)?;
    assert_eq!(result["answer"], "ready");
    assert!(run.stderr.contains("Turn 1 | model: running"));
    assert!(run.stderr.contains("REQUEST  ") && run.stderr.contains("bytes"));
    assert!(!run.stderr.contains("private-marker"));
    assert!(!run.stderr.replace("\r\n", "\n").contains(['\r', '\x1b']));
    let normal = invoke(
        root,
        &["--resume", "details", "Explain"],
        "",
        &[answer("ok")],
        true,
    )
    .await?;
    assert_eq!(normal.stdout, "ok\n");
    assert!(normal.stderr.contains("PROMPT   ") && !normal.stderr.contains("REQUEST  "));
    Ok(())
}

#[tokio::test]
async fn terminal_quiet_keeps_pause_and_error_off_jsonl() -> Result<()> {
    let tmp = fixture()?;
    let run = invoke(
        tmp.path(),
        &[
            "--name", "pause", "--quiet", "--jsonl", "--turns", "1", "--mode", "ask", "Explain",
        ],
        "",
        &[bash("blocked", "echo denied")],
        false,
    )
    .await?;
    let events = run
        .stdout
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(
        events.last().context("missing events")?["event"],
        "session.failed"
    );
    assert!(run.stderr.contains("turn budget exhausted"));
    assert!(run.stderr.contains("--resume pause") && run.stderr.contains("Bash: rejected"));
    assert!(!run.stderr.contains("model: running"));
    Ok(())
}
