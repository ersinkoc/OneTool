use super::*;

#[tokio::test]
async fn storage_report_is_local_and_preserves_every_artifact() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    invoke(
        root,
        &["--name", "demo", "Read-only: explain the project"],
        "",
        &[answer("PRIVATE_REPLY")],
        true,
    )
    .await?;
    let sessions = root.join(".onetool/sessions");
    let dir = sessions.join("session-demo");
    let checkpoint = fs::read(dir.join("state.json"))?;
    let files = [
        ("history-0.json", "abc"),
        ("history-13.json", "de"),
        ("before-1.json", "1234567"),
        ("publish-1.json", "intent"),
        ("before-odd.json", "PRIVATE_BACKUP"),
        ("history-3.json.tmp", "PRIVATE_TMP"),
    ];
    for (name, body) in files {
        fs::write(dir.join(name), body)?;
    }
    fs::create_dir(dir.join("export"))?;
    fs::write(dir.join("export/state.json"), "PRIVATE_EXPORT")?;
    let other = sessions.join("session-alpha");
    fs::create_dir(&other)?;
    fs::write(other.join("state.json"), "not-json")?;
    let run = invoke(
        root,
        &["--resume", "demo"],
        "/storage\n/storage demo\n/storage demo\n/storage ../demo\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(run.requests.is_empty() && run.stdout.is_empty());
    let log = &run.stderr;
    let row = format!("demo  |  {} B", checkpoint.len() + 18);
    assert_eq!(log.matches(&row).count(), 3, "{log}");
    assert_eq!(log.matches("alpha  |  8 B").count(), 1);
    assert!(log.find("alpha  |") < log.find(&row));
    for label in [
        "History: 5 B (2)",
        "Backups: 7 B (1)",
        "Journals: 6 B (1)",
        "Cleanup preview: 0 B",
        "usage: /storage [NAME]",
    ] {
        assert!(log.contains(label), "{log}");
    }
    assert!(log.contains(&format!("Checkpoint: {} B", checkpoint.len())));
    assert!(!log.contains("PRIVATE_") && !log.contains("before-odd"));
    assert_eq!(fs::read(dir.join("state.json"))?, checkpoint);
    assert_eq!(fs::read(dir.join("export/state.json"))?, b"PRIVATE_EXPORT");
    for (name, body) in files {
        assert_eq!(fs::read(dir.join(name))?, body.as_bytes());
    }
    assert!(!sessions.join("session-alpha.lock").exists());
    Ok(())
}

#[tokio::test]
async fn storage_report_before_first_prompt_creates_no_checkpoint() -> Result<()> {
    let tmp = fixture()?;
    let run = invoke(
        tmp.path(),
        &["--name", "empty"],
        "/storage\n/storage missing\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(run.requests.is_empty() && run.stdout.is_empty());
    assert!(run.stderr.contains("No saved sessions"), "{}", run.stderr);
    assert!(run.stderr.contains("No saved session named missing"));
    assert!(!tmp.path().join(".onetool/sessions/session-empty").exists());
    Ok(())
}
