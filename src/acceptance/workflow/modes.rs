use super::*;

#[tokio::test]
async fn working_mode_isolated_edit_and_auto() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let file = root.join("project Ω/note.txt");
    fs::write(&file, "host")?;
    let replies = [bash("create", "printf new > note.txt"), answer("done")];
    let isolated = invoke(
        root,
        &[
            "session",
            "trial",
            "--mode",
            "edit",
            "--isolated",
            "Edit note.txt",
        ],
        "",
        &replies,
        true,
    )
    .await?;
    assert!(!isolated.stderr.contains("[y/N]"));
    let reopened = invoke(root, &["--resume", "trial"], "/status\n/exit\n", &[], true).await?;
    assert!(reopened.requests.is_empty() && !reopened.stderr.contains("[y/N]"));
    assert_eq!(fs::read(&file)?, b"host");
    invoke(
        root,
        &["--resume", "trial", "--export", "../copy"],
        "",
        &[],
        true,
    )
    .await?;
    assert_eq!(fs::read(root.join("copy/note.txt"))?, b"new");
    let auto = invoke(
        root,
        &["--name", "normal", "--mode", "auto", "Edit note.txt"],
        "",
        &replies,
        true,
    )
    .await?;
    assert_eq!(auto.requests.len(), isolated.requests.len());
    assert_eq!(fs::read(&file)?, b"new");
    let state: Value = serde_json::from_slice(&fs::read(
        root.join(".onetool/sessions/session-normal/state.json"),
    )?)?;
    assert_eq!(state["version"], 1);
    assert!(state.get("mode").is_none());
    let switch = invoke(root, &["--mode", "review"], "/resume normal\n", &[], false).await?;
    assert!(switch.stderr.contains("RESUME blocked: different --mode"));
    // Nor may the next piped line become a task of the session that is open.
    for name in ["normal", "missing"] {
        let input = format!("/resume {name}\nEdit note.txt\n");
        let args = ["--name", "other", "--mode", "review"];
        let stopped = invoke(root, &args, &input, &[], false).await?;
        assert!(
            stopped.stderr.contains("RESUME blocked"),
            "{}",
            stopped.stderr
        );
        assert!(stopped.requests.is_empty(), "{name}");
    }
    Ok(())
}

#[tokio::test]
async fn working_mode_edit_resumes_partial_journal_only_after_approval() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    let dir = root.join(".onetool/sessions/session-demo");
    fs::write(host.join("a"), "old")?;
    fs::write(host.join("z"), "old")?;
    invoke(
        root,
        &["--name", "demo", "--mode", "edit", "Edit files"],
        "no\n",
        &[
            bash("edit", "printf new > a; printf new > z"),
            answer("done"),
        ],
        true,
    )
    .await?;
    let state = fs::read(dir.join("state.json"))?;
    let args = ["--resume", "demo", "--publish", "ask"];
    invoke(root, &args, "yes\n/exit\n", &[], true).await?;
    let journal = dir.join("publish-1.json");
    let mut progress: Value = serde_json::from_slice(&fs::read(&journal)?)?;
    assert_eq!(progress["completed"], 2);
    // Reconstruct cancellation after the first installation using the real journal and backup.
    let backup = fs::read(dir.join("before-1.json"))?;
    progress["completed"] = json!(1);
    fs::write(&journal, serde_json::to_vec(&progress)?)?;
    fs::write(dir.join("state.json"), state)?;
    fs::write(host.join("z"), "old")?;
    let held = invoke(root, &args, "\n/exit\n", &[], true).await?;
    assert!(held.stderr.contains("[y/N]"));
    assert_eq!(fs::read(host.join("a"))?, b"new");
    assert_eq!(fs::read(host.join("z"))?, b"old");
    let retry = invoke(root, &args, "yes\n/exit\n", &[], true).await?;
    assert!(retry.stderr.contains("[y/N]") && retry.stdout.is_empty() && retry.requests.is_empty());
    assert_eq!(fs::read(host.join("z"))?, b"new");
    assert_eq!(fs::read(dir.join("before-1.json"))?, backup);
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(journal)?)?["completed"],
        2
    );
    Ok(())
}

#[tokio::test]
async fn publish_policy_verified_rechecks_snapshot_and_host() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    let dir = root.join(".onetool/sessions/session-gate");
    let file = host.join("note.txt");
    fs::write(&file, "old")?;
    fs::write(
        host.join("test_case.py"),
        "import unittest\nclass Case(unittest.TestCase):\n def test_valid(self): self.assertTrue(True)\n",
    )?;
    invoke(
        root,
        &["--name", "gate", "--publish", "never", "Edit note.txt"],
        "",
        &[bash("edit", "printf changed > note.txt"), answer("done")],
        true,
    )
    .await?;
    let path = dir.join("state.json");
    let saved = fs::read(&path)?;
    let args = ["--resume", "gate", "--publish", "verified"];
    let mut state: Value = serde_json::from_slice(&saved)?;
    assert_eq!(state["plan"]["checks"][0]["outcome"], "passed");
    for stale in [true, false] {
        if stale {
            state["plan"]["checks"][0]["snapshot"] = json!("stale");
        } else {
            state["plan"]["checks"] = json!([]);
        }
        fs::write(&path, serde_json::to_vec(&state)?)?;
        let held = invoke(root, &args, "/exit\n", &[], true).await?;
        assert!(held.stderr.contains("Publication held"));
        assert_eq!(fs::read(&file)?, b"old");
    }
    fs::write(&path, saved)?;
    fs::write(&file, "editor")?;
    let blocked = invoke(root, &args, "", &[], false).await?;
    assert!(blocked.stderr.contains("sync paused"));
    assert_eq!(fs::read(file)?, b"editor");
    assert!(!dir.join("publish-1.json").exists());
    Ok(())
}

#[test]
fn working_mode_cli() {
    for mode in ["auto", "ask", "plan", "review", "edit"] {
        assert!(Cli::try_parse_from(["onetool", "--mode", mode, "Edit file"]).is_ok());
        assert!(
            Cli::try_parse_from(["onetool", "session", "demo", "--isolated", "--mode", mode])
                .is_ok()
        );
    }
    assert!(Cli::try_parse_from(["onetool", "--mode", "unknown"]).is_err());
    assert!(Cli::try_parse_from(["onetool", "run", "--mode", "edit", "Edit file"]).is_err());
}

#[tokio::test]
async fn working_mode_read_only_survives_resume_and_follow_up() -> Result<()> {
    for (mode, directive) in [
        ("ask", "explanation"),
        ("plan", "ordered plan"),
        ("review", "findings"),
    ] {
        let tmp = fixture()?;
        let root = tmp.path();
        let file = root.join("project Ω/note.txt");
        fs::write(&file, "before")?;
        let first = invoke(
            root,
            &[
                "--name",
                "demo",
                "--mode",
                mode,
                "--turns",
                "1",
                "Edit note.txt",
            ],
            "",
            &[bash("deny", "printf changed > note.txt")],
            false,
        )
        .await?;
        assert!(first.stderr.contains("Bash: rejected"), "{}", first.stderr);
        assert_eq!(first.requests.len(), 1);
        let resume = invoke(
            root,
            &["--resume", "demo", "-i"],
            "Edit note.txt again\n/exit\n",
            &[
                file_call(
                    "patch",
                    "apply_patch",
                    json!({"path":"note.txt","old_text":"before","new_text":"bad"}),
                ),
                answer("one"),
                bash("again", "printf changed > note.txt"),
                answer("two"),
            ],
            true,
        )
        .await?;
        assert_eq!(resume.requests.len(), 4);
        for request in first.requests.iter().chain(&resume.requests) {
            assert!(
                request["instructions"]
                    .as_str()
                    .unwrap_or_default()
                    .contains(directive)
            );
        }
        assert!(resume.stderr.contains("Bash: rejected"));
        assert!(
            resume.requests[1]["input"]
                .to_string()
                .matches("Read-only task")
                .count()
                >= 2
        );
        assert_eq!(fs::read(&file)?, b"before");
        invoke(
            root,
            &["--resume", "demo", "--export", "../copy"],
            "",
            &[],
            true,
        )
        .await?;
        assert_eq!(fs::read(root.join("copy/note.txt"))?, b"before");
    }
    Ok(())
}

#[tokio::test]
async fn working_mode_edit_requires_fresh_approval() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let file = root.join("project Ω/note.txt");
    fs::write(&file, "before")?;
    let first = invoke(
        root,
        &["--name", "demo", "--mode", "edit", "Edit note.txt"],
        "",
        &[bash("edit", "printf after > note.txt"), answer("done")],
        true,
    )
    .await?;
    assert_eq!(first.stdout, "done\n");
    let (preview, _) = first
        .stderr
        .split_once("[y/N]")
        .context("missing approval")?;
    assert!(
        preview.contains("note.txt") && preview.contains("before") && preview.contains("after")
    );
    let dir = root.join(".onetool/sessions/session-demo");
    let journal = dir.join("publish-1.json");
    let saved = fs::read(dir.join("state.json"))?;
    for (flag, value) in [
        ("--mode", "auto"),
        ("--publish", "always"),
        ("--publish", "verified"),
    ] {
        invoke(root, &["--resume", "demo", flag, value], "", &[], false).await?;
    }
    let resume = ["--resume", "demo", "--publish", "ask"];
    invoke(root, &resume, "no\n/exit\n", &[], true).await?;
    assert_eq!(fs::read(dir.join("state.json"))?, saved);
    assert_eq!(fs::read(&file)?, b"before");
    assert!(!journal.exists());
    fs::write(&file, "editor")?;
    let conflict = invoke(root, &resume, "yes\n", &[], false).await?;
    assert!(conflict.stderr.contains("sync paused"));
    assert_eq!(fs::read(&file)?, b"editor");
    fs::write(&file, "before")?;
    let retry = invoke(root, &resume, "yes\n/exit\n", &[], true).await?;
    assert!(retry.requests.is_empty() && retry.stdout.is_empty() && retry.stderr.contains("[y/N]"));
    assert_eq!(fs::read(file)?, b"after");
    assert!(journal.exists());
    Ok(())
}
