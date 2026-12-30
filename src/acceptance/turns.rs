use super::*;

pub(super) fn fixture() -> Result<tempfile::TempDir> {
    let tmp = tempfile::tempdir()?;
    fs::create_dir(tmp.path().join("project Ω"))?;
    let account = tmp.path().join(".onetool");
    fs::create_dir(&account)?;
    fs::write(account.join("session.json"), json!({"host":"demo","client":"fixture","subject":"demo",
        "grant":{"access":"local-only","refresh":"local-only","scope":"chatgpt.tokens.use.direct","expires":u64::MAX}}).to_string())?;
    Ok(tmp)
}

#[tokio::test]
async fn concurrent_sessions_share_account_not_checkpoints() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    let mut first = Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "acceptance::coding_workflow",
            "--nocapture",
            "--quiet",
        ])
        .env(
            "ONETOOL_TEST_CLI",
            json!(["--name", "first", "-i", "first task"]).to_string(),
        )
        .env("ONETOOL_TEST_PORT", socket.local_addr()?.port().to_string())
        .env("ONETOOL_TEST_ACCOUNT", root.join(".onetool"))
        .current_dir(root.join("project Ω"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let mut stderr = BufReader::new(first.stderr.take().context("missing stderr")?);
    timeout(Duration::from_secs(30), async {
        serve(socket, &[answer("first answer")], None).await?;
        let mut log = Vec::new();
        while !log.ends_with(b"onetool[first]> ") {
            ensure!(
                stderr.read_until(b' ', &mut log).await? != 0,
                "first exited before prompt"
            );
        }
        let saved = root.join(".onetool/sessions/session-first/state.json");
        let before = fs::read(&saved)?;
        let second = invoke(
            root,
            &["--name", "second", "-i", "another task"],
            "/resume first\n/last\n/exit\n",
            &[answer("second answer")],
            false,
        )
        .await?;
        let busy = "RESUME blocked: session first is already active";
        assert!(second.stderr.contains(busy), "{}", second.stderr);
        // The piped /last was meant for the other session.
        assert_eq!(second.stdout.matches("second answer").count(), 1);
        for args in [["--resume", "first"], ["--name", "first"]] {
            let denied = invoke(root, &args, "", &[], false).await?;
            assert!(denied.stderr.contains("session first is already active"));
        }
        assert_eq!(fs::read(&saved)?, before);
        first
            .stdin
            .as_mut()
            .context("missing stdin")?
            .write_all(b"/resume second\n/last\n/exit\n")
            .await?;
        let output = first.wait_with_output().await?;
        ensure!(output.status.success(), "first failed");
        assert!(String::from_utf8(output.stdout)?.contains("second answer"));
        let reopened = invoke(root, &["--resume", "first"], "/last\n/exit\n", &[], true).await?;
        assert!(reopened.stdout.contains("first answer"));
        Ok::<_, anyhow::Error>(())
    })
    .await??;
    Ok(())
}

// Measure only the starting project, never the isolated account or test logs.
// All timing/v1 fixtures start flat, including any host-only ignore file.
pub(super) fn scenario(root: &Path, task: &str) -> Result<()> {
    let mut files = 0;
    let mut bytes = 0;
    for entry in fs::read_dir(root.join("project Ω"))? {
        let meta = entry?.metadata()?;
        ensure!(meta.is_file(), "expected a flat timing fixture");
        files += 1;
        bytes += meta.len();
    }
    let data = json!({
        "fixture": "timing/v1", "task": task, "image": crate::shell::DEV_IMAGE,
        "project_files": files, "project_bytes": bytes,
    });
    eprintln!("TIMING {data}");
    Ok(())
}

#[tokio::test]
async fn default_reaches_answer_after_96_completed_exchanges() -> Result<()> {
    let tmp = fixture()?;
    // Distinct paths avoid loop detection; missing files have a fast, deterministic reply.
    let mut replies: Vec<_> = (1..=96)
        .map(|i| {
            file_call(
                &format!("read{i}"),
                "read_file",
                json!({"path":format!("file{i}.rs"),"start_line":1,"end_line":1}),
            )
        })
        .collect();
    replies.push(answer("Done"));
    scenario(tmp.path(), "long")?;
    let started = std::time::Instant::now();
    let run = invoke(
        tmp.path(),
        &["--isolated", "--name", "long", "Check files"],
        "",
        &replies,
        true,
    )
    .await?;
    let elapsed = started.elapsed();
    let checkpoint = tmp.path().join(".onetool/sessions/session-long/state.json");
    let bytes = fs::metadata(checkpoint)?.len();
    assert_eq!(run.requests.len(), 97);
    assert!(run.stderr.contains("TOTAL    123772 tokens"));
    eprintln!(
        "Long task: {} model requests, {bytes} B final checkpoint, {elapsed:.3?} elapsed",
        run.requests.len()
    );
    assert_eq!(run.stdout, "Done\n");
    assert!(run.stderr.contains("Turn 97 | model: running"));
    assert!(!run.stderr.contains("/96") && !run.stderr.contains("file96.rs"));
    assert_eq!(run.stderr.matches("Checkpoint saved").count(), 96);
    assert_eq!(run.last()?["call_id"], "read96");
    Ok(())
}

#[tokio::test]
async fn capped_turns_resume_with_local_tool_history() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let first = invoke(
        root,
        &["session", "details", "--isolated", "--turns", "1", "Edit"],
        "",
        &[bash(
            "create",
            "echo original > demo.txt && echo private-marker",
        )],
        false,
    )
    .await?;
    assert!(first.stderr.contains("Turn 1/1 | model") && first.stderr.contains("turn budget"));
    assert!(!first.stderr.contains("private-marker"));
    let next = invoke(
        root,
        &["--resume", "details", "--tool-details", "on"],
        "",
        &[
            file_call("find", "search", json!({"query":"original"})),
            file_call(
                "inspect",
                "read_file",
                json!({"path":"demo.txt","start_line":1,"end_line":1}),
            ),
            file_call(
                "edit",
                "apply_patch",
                json!({"path":"demo.txt","old_text":"original","new_text":"updated"}),
            ),
            bash("check", r"cat demo.txt && printf '\033[2Jwarning\n' >&2"),
            answer("Edited"),
        ],
        true,
    )
    .await?;
    assert_eq!(next.stdout, "Edited\n");
    for detail in [
        "Turn 2 | model",
        "search",
        "original",
        "demo.txt:1:original",
        "demo.txt:1-1",
        "1: original",
        "| - original\n       | + updated\n",
        "Applied one replacement",
        "cat demo.txt",
        "updated",
        "stdout: updated",
        "stderr: �[2Jwarning",
        "Turn 6 | model",
    ] {
        assert!(next.stderr.contains(detail), "{detail}: {}", next.stderr);
    }
    assert!(!next.stderr.contains(['\x1b', '\r']) && !next.stderr.contains("private-marker"));
    let state = root.join(".onetool/sessions/session-details/state.json");
    let before = fs::read(&state)?;
    let view = invoke(
        root,
        &["--resume", "details"],
        "/history\n/history 1\n/history 2\n/history 5\n/history 0\n/history 6\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(view.stdout.is_empty() && view.requests.is_empty());
    assert!(
        view.stderr.contains("/history 2  |  apply_patch")
            && view.stderr.contains("original -> updated")
    );
    assert!(
        view.stderr.contains("Applied one replacement")
            && view.stderr.contains("No such saved exchange")
    );
    assert!(view.stderr.contains("echo original") && view.stderr.contains("private-marker"));
    assert!(view.stderr.contains("usage: /history") && !view.stderr.contains('\x1b'));
    assert!(fs::read(state)? == before);
    Ok(())
}
