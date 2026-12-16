use super::*;

async fn published(root: &Path) -> Result<()> {
    let host = root.join("project Ω");
    fs::write(host.join("a space.txt"), "private original")?;
    fs::write(host.join("z.txt"), "old")?;
    fs::write(host.join("keep.txt"), "unrelated")?;
    invoke(
        root,
        &["--name", "demo", "--mode", "edit", "Edit files"],
        "yes\n",
        &[
            bash("edit", "printf new > 'a space.txt'; printf changed > z.txt"),
            file_call(
                "read",
                "read_file",
                json!({"path":"z.txt","start_line":1,"end_line":1}),
            ),
            file_call("search", "search", json!({"query":"changed"})),
            bash("check", "test -s z.txt"),
            answer("edited"),
        ],
        true,
    )
    .await?;
    assert_eq!(fs::read(host.join("z.txt"))?, b"changed");
    Ok(())
}

#[tokio::test]
async fn undo_redo_previews_are_local_and_check_both_journals() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    published(root).await?;
    let host = root.join("project Ω");
    let dir = root.join(".onetool/sessions/session-demo");
    let args = ["--resume", "demo"];
    let state = fs::read(dir.join("state.json"))?;
    let undo = invoke(
        root,
        &args,
        "/undo 1\n/redo 1\n/undo 1 apply\n/redo 01\n/exit\n",
        &[],
        true,
    )
    .await?;
    for term in [
        "UNDO",
        "a space.txt",
        "z.txt",
        "no completed restore",
        "usage: /undo N",
        "usage: /redo N",
    ] {
        assert!(undo.stderr.contains(term), "{}", undo.stderr);
    }
    assert!(undo.requests.is_empty() && undo.stdout.is_empty());
    assert!(!undo.stderr.contains("[y/N]") && !undo.stderr.contains("private original"));
    assert_eq!(fs::read(dir.join("state.json"))?, state);
    assert!(!dir.join("prior-1.json").exists() && !dir.join("restore-1.json").exists());
    assert_eq!(fs::read(host.join("z.txt"))?, b"changed");

    invoke(root, &args, "/restore 1 apply\nyes\n/exit\n", &[], true).await?;
    let restored = fs::read(dir.join("state.json"))?;
    let report = invoke(
        root,
        &["--resume", "demo", "--export-result", "json"],
        "",
        &[],
        false,
    )
    .await?;
    assert!(report.stdout.is_empty() && report.stderr.contains("no task result associated"));
    assert_eq!(fs::read(dir.join("state.json"))?, restored);
    let redo = invoke(
        root,
        &args,
        "/redo 1\n/redo 1 apply\n/undo 1\n/exit\n",
        &[],
        true,
    )
    .await?;
    for term in [
        "REDO",
        "Preview only",
        "a space.txt",
        "z.txt",
        "usage: /redo N",
        "no longer matches",
    ] {
        assert!(redo.stderr.contains(term), "{}", redo.stderr);
    }
    assert!(redo.requests.is_empty() && redo.stdout.is_empty());
    for private in ["[y/N]", "private original", "keep.txt"] {
        assert!(!redo.stderr.contains(private));
    }
    assert_eq!(fs::read(host.join("z.txt"))?, b"old");
    fs::write(host.join("z.txt"), "editor")?;
    let conflict = invoke(root, &args, "/redo 1\n/exit\n", &[], true).await?;
    assert!(conflict.stderr.contains("sync conflict") && conflict.requests.is_empty());
    assert_eq!(fs::read(host.join("z.txt"))?, b"editor");
    fs::write(host.join("z.txt"), "old")?;
    for name in [
        "restore-1.json",
        "prior-1.json",
        "publish-1.json",
        "before-1.json",
    ] {
        let path = dir.join(name);
        let bytes = fs::read(&path)?;
        fs::write(&path, "{}")?;
        let blocked = invoke(root, &args, "/redo 1\n/exit\n", &[], true).await?;
        assert!(
            blocked.stderr.contains("REDO") && !blocked.stderr.contains("a space.txt"),
            "{name}: {}",
            blocked.stderr
        );
        assert!(blocked.requests.is_empty());
        fs::write(path, bytes)?;
    }
    assert_eq!(fs::read(host.join("a space.txt"))?, b"private original");
    assert_eq!(fs::read(dir.join("state.json"))?, restored);
    Ok(())
}

#[tokio::test]
async fn restore_checkpoint_preview_decline_apply_and_reopen() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    published(root).await?;
    let host = root.join("project Ω");
    let dir = root.join(".onetool/sessions/session-demo");
    let state = fs::read(dir.join("state.json"))?;
    let source = fs::read(dir.join("before-1.json"))?;
    let args = ["--resume", "demo"];
    fs::write(host.join("keep.txt"), "editor")?;
    let eof = invoke(root, &args, "/restore 1 apply\n", &[], true).await?;
    assert!(eof.stderr.contains("Cancelled") && eof.requests.is_empty());
    let preview = invoke(
        root,
        &args,
        "/checkpoints\n/restore 1\n/restore 1 apply\nno\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(preview.stderr.contains("CHECKPOINTS"), "{}", preview.stderr);
    assert!(
        preview.stderr.contains("/restore 1")
            && preview.stderr.contains("a space.txt")
            && preview.stderr.contains("z.txt")
    );
    assert!(!preview.stderr.contains("private original") && !preview.stderr.contains("keep.txt"));
    assert_eq!(preview.stderr.matches("[y/N]").count(), 1);
    assert!(preview.requests.is_empty() && preview.stdout.is_empty());
    assert_eq!(fs::read(dir.join("state.json"))?, state);
    assert!(!dir.join("prior-1.json").exists());
    assert_eq!(fs::read(host.join("a space.txt"))?, b"new");
    let start = std::time::Instant::now();
    let applied = invoke(root, &args, "/restore 1 apply\nyes\n/exit\n", &[], true).await?;
    eprintln!("RESTORE CLI elapsed: {:?}", start.elapsed());
    assert!(
        applied.stderr.contains("Restored checkpoint 1"),
        "{}",
        applied.stderr
    );
    assert!(applied.requests.is_empty() && applied.stdout.is_empty());
    assert_eq!(fs::read(host.join("a space.txt"))?, b"private original");
    assert_eq!(fs::read(host.join("z.txt"))?, b"old");
    assert_eq!(fs::read(host.join("keep.txt"))?, b"editor");
    assert_eq!(fs::read(dir.join("before-1.json"))?, source);
    let old: Value = serde_json::from_slice(&state)?;
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(dir.join("prior-1.json"))?)?,
        old["project"]
    );
    let restored = fs::read(dir.join("state.json"))?;
    let new: Value = serde_json::from_slice(&restored)?;
    assert_eq!(new["project"], serde_json::from_slice::<Value>(&source)?);
    for key in ["agent", "usage", "completed", "mode", "policy"] {
        assert_eq!(new[key], old[key]);
    }
    let reopened = invoke(
        root,
        &args,
        "/checks\n/restore 1\n/export ../restored\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(
        reopened.stderr.contains("verification: unavailable"),
        "{}",
        reopened.stderr
    );
    assert_eq!(fs::read(root.join("restored/z.txt"))?, b"old");
    assert_eq!(fs::read_dir(root.join("restored"))?.count(), 3);
    assert_eq!(fs::read(dir.join("state.json"))?, restored);
    Ok(())
}

#[tokio::test]
async fn restore_checkpoint_refuses_deletion_and_truncation_before_any_write() -> Result<()> {
    for (empty, expected) in [
        (false, "deleting or renaming"),
        (true, "refusing to truncate"),
    ] {
        let tmp = fixture()?;
        let root = tmp.path();
        let host = root.join("project Ω");
        fs::write(host.join("a"), "old")?;
        if empty {
            fs::write(host.join("z"), "")?;
        }
        invoke(
            root,
            &["--name", "demo", "--mode", "auto", "Edit files"],
            "",
            &[
                bash("change", "printf new > a; printf new > z"),
                answer("done"),
            ],
            true,
        )
        .await?;
        let dir = root.join(".onetool/sessions/session-demo");
        let state = fs::read(dir.join("state.json"))?;
        let preview = invoke(root, &["--resume", "demo"], "/undo 1\n/exit\n", &[], true).await?;
        assert!(
            preview.stderr.contains(expected) && preview.stderr.contains("\"z\""),
            "{}",
            preview.stderr
        );
        assert!(!preview.stderr.contains("[y/N]") && preview.requests.is_empty());
        let blocked = invoke(
            root,
            &["--resume", "demo"],
            "/restore 1 apply\nyes\n",
            &[],
            false,
        )
        .await?;
        assert!(blocked.stderr.contains(expected), "{}", blocked.stderr);
        assert!(!blocked.stderr.contains("[y/N]") && blocked.requests.is_empty());
        assert_eq!(fs::read(host.join("a"))?, b"new");
        assert_eq!(fs::read(host.join("z"))?, b"new");
        assert_eq!(fs::read(dir.join("state.json"))?, state);
        assert!(!dir.join("restore-1.json").exists());
    }
    Ok(())
}

#[tokio::test]
async fn restore_checkpoint_blocks_conflict_and_corrupt_input() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    published(root).await?;
    let host = root.join("project Ω");
    let dir = root.join(".onetool/sessions/session-demo");
    let saved = fs::read(dir.join("state.json"))?;
    let args = ["--resume", "demo"];
    fs::write(host.join("z.txt"), "editor")?;
    let run = invoke(
        root,
        &args,
        "/restore ../1\n/restore 01\n/restore 1\n/exit\n",
        &[],
        true,
    )
    .await?;
    let conflict = invoke(root, &args, "/restore 1 apply\nyes\n/exit\n", &[], false).await?;
    assert!(conflict.requests.is_empty() && conflict.stderr.contains("sync conflict"));
    assert!(
        run.stderr.contains("sync conflict") && run.stderr.matches("usage: /restore").count() == 2,
        "{}",
        run.stderr
    );
    assert_eq!(fs::read(host.join("z.txt"))?, b"editor");
    fs::write(host.join("z.txt"), "changed")?;
    for file in ["before-1.json", "publish-1.json"] {
        let path = dir.join(file);
        let original = fs::read(&path)?;
        fs::write(&path, "{}")?;
        let blocked = invoke(root, &args, "/restore 1 apply\nyes\n/exit\n", &[], false).await?;
        assert!(blocked.requests.is_empty());
        assert!(!blocked.stderr.contains("[y/N]") && blocked.stderr.contains("RESTORE"));
        fs::write(path, original)?;
    }
    assert_eq!(fs::read(host.join("a space.txt"))?, b"new");
    assert_eq!(fs::read(dir.join("state.json"))?, saved);
    assert!(!dir.join("restore-1.json").exists());
    Ok(())
}
