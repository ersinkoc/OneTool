use super::*;

// Unlike invoke(), keep the write end of stdin open, without sending even EOF.
// A prompt would block forever in a runner with a live but unattended pipe.
async fn hold_edit(root: &Path, jsonl: bool) -> Result<String> {
    let mut args = vec!["--name", "demo", "--non-interactive"];
    if jsonl {
        args.extend(["--mode", "edit", "--jsonl"]);
    }
    args.push("Edit note.txt");
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    let mut child = Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "acceptance::coding_workflow",
            "--nocapture",
            "--quiet",
        ])
        .env("ONETOOL_TEST_CLI", serde_json::to_string(&args)?)
        .env("ONETOOL_TEST_PORT", socket.local_addr()?.port().to_string())
        .env("ONETOOL_TEST_ACCOUNT", root.join(".onetool"))
        .current_dir(root.join("project Ω"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let input = child.stdin.take().context("missing stdin")?;
    let replies = [
        file_call(
            "edit",
            "apply_patch",
            json!({"path":"note.txt","old_text":"private-before","new_text":"private-after"}),
        ),
        answer("ready"),
    ];
    let output = timeout(Duration::from_secs(60), async {
        let (_, output) = tokio::try_join!(serve(socket, &replies, None), async {
            Ok::<_, anyhow::Error>(child.wait_with_output().await?)
        })?;
        Ok::<_, anyhow::Error>(output)
    })
    .await
    .context("unattended edit did not exit with stdin open")??;
    drop(input);
    let log = String::from_utf8(output.stderr)?;
    assert_eq!(output.status.code(), Some(3), "{log}");
    assert!(log.contains("user-action-required") && !log.contains("[y/N]"));
    let raw = String::from_utf8(output.stdout)?;
    let (_, stdout) = raw.split_once("--CLI--\n").context("missing CLI output")?;
    for private in ["private-before", "private-after", "private-unrelated"] {
        assert!(!log.contains(private) && !stdout.contains(private));
    }
    Ok(stdout.replace("\r\n", "\n"))
}

#[tokio::test]
async fn open_stdin_holds_edit_until_review_and_preserves_unrelated_changes() -> Result<()> {
    for jsonl in [false, true] {
        let tmp = fixture()?;
        let root = tmp.path();
        let note = root.join("project Ω/note.txt");
        let other = root.join("project Ω/other.txt");
        fs::write(&note, "private-before")?;
        fs::write(&other, "private-unrelated")?;
        let stdout = hold_edit(root, jsonl).await?;
        if jsonl {
            let events = stdout.lines().map(record).collect::<Result<Vec<_>, _>>()?;
            let [start, task, result, stop] = events.as_slice() else {
                anyhow::bail!("expected one held result and a terminal event")
            };
            assert_eq!(start["event"], "session.started");
            assert_eq!(task["event"], "task.started");
            assert_eq!(result["event"], "task.result");
            assert_eq!(result["result"]["publication"], "held");
            assert_eq!(result["result"]["answer"], "ready");
            assert_eq!(stop["event"], "session.failed");
        } else {
            assert_eq!(stdout, "ready\n");
        }
        assert_eq!(fs::read(&note)?, b"private-before");
        assert!(
            !root
                .join(".onetool/sessions/session-demo/publish-1.json")
                .exists()
        );
        fs::write(&other, "editor change")?;
        let approve = ["--resume", "demo", "--publish", "ask"];
        let applied = invoke(root, &approve, "yes\n/exit\n", &[], true).await?;
        let (preview, _) = applied.stderr.split_once("[y/N]").context("no approval")?;
        assert!(preview.contains("private-before") && preview.contains("private-after"));
        assert!(!preview.contains("other.txt") && !preview.contains("private-unrelated"));
        assert!(applied.stdout.is_empty());
        assert_eq!(fs::read(&note)?, b"private-after");
        assert_eq!(fs::read(&other)?, b"editor change");
        let restored = invoke(
            root,
            &["--resume", "demo"],
            "/restore 1 apply\nyes\n/exit\n",
            &[],
            true,
        )
        .await?;
        assert!(restored.stderr.contains("Restored checkpoint 1"));
        assert!(restored.stdout.is_empty());
        assert_eq!(fs::read(note)?, b"private-before");
        assert_eq!(fs::read(other)?, b"editor change");
    }
    Ok(())
}
