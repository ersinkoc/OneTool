use super::*;

fn fixture() -> Result<(tempfile::TempDir, Workspace)> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("project Ω");
    let account = tmp.path().join("account");
    fs::create_dir(&root)?;
    fs::create_dir(&account)?;
    let sync = Workspace::bind(&root, &account)?;
    assert!(Workspace::bind(tmp.path(), &account).is_err());
    assert!(Workspace::bind(&account, &account).is_err());
    assert!(sync.check(tmp.path(), &account).is_err());
    Ok((tmp, sync))
}

fn put(project: &mut Project, path: &str, data: &str) {
    project
        .0
        .insert(path.into(), (STANDARD.encode(data), false));
}

#[test]
fn sync_filters_nested_rules_and_blocks_unsafe_changes() -> Result<()> {
    let (_tmp, mut sync) = fixture()?;
    let root = sync.root.clone();
    fs::create_dir(root.join("src"))?;
    fs::write(root.join(".gitignore"), "*.log\nignored/\n")?;
    fs::write(root.join(".onetoolignore"), "/src/local*\n")?;
    fs::write(root.join("src/.gitignore"), "scratch*\n!keep.log\n")?;
    for path in [
        "src/keep.log",
        "src/no.log",
        "src/local.txt",
        "src/scratch.txt",
        ".env",
        "key.pem",
        "credentials.json",
    ] {
        fs::write(root.join(path), "original")?;
    }
    let mut snapshot = Project::default();
    sync.begin(&mut snapshot)?;
    assert_eq!(snapshot.0.keys().collect::<Vec<_>>(), ["src/keep.log"]);
    for bad in [
        ".git/config",
        "../escape",
        "src/../other",
        "src/.env",
        "src/local2",
        "ignored/new",
        "src/added.log",
        "src/scratch2",
        "target/file",
        "private.key",
        "src/KEEP.log",
    ] {
        let mut edited = snapshot.clone();
        put(&mut edited, "added.txt", "ok");
        put(&mut edited, bad, "blocked");
        assert!(
            sync.publish(&edited, |_| panic!("unsafe backup: {bad}"))
                .is_err(),
            "{bad}"
        );
        assert!(!root.join("added.txt").exists());
    }
    assert!(sync.publish(&Project::default(), |_| Ok(())).is_err());
    put(&mut snapshot, "src/keep.log", "");
    assert!(sync.publish(&snapshot, |_| Ok(())).is_err());
    assert_eq!(fs::read_to_string(root.join("src/keep.log"))?, "original");
    Ok(())
}

#[test]
fn sync_preflight_conflict_backup_failure_and_idempotent_retry() -> Result<()> {
    let (_tmp, mut sync) = fixture()?;
    let root = sync.root.clone();
    let mut project = Project::default();
    fs::write(root.join("z.txt"), "before")?;
    fs::write(root.join("keep.txt"), "unchanged")?;
    sync.begin(&mut project)?;
    put(&mut project, "a/b.txt", "created");
    put(&mut project, "z.txt", "edited");
    fs::write(root.join("z.txt"), "concurrent")?;
    assert!(
        sync.publish(&project, |_| panic!("preflight failed"))
            .is_err()
    );
    assert!(!root.join("a").exists());
    assert_eq!(fs::read_to_string(root.join("z.txt"))?, "concurrent");
    fs::write(root.join("z.txt"), "before")?;
    fs::write(root.join("keep.txt"), "editor")?;
    assert!(
        sync.publish(&project, |_| anyhow::bail!("backup failed"))
            .is_err()
    );
    assert!(!root.join("a").exists());
    let mut retry: Workspace = serde_json::from_slice(&serde_json::to_vec(&sync)?)?;
    sync.publish(&project, |old| {
        assert_eq!(old.0["z.txt"].0, STANDARD.encode("before"));
        Ok(())
    })?;
    retry.publish(&project, |_| panic!("already applied"))?;
    assert_eq!(fs::read_to_string(root.join("a/b.txt"))?, "created");
    assert_eq!(fs::read_to_string(root.join("keep.txt"))?, "editor");
    assert_eq!(fs::read_to_string(root.join("z.txt"))?, "edited");
    Ok(())
}

#[test]
fn sync_never_imports_hardlinked_data() -> Result<()> {
    let (tmp, mut sync) = fixture()?;
    let outside = tmp.path().join("outside.txt");
    fs::write(&outside, "private")?;
    fs::hard_link(&outside, sync.root.join("ordinary.txt"))?;
    let mut project = Project::default();
    let result = sync.begin(&mut project);
    if let Err(error) = result {
        assert!(error.to_string().contains("linked"));
    }
    assert!(project.0.is_empty());
    Ok(())
}

#[test]
fn sync_rejects_linked_parents_and_skips_them_during_import() -> Result<()> {
    let (tmp, mut sync) = fixture()?;
    let outside = tmp.path().join("outside");
    fs::create_dir(&outside)?;
    fs::write(outside.join("external"), "private")?;
    let link = sync.root.join("alias");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, &link)?;
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(&outside, &link)?;
    let mut project = Project::default();
    sync.begin(&mut project)?;
    assert!(project.0.is_empty());
    put(&mut project, "alias/file", "blocked");
    assert!(sync.publish(&project, |_| Ok(())).is_err());
    assert!(!outside.join("file").exists());
    Ok(())
}
