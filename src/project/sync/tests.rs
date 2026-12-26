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
fn sync_preflight_blocks_case_ambiguous_directories_before_writing() -> Result<()> {
    let (_tmp, mut sync) = fixture()?;
    let root = sync.root.clone();
    let mut project = Project::default();
    sync.begin(&mut project)?;
    put(&mut project, "SRC/b.txt", "upper");
    put(&mut project, "src/a.txt", "lower");
    assert!(
        sync.publish(&project, |_| panic!(
            "ambiguous directory case reached backup"
        ))
        .is_err()
    );
    assert!(!root.join("SRC").exists() && !root.join("src").exists());
    Ok(())
}

#[test]
fn sync_keeps_directories_that_already_differed_in_case() -> Result<()> {
    // Only a case-sensitive host can hold this project, so build it in memory.
    let (_tmp, mut sync) = fixture()?;
    let mut project = Project::default();
    put(&mut project, "Docs/a.txt", "upper");
    put(&mut project, "docs/b.txt", "lower");
    sync.before = Some(project.clone());
    put(&mut project, "new.txt", "new");
    assert_eq!(sync.prepare(&project)?.len(), 1);
    // New names stay ambiguous: a third spelling, or a file beside a directory.
    for path in ["DOCS/c.txt", "DOCS"] {
        let mut changed = project.clone();
        put(&mut changed, path, "new");
        let error = sync.prepare(&changed).err().context(path)?;
        assert!(error.to_string().contains("ambiguous case"), "{error:#}");
    }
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

#[cfg(unix)]
#[test]
fn sync_keeps_existing_modes_and_honors_new_executables() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let (_tmp, mut sync) = fixture()?;
    let root = sync.root.clone();
    let mode = |name: &str| -> Result<u32> {
        Ok(fs::metadata(root.join(name))?.permissions().mode() & 0o777)
    };
    for (name, bits) in [("same", 0o640), ("edited", 0o750)] {
        fs::write(root.join(name), "old")?;
        fs::set_permissions(root.join(name), fs::Permissions::from_mode(bits))?;
    }
    let mut project = Project::default();
    sync.begin(&mut project)?;
    project.0.get_mut("same").unwrap().1 = true;
    sync.publish(&project, |_| {
        anyhow::bail!("mode-only edit triggered backup")
    })?;
    assert_eq!(mode("same")?, 0o640);
    sync.begin(&mut project)?;
    put(&mut project, "edited", "updated");
    put(&mut project, "script", "run");
    project.0.get_mut("script").unwrap().1 = true;
    sync.publish(&project, |_| Ok(()))?;
    assert_eq!(fs::read_to_string(root.join("edited"))?, "updated");
    assert_eq!(mode("edited")?, 0o750);
    assert_eq!(mode("script")?, 0o700);
    Ok(())
}
