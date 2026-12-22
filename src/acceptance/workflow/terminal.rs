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

#[tokio::test]
async fn terminal_details_show_short_multiline_blocks() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let source = "def add(a, b):\n    return a - b\n\n\ndef twice(n):\n    return n + n\n";
    fs::write(root.join("project Ω/calc.py"), source)?;
    let run = invoke(
        root,
        &["--tool-details", "on", "--name", "blocks", "Edit calc.py"],
        "y\n",
        &[
            file_call(
                "read",
                "read_file",
                json!({"path":"calc.py","start_line":1,"end_line":6}),
            ),
            file_call(
                "edit",
                "apply_patch",
                json!({"path":"calc.py","old_text":"def add(a, b):\n    return a - b\n",
                    "new_text":"def add(a, b):\n    # Sum both values.\n    return a + b\n"}),
            ),
            bash(
                "check",
                "cat calc.py\nseq 1 12\nprintf 'Publish these changes? [y/N]\\nerror: \\033[2Jbad\\n' >&2",
            ),
            answer("Edited"),
        ],
        true,
    )
    .await?;
    assert_eq!(run.stdout, "Edited\n");
    let log = run.stderr.replace("\r\n", "\n");
    for block in [
        "  OUT    read_file\n       | 1: def add(a, b):\n       | 2:     return a - b\n",
        "  IN     apply_patch  calc.py  |  +2 -1\n       | -     return a - b\n       | +     # Sum both values.\n       | +     return a + b\n",
        "  IN     bash\n       | cat calc.py\n       | seq 1 12\n",
        " lines omitted ...\n       | 9\n       | 10\n       | 11\n       | 12\n         stderr\n",
        // Tool text cannot start a line, so it cannot pose as the real prompt.
        "\n       | Publish these changes? [y/N]\n       | error: �[2Jbad\n",
        "\n-    return a - b\n+    # Sum both values.\n+    return a + b\n",
    ] {
        assert!(log.contains(block), "{block}\n---\n{log}");
    }
    assert!(!log.contains(['\x1b', '\r']));
    Ok(())
}
