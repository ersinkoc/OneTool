use super::*;

#[test]
fn exit_contract_session_flags() {
    for flag in ["--json", "--jsonl", "--quiet"] {
        assert!(Cli::try_parse_from(["onetool", "--non-interactive", flag, "Explain"]).is_ok());
    }
    for args in [
        vec!["onetool", "--non-interactive", "-i"],
        vec!["onetool", "run", "--non-interactive", "Explain"],
    ] {
        let error = Cli::try_parse_from(args).err().expect("invalid flags");
        assert_eq!(error.exit_code(), 2);
    }
}

#[tokio::test]
async fn exit_contract_no_work_never_reads_stdin() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let arg = ["--name", "empty", "--non-interactive"];
    let idle = invoke(root, &arg, "/exit\n", &[], false).await?;
    assert_eq!(idle.code, 1);
    assert!(idle.stdout.is_empty() && idle.stderr.contains("no pending task"));
    assert!(!root.join(".onetool/sessions/session-empty").exists());
    let ok = invoke(
        root,
        &[
            "--non-interactive",
            "--name",
            "empty",
            "--publish",
            "ask",
            "Explain",
        ],
        "/exit\n",
        &[answer("ok")],
        true,
    )
    .await?;
    assert_eq!(ok.code, 0);
    assert_eq!(ok.stdout, "ok\n");
    let idle = invoke(
        root,
        &["--resume", "empty", "--non-interactive"],
        "/last\n",
        &[],
        false,
    )
    .await?;
    assert_eq!(idle.code, 1);
    assert!(idle.stdout.is_empty() && !idle.stderr.contains("onetool["));
    Ok(())
}

#[tokio::test]
async fn exit_contract_approval_stops_queue_and_rechecks_on_resume() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let file = root.join("project Ω/note.txt");
    fs::write(&file, "before")?;
    fs::write(
        root.join("queue.md"),
        "Edit note.txt\n---\nExplain the change",
    )?;
    let first = invoke(
        root,
        &[
            "session",
            "gate",
            "--mode",
            "edit",
            "--non-interactive",
            "--jsonl",
            "--file",
            "../queue.md",
        ],
        "yes\n",
        &[bash("write", "printf after > note.txt"), answer("one")],
        false,
    )
    .await?;
    assert_eq!(first.code, 3, "{}", first.stderr);
    assert!(first.stderr.contains("user-action-required") && !first.stderr.contains("[y/N]"));
    let rows = first
        .stdout
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(
        rows.iter()
            .map(|r| r["event"].as_str().unwrap_or_default())
            .collect::<Vec<_>>(),
        [
            "session.started",
            "task.started",
            "task.result",
            "session.failed"
        ]
    );
    assert_eq!(rows[2]["result"]["answer"], "one");
    assert_eq!(rows[2]["result"]["publication"], "held");
    assert_eq!(fs::read(&file)?, b"before");
    let state = root.join(".onetool/sessions/session-gate/state.json");
    let saved = fs::read(&state)?;
    for extra in [
        vec![],
        vec!["--publish", "ask"],
        vec!["--publish", "ask", "--jsonl"],
    ] {
        let mut args = vec!["--non-interactive", "--resume", "gate"];
        args.extend(extra);
        let retry = invoke(root, &args, "yes\n", &[], false).await?;
        assert_eq!(retry.code, 3, "{}", retry.stderr);
        assert!(retry.stdout.is_empty() && !retry.stderr.contains("[y/N]"));
        assert_eq!(fs::read(&state)?, saved);
        assert_eq!(fs::read(&file)?, b"before");
    }
    let blocked = invoke(
        root,
        &[
            "--non-interactive",
            "--resume",
            "gate",
            "--publish",
            "always",
        ],
        "",
        &[],
        false,
    )
    .await?;
    assert_eq!(blocked.code, 1);
    assert!(blocked.stderr.contains("--mode edit requires"));
    assert_eq!(fs::read(&state)?, saved);
    let approve = ["--resume", "gate", "--publish", "ask"];
    fs::write(&file, "editor")?;
    let conflict = invoke(root, &approve, "yes\n", &[], false).await?;
    assert_eq!(conflict.code, 1);
    assert!(conflict.stderr.contains("sync paused"));
    assert_eq!(fs::read(&file)?, b"editor");
    fs::write(&file, "before")?;
    let resumed = invoke(root, &approve, "yes\n", &[answer("two")], true).await?;
    assert_eq!(resumed.code, 0);
    assert!(resumed.stderr.contains("[y/N]"));
    assert_eq!(resumed.stdout, "two\n");
    assert_eq!(fs::read(file)?, b"after");
    Ok(())
}

#[tokio::test]
async fn exit_contract_text_and_json_replay_only_undelivered_answers() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let run = invoke(
        root,
        &[
            "--non-interactive",
            "--name",
            "hold",
            "--publish",
            "ask",
            "Edit note.txt",
        ],
        "yes\n",
        &[bash("edit", "echo test > note.txt"), answer("saved")],
        false,
    )
    .await?;
    assert_eq!(run.code, 3);
    assert_eq!(run.stdout, "saved\n");
    assert!(!run.stderr.contains("[y/N]"));
    let state = root.join(".onetool/sessions/session-hold/state.json");
    // Simulate loss of the acknowledgement after flushing stdout.
    let mut pending: Value = serde_json::from_slice(&fs::read(&state)?)?;
    pending["answer_pending"] = json!(true);
    for extra in [vec![], vec!["--publish", "ask"]] {
        fs::write(&state, serde_json::to_vec(&pending)?)?;
        let mut args = vec!["--resume", "hold", "--non-interactive", "--json"];
        args.extend(extra);
        let replay = invoke(root, &args, "yes\n", &[], false).await?;
        assert_eq!(replay.code, 3);
        assert!(!replay.stderr.contains("[y/N]"));
        let row: Value = serde_json::from_str(&replay.stdout)?;
        assert_eq!(row["publication"], "held");
        assert_eq!(row["task"], 1);
        assert_eq!(row["answer"], "saved");
        let retry = invoke(root, &args, "yes\n", &[], false).await?;
        assert_eq!(retry.code, 3);
        assert!(retry.stdout.is_empty());
        assert!(!root.join("project Ω/note.txt").exists());
    }
    Ok(())
}

#[tokio::test]
async fn exit_contract_policy_only_recovery_needs_no_chat() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let file = root.join("project Ω/note.txt");
    invoke(
        root,
        &["--name", "saved", "--publish", "ask", "Edit note.txt"],
        "no\n",
        &[bash("create", "echo saved > note.txt"), answer("done")],
        true,
    )
    .await?;
    let base = ["--resume", "saved", "--non-interactive", "--publish"];
    let mut args = base.to_vec();
    args.extend(["always", "--json"]);
    let invalid = invoke(root, &args, "", &[], false).await?;
    assert_eq!(invalid.code, 1);
    assert!(!file.exists());
    for policy in ["never", "always"] {
        let mut args = base.to_vec();
        args.push(policy);
        let resumed = invoke(root, &args, "/last\n", &[], true).await?;
        assert_eq!(resumed.code, 0);
        assert!(resumed.stdout.is_empty() && !resumed.stderr.contains("onetool["));
        assert_eq!(file.exists(), policy == "always");
    }
    assert_eq!(fs::read(file)?, b"saved\n");
    Ok(())
}

#[tokio::test]
async fn exit_contract_failed_checks_do_not_mean_failed_delivery() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    fs::write(
        root.join("project Ω/test_case.py"),
        "import unittest\nclass Case(unittest.TestCase):\n def test_valid(self): self.fail('existing')\n",
    )?;
    let run = invoke(
        root,
        &[
            "--non-interactive",
            "--json",
            "--publish",
            "verified",
            "Refactor note.txt",
        ],
        "",
        &[bash("edit", "echo new > note.txt"), answer("done")],
        true,
    )
    .await?;
    assert_eq!(run.code, 0);
    let row: Value = serde_json::from_str(&run.stdout)?;
    assert_eq!(row["verification"], "failed");
    assert_eq!(row["publication"], "held");
    assert!(!root.join("project Ω/note.txt").exists());
    Ok(())
}

#[tokio::test]
async fn exit_contract_unavailable_docker_preserves_checkpoint() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    // Only the child sees an intentionally absent Docker context. Keep stdin
    // open to prove the process can terminate without EOF.
    let mut child = Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "acceptance::coding_workflow",
            "--nocapture",
            "--quiet",
        ])
        .env(
            "ONETOOL_TEST_CLI",
            json!([
                "--name",
                "offline",
                "--non-interactive",
                "--isolated",
                "Edit a"
            ])
            .to_string(),
        )
        .env("ONETOOL_TEST_PORT", socket.local_addr()?.port().to_string())
        .env("ONETOOL_TEST_ACCOUNT", root.join(".onetool"))
        .env("DOCKER_CONFIG", root.join("docker-config"))
        .env("DOCKER_CONTEXT", "missing-test-context")
        .current_dir(root.join("project Ω"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let _input = child.stdin.take().context("missing stdin")?;
    let replies = [bash("write", "echo x > a")];
    let output = timeout(Duration::from_secs(40), async {
        serve(socket, &replies, None).await?;
        Ok::<_, anyhow::Error>(child.wait_with_output().await?)
    })
    .await??;
    assert_eq!(output.status.code(), Some(1));
    let error = String::from_utf8(output.stderr)?;
    assert!(
        error.contains("sandbox step failed") && error.contains("--resume offline"),
        "{error}"
    );
    assert!(
        root.join(".onetool/sessions/session-offline/state.json")
            .exists()
    );
    Ok(())
}
