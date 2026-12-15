use super::*;
use crate::project::sync::{Conflict, Workspace};
use std::path::Path;

fn pending(root: &Path) -> Result<Session> {
    let host = root.join("project Ω");
    let dir = root.join("session-demo");
    fs::create_dir(&host)?;
    fs::create_dir(&dir)?;
    fs::write(host.join("a"), "old")?;
    fs::write(host.join("z"), "old")?;
    let mut saved = Session::new("demo".into(), None, ["Edit files".into()].into())?;
    let mut workspace = Workspace::bind(&host, &dir)?;
    workspace.begin(&mut saved.project)?;
    saved.workspace = Some(workspace);
    saved.review = None;
    saved.begin_context()?;
    saved.agent.accept(bash("once", "edit").items)?;
    saved.agent.result("once".into(), "recorded result".into());
    saved.project = serde_json::from_value(json!({
        "a":["bmV3",false], "b":["bmV3",false], "z":["bmV3",false]
    }))?;
    saved.edited_context()?;
    saved.complete(&dir, "done".into())?;
    Ok(saved)
}

async fn cancel_first(root: &Path) -> Result<()> {
    let mut session = pending(root)?;
    let dir = root.join("session-demo");
    let host = root.join("project Ω");
    let mut out = Vec::new();
    // Poll publication to its first cancellation point under an uncontended lock.
    tokio::select! {
        biased;
        result = session.publish(&dir, &mut out) => anyhow::bail!("no cancellation point: {result:?}"),
        _ = std::future::ready(()) => (),
    }
    assert!(out.is_empty());
    assert_eq!(fs::read(host.join("a"))?, b"new");
    assert!(!host.join("b").exists());
    assert_eq!(fs::read(host.join("z"))?, b"old");
    let restored = Session::load(&dir)?;
    assert!(restored.answer_pending);
    assert_eq!(session.agent.turns, restored.agent.turns);
    let journal: Value = serde_json::from_slice(&fs::read(dir.join("publish-1.json"))?)?;
    assert_eq!(journal["completed"], 1);
    assert_eq!(journal["total"], 3);
    Ok(())
}

#[tokio::test]
async fn journal_cancellation_recovers_without_replaying_or_replacing_backup() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    cancel_first(root).await?;
    let host = root.join("project Ω");
    let dir = root.join("session-demo");
    let backup = dir.join("before-1.json");
    let before = fs::read(&backup)?;
    let mut state = Session::load(&dir)?;
    assert_eq!(
        serde_json::from_slice::<Value>(&before)?,
        json!({"a":["b2xk",false],"z":["b2xk",false]})
    );
    // Simulate interruption after installing a creation but before recording it.
    fs::write(host.join("b"), "new")?;
    let mut out = Vec::new();
    state.publish(&dir, &mut out).await?;
    assert_eq!(out, b"done\n");
    assert_eq!(fs::read(backup)?, before);
    for path in ["a", "b", "z"] {
        assert_eq!(fs::read(host.join(path))?, b"new");
    }
    assert!(!Session::load(&dir)?.answer_pending);
    let journal: Value = serde_json::from_slice(&fs::read(dir.join("publish-1.json"))?)?;
    assert_eq!(journal["completed"], 3);
    Ok(())
}

#[tokio::test]
async fn journal_conflicts_include_owner_reverts_and_later_edits() -> Result<()> {
    for (name, value) in [("a", "old"), ("a", "editor"), ("z", "editor")] {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        cancel_first(root).await?;
        let host = root.join("project Ω");
        let dir = root.join("session-demo");
        fs::write(host.join(name), value)?;
        let mut out = Vec::new();
        let err = Session::load(&dir)?
            .publish(&dir, &mut out)
            .await
            .unwrap_err();
        assert!(err.is::<Conflict>(), "{err:#}");
        assert!(out.is_empty() && Session::load(&dir)?.sync_conflict);
        assert!(!host.join("b").exists());
        assert_eq!(fs::read_to_string(host.join(name))?, value);
        fs::write(host.join(name), if name == "a" { "new" } else { "old" })?;
        Session::load(&dir)?.publish(&dir, &mut out).await?;
        assert_eq!(out, b"done\n");
    }
    Ok(())
}

#[tokio::test]
async fn journal_retry_rechecks_policy_and_snapshot_identity() -> Result<()> {
    use crate::session::Policy;
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let dir = root.join("session-demo");
    cancel_first(root).await?;
    let mut saved = Session::load(&dir)?;
    saved.resume_policy(Policy::Never, &dir, true).await?;
    saved.publish(&dir, &mut Vec::new()).await?;
    let held = Session::load(&dir)?;
    assert!(held.held && !held.answer_pending);
    assert!(!root.join("project Ω/b").exists());
    let path = dir.join("publish-1.json");
    let original = fs::read(&path)?;
    for (field, value) in [
        ("target", json!("other")),
        ("version", json!(3)),
        ("completed", json!(4)),
    ] {
        let mut record: Value = serde_json::from_slice(&original)?;
        record[field] = value;
        fs::write(&path, serde_json::to_vec(&record)?)?;
        assert!(
            Session::load(&dir)?
                .resume_policy(Policy::Always, &dir, true)
                .await
                .is_err()
        );
        assert!(Session::load(&dir)?.held);
        assert!(!root.join("project Ω/b").exists());
    }
    fs::write(path, original)?;
    Session::load(&dir)?
        .resume_policy(Policy::Always, &dir, true)
        .await?;
    assert_eq!(fs::read(root.join("project Ω/b"))?, b"new");
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn journal_retry_rejects_linked_metadata_even_with_the_right_bytes() -> Result<()> {
    use std::os::unix::fs::symlink;

    for name in ["publish-1.json", "before-1.json"] {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        cancel_first(root).await?;
        let dir = root.join("session-demo");
        let host = root.join("project Ω");
        let artifact = dir.join(name);
        let outside = root.join("original");
        fs::rename(&artifact, &outside)?;
        let bytes = fs::read(&outside)?;
        symlink(&outside, &artifact)?;

        let mut out = Vec::new();
        let mut saved = Session::load(&dir)?;
        assert!(saved.publish(&dir, &mut out).await.is_err());
        assert!(out.is_empty() && Session::load(&dir)?.answer_pending);
        assert!(artifact.is_symlink());
        assert_eq!(fs::read(&outside)?, bytes);
        assert!(!host.join("b").exists());
        assert_eq!(fs::read(host.join("z"))?, b"old");

        fs::remove_file(artifact.as_path())?;
        fs::rename(outside, artifact)?;
        Session::load(&dir)?.publish(&dir, &mut out).await?;
        assert_eq!(out, b"done\n");
        assert_eq!(fs::read(host.join("z"))?, b"new");
    }
    Ok(())
}

#[tokio::test]
async fn journal_damaged_metadata_stops_before_writing() -> Result<()> {
    for name in ["publish-1.json", "before-1.json"] {
        let tmp = tempfile::tempdir()?;
        let mut state = pending(tmp.path())?;
        let dir = tmp.path().join("session-demo");
        fs::write(dir.join(name), "broken")?;
        assert!(state.publish(&dir, &mut Vec::new()).await.is_err());
        assert_eq!(fs::read(dir.join(name))?, b"broken");
        assert_eq!(fs::read(tmp.path().join("project Ω/a"))?, b"old");
        assert!(Session::load(&dir)?.answer_pending);
    }
    Ok(())
}
