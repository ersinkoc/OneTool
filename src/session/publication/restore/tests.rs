use super::*;
use crate::session::WorkingMode;
use serde_json::{Value, json};

async fn setup(root: &Path) -> Result<Session> {
    let host = root.join("project Ω");
    let account = root.join("account");
    let dir = account.join("sessions/session-demo");
    fs::create_dir(&host)?;
    fs::create_dir_all(&dir)?;
    fs::write(host.join("a"), b"old")?;
    fs::write(host.join("z"), b"old")?;
    let mut session = Session::new("demo".into(), None, ["Edit files".into()].into())?;
    let mut workspace = Workspace::bind(&host, &account)?;
    workspace.begin(&mut session.project)?;
    session.workspace = Some(workspace);
    session.review = None;
    session.begin_context()?;
    session.start_plan();
    session.project = serde_json::from_value(json!({"a":["bmV3",false],"z":["bmV3",false]}))?;
    session.edited_context()?;
    session.complete(&dir, "done".into())?;
    session.publish(&dir, &mut Vec::new()).await?;
    Session::load(&dir)
}

#[tokio::test]
async fn restore_checkpoint_cancellation_and_retry() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let mut saved = setup(root).await?;
    let host = root.join("project Ω");
    let account = root.join("account");
    let dir = account.join("sessions/session-demo");
    let state = fs::read(dir.join("state.json"))?;
    let original = fs::read(dir.join("before-1.json"))?;
    let target = verify::digest(&saved.restore_target(&dir, &host, &account, 1)?.1)?;
    // Change after the preview, before taking the publication lock.
    fs::write(host.join("z"), "editor")?;
    assert!(
        saved
            .apply_restore(&dir, &host, &account, 1, &target)
            .await
            .is_err()
    );
    assert_eq!(fs::read(host.join("a"))?, b"new");
    assert!(!dir.join("prior-1.json").exists());
    fs::write(host.join("z"), "new")?;
    tokio::select! {
        biased;
        result = saved.apply_restore(&dir, &host, &account, 1, &target) => anyhow::bail!("expected a cancellation point: {result:?}"),
        _ = std::future::ready(()) => (),
    }
    assert_eq!(fs::read(host.join("a"))?, b"old");
    assert_eq!(fs::read(host.join("z"))?, b"new");
    assert_eq!(fs::read(dir.join("state.json"))?, state);
    let backup = fs::read(dir.join("prior-1.json"))?;
    let record = dir.join("restore-1.json");
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(&record)?)?["completed"],
        1
    );
    for direction in [repl::Direction::Undo, repl::Direction::Redo] {
        assert!(
            saved
                .preview_history(&dir, &host, &account, 1, direction)
                .is_err()
        );
    }
    assert_eq!(fs::read(dir.join("state.json"))?, state);
    // A user revert of an already confirmed file must not be overwritten.
    fs::write(host.join("a"), "new")?;
    let mut reopened = Session::load(&dir)?;
    assert!(
        reopened
            .apply_restore(&dir, &host, &account, 1, &target)
            .await
            .is_err()
    );
    assert_eq!(fs::read(host.join("z"))?, b"new");
    fs::write(host.join("a"), "old")?;
    reopened
        .apply_restore(&dir, &host, &account, 1, &target)
        .await?;
    assert_eq!(fs::read(host.join("z"))?, b"old");
    assert_eq!(fs::read(dir.join("prior-1.json"))?, backup);
    assert_eq!(fs::read(dir.join("before-1.json"))?, original);
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(record)?)?["completed"],
        2
    );
    assert_eq!(verify::digest(&Session::load(&dir)?.project)?, target);
    Ok(())
}

#[tokio::test]
async fn restore_checkpoint_rejects_stale_preview_and_modified_state() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let mut saved = setup(root).await?;
    let host = root.join("project Ω");
    let account = root.join("account");
    let dir = account.join("sessions/session-demo");
    let target = verify::digest(&saved.restore_target(&dir, &host, &account, 1)?.1)?;
    assert!(
        saved
            .apply_restore(&dir, &host, &account, 1, "different")
            .await
            .is_err()
    );
    let path = dir.join("state.json");
    let mut state: Value = serde_json::from_slice(&fs::read(&path)?)?;
    state["completed"] = json!(5);
    let changed = serde_json::to_vec(&state)?;
    fs::write(&path, &changed)?;
    assert!(
        saved
            .apply_restore(&dir, &host, &account, 1, &target)
            .await
            .is_err()
    );
    assert_eq!(fs::read(&path)?, changed);
    assert_eq!(fs::read(host.join("a"))?, b"new");
    assert!(!dir.join("prior-1.json").exists());
    Ok(())
}

#[tokio::test]
async fn restore_checkpoint_rejects_wrong_root_links_and_restricted_sessions() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let mut saved = setup(root).await?;
    let host = root.join("project Ω");
    let account = root.join("account");
    let dir = account.join("sessions/session-demo");
    let before = fs::read(dir.join("state.json"))?;
    assert!(saved.restore_target(&dir, root, &account, 1).is_err());
    for mode in [WorkingMode::Review, WorkingMode::Ask, WorkingMode::Plan] {
        saved.mode = mode;
        assert!(saved.restore_target(&dir, &host, &account, 1).is_err());
    }
    saved.mode = WorkingMode::Auto;
    for policy in [Policy::Never, Policy::Verified] {
        saved.set_policy(policy)?;
        assert!(
            saved
                .restore_checkpoint(&dir, &host, &account, 1, false)
                .await
                .is_err()
        );
    }
    saved.set_policy(Policy::Always)?;
    saved.held = true;
    assert!(saved.restore_target(&dir, &host, &account, 1).is_err());
    saved.held = false;
    for name in ["before-1.json", "publish-1.json"] {
        let link = root.join(name);
        fs::hard_link(dir.join(name), &link)?;
        assert!(saved.restore_target(&dir, &host, &account, 1).is_err());
        fs::remove_file(link)?;
    }
    fs::hard_link(host.join("z"), root.join("copy"))?;
    assert!(
        saved
            .restore_checkpoint(&dir, &host, &account, 1, false)
            .await
            .is_err()
    );
    assert_eq!(fs::read(host.join("a"))?, b"new");
    assert_eq!(fs::read(dir.join("state.json"))?, before);
    Ok(())
}

#[tokio::test]
async fn restore_checkpoint_survives_a_selection_until_the_next_task() -> Result<()> {
    use crate::project::sync::Only;
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let mut saved = setup(root).await?;
    let host = root.join("project Ω");
    let account = root.join("account");
    let dir = account.join("sessions/session-demo");
    let part = Only::parse(&["a".into()])?;
    saved.resume_only(&part, &dir, &host, &account)?;
    // The next task imports only `a`, so the published project is gone.
    let mut later = Session::load(&dir)?;
    let workspace = later.workspace.as_mut().context("workspace")?;
    workspace.begin(&mut later.project)?;
    workspace.finish_publication()?;
    assert_eq!(later.project.tool_paths(), ["a"]);
    assert!(later.restore_target(&dir, &host, &account, 1).is_err());
    // Before that, a restore still covers every file of the publication.
    let mut saved = Session::load(&dir)?;
    let target = verify::digest(&saved.restore_target(&dir, &host, &account, 1)?.1)?;
    saved
        .apply_restore(&dir, &host, &account, 1, &target)
        .await?;
    assert_eq!(fs::read(host.join("a"))?, b"old");
    assert_eq!(fs::read(host.join("z"))?, b"old");
    assert_eq!(
        Session::load(&dir)?.workspace.context("workspace")?.only(),
        &part
    );
    // No version may hide a selection from an older reader, or claim one.
    let state: Value = serde_json::from_slice(&fs::read(dir.join("state.json"))?)?;
    assert_eq!(state["version"], 5);
    for version in 1..=4 {
        let mut hidden = state.clone();
        hidden["version"] = json!(version);
        assert!(Session::decode(&serde_json::to_vec(&hidden)?).is_err());
    }
    let mut claimed = state;
    claimed["workspace"]
        .as_object_mut()
        .context("workspace")?
        .remove("only");
    assert!(Session::decode(&serde_json::to_vec(&claimed)?).is_err());
    Ok(())
}
