//! Copy-only migration tests. Never use a user's session directory.
use super::*;
use crate::session::{Policy, Review, tests::bash};

// Convert a private copy, never in place. The normal session reader is the
// authority for legacy defaults and pending answer recovery.
fn migrate(copy: &Path) -> Result<tempfile::TempDir> {
    let source = Session::load(copy)?;
    let candidate = tempfile::tempdir()?;
    save(candidate.path(), &source)?;
    let restored = load(candidate.path())?;
    ensure!(
        serde_json::to_value(&restored)? == serde_json::to_value(&source)?,
        "migration changed session"
    );
    let export = candidate.path().join("export");
    restored.project.export(&export)?;
    for (name, entry) in serde_json::to_value(&source.project)?
        .as_object()
        .context("project")?
    {
        let (encoded, executable): (String, bool) = serde_json::from_value(entry.clone())?;
        let path = export.join(name);
        ensure!(
            fs::read(&path)? == STANDARD.decode(encoded)?,
            "export changed bytes"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            ensure!((path.metadata()?.permissions().mode() & 0o111 != 0) == executable);
        }
        #[cfg(not(unix))]
        let _ = executable;
    }
    Ok(candidate)
}

fn copy_checkpoint(snapshot: &Value) -> Result<(tempfile::TempDir, Vec<u8>)> {
    let source = tempfile::tempdir()?;
    write_json(source.path(), "state.json", snapshot)?;
    let copy = tempfile::tempdir()?;
    let path = source.path().join("state.json");
    fs::copy(&path, copy.path().join("state.json"))?;
    Ok((copy, fs::read(path)?))
}

#[test]
fn migrate_copies_preserves_policy_history_and_export() -> Result<()> {
    for policy in [Policy::Always, Policy::Ask, Policy::Verified, Policy::Never] {
        let mut state = fixture()?;
        state.set_policy(policy)?;
        state
            .agent
            .accept(bash("first", "printf new > run").items)?;
        state.agent.result("first".into(), "exit status: 0".into());
        state.project =
            serde_json::from_value(json!({"δ.bin":["AP8=",false],"run":["bmV3",true]}))?;
        state.edited_context()?;
        if policy == Policy::Never {
            state.active = None;
            state.held = true;
            state.completed = 1;
            state
                .agent
                .turns
                .push_back(vec![json!({"role":"assistant","content":"done"})]);
        }
        let (copy, bytes) = copy_checkpoint(&serde_json::to_value(&state)?)?;
        let candidate = migrate(copy.path())?;
        let restored = load(candidate.path())?;
        assert_eq!(restored.policy, policy);
        assert_eq!(restored.held, state.held);
        assert!(!restored.answer_pending);
        assert_eq!(restored.agent.turns, state.agent.turns);
        assert_eq!(restored.version, if policy.automatic() { 1 } else { 2 });
        assert_eq!(fs::read(candidate.path().join("export/run"))?, b"new");
        assert_eq!(fs::read(candidate.path().join("export/δ.bin"))?, [0, 255]);
        assert_eq!(fs::read(copy.path().join("state.json"))?, bytes);
    }
    Ok(())
}

#[test]
fn migrate_legacy_bash_without_binding_or_optional_fields() -> Result<()> {
    let mut agent = crate::agent::Agent::new("demo".into(), None, "Edit fixture".into());
    agent.accept(bash("original", "echo test").items)?;
    agent.result("original".into(), "test".into());
    let (copy, bytes) = copy_checkpoint(&json!({
        "version":1, "agent":agent, "project":fixture()?.project,
        "active":"Edit fixture", "pending":["next"], "completed":0, "compactions":0
    }))?;
    let candidate = migrate(copy.path())?;
    let restored = load(candidate.path())?;
    assert!(!restored.agent.coding_tools());
    assert_eq!(restored.agent.turns, agent.turns);
    assert!(restored.workspace.is_none() && restored.review.is_none());
    assert_eq!(fs::read(copy.path().join("state.json"))?, bytes);
    Ok(())
}

#[test]
fn untagged_synchronized_manifest_can_be_reopened_without_rewriting() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let state = fixture()?;
    save(dir, &state)?;
    let path = dir.join(MANIFEST);
    let mut old: Value = serde_json::from_slice(&fs::read(&path)?)?;
    assert_eq!(
        old.as_object_mut()
            .context("manifest")?
            .remove("object_version"),
        Some(json!(1))
    );
    write_json(dir, MANIFEST, &old)?;
    let bytes = fs::read(&path)?;
    assert_eq!(
        serde_json::to_value(load(dir)?)?,
        serde_json::to_value(state)?
    );
    assert_eq!(fs::read(path)?, bytes);
    Ok(())
}

#[test]
fn damaged_migration_does_not_replace_the_source() -> Result<()> {
    let state = fixture()?;
    let (copy, bytes) = copy_checkpoint(&serde_json::to_value(&state)?)?;
    let tmp = tempfile::tempdir()?;
    let interrupted = save_with_sync(tmp.path(), &Session::load(copy.path())?, |_| {
        Err(std::io::ErrorKind::StorageFull.into())
    });
    assert!(interrupted.is_err() && !tmp.path().join(MANIFEST).exists());
    let candidate = migrate(copy.path())?;
    fs::remove_file(candidate.path().join(digest(&[0, 255])))?;
    assert!(load(candidate.path()).is_err());
    assert_eq!(fs::read(copy.path().join("state.json"))?, bytes);
    assert_eq!(
        serde_json::to_value(Session::load(copy.path())?)?,
        serde_json::to_value(state)?
    );
    let retry = migrate(copy.path())?;
    assert_eq!(fs::read(retry.path().join("export/run"))?, [0, 255]);
    Ok(())
}

#[test]
fn invalid_source_or_export_failure_keeps_checkpoint_bytes() -> Result<()> {
    let mut invalid = serde_json::to_value(fixture()?)?;
    invalid["version"] = json!(99);
    // Both names pass snapshot validation, but cannot coexist on export.
    let mut collision = fixture()?;
    collision.project = serde_json::from_value(json!({"a":["YQ==",false],"a/b":["Yg==",false]}))?;
    collision.edited_context()?;
    for input in [invalid, serde_json::to_value(&collision)?] {
        let (copy, bytes) = copy_checkpoint(&input)?;
        let error = migrate(copy.path())
            .err()
            .context("migration should fail")?;
        if input["version"] == 99 {
            assert!(error.to_string().contains("unsupported checkpoint version"));
        } else {
            assert!(error.is::<std::io::Error>(), "{error:#}");
            Session::load(copy.path())?;
        }
        assert_eq!(fs::read(copy.path().join("state.json"))?, bytes);
    }
    Ok(())
}

#[test]
fn reject_unknown_storage_version_and_session_downgrades() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    save(dir, &fixture()?)?;
    let original: Value = serde_json::from_slice(&fs::read(dir.join(MANIFEST))?)?;
    for (field, value) in [
        ("object_version", json!(99)),
        ("object_version", Value::Null),
        ("version", json!(99)),
        ("version", json!(2)), // No explicit restricted policy.
        ("held", json!(true)), // Automatic publication cannot be on hold.
    ] {
        let mut candidate = original.clone();
        candidate[field] = value;
        write_json(dir, MANIFEST, &candidate)?;
        assert!(load(dir).is_err(), "accepted invalid {field}");
    }
    Ok(())
}

#[test]
fn damaged_copies_recover_legacy_and_isolated_tool_history() -> Result<()> {
    for legacy in [true, false] {
        let mut state = Session::new("demo".into(), None, ["Edit fixture".into()].into())?;
        if legacy {
            state.agent = crate::agent::Agent::new("demo".into(), None, "Edit fixture".into());
            state.review = None;
        }
        state.project = serde_json::from_value(json!({"run":["AP8=",true]}))?;
        state.begin_context()?;
        state.agent.accept(bash("original", "echo test").items)?;
        state.agent.result("original".into(), "test".into());
        let (copy, original) = copy_checkpoint(&serde_json::to_value(&state)?)?;
        let path = copy.path().join("state.json");
        for fault in [
            std::io::ErrorKind::Interrupted,
            std::io::ErrorKind::StorageFull,
        ] {
            let dest = tempfile::tempdir()?;
            let result = save_with_sync(dest.path(), &Session::load(copy.path())?, |_| {
                Err(fault.into())
            });
            assert!(result.is_err() && !dest.path().join(MANIFEST).exists());
            assert_eq!(fs::read(&path)?, original);
            save(dest.path(), &Session::load(copy.path())?)?;
            let restored = load(dest.path())?;
            assert_eq!(
                serde_json::to_value(restored)?,
                serde_json::to_value(&state)?
            );
            fs::remove_file(dest.path().join(digest(&[0, 255])))?;
            assert!(load(dest.path()).is_err());
            assert_eq!(Session::load(copy.path())?.agent.turns, state.agent.turns);
        }
        // Damage a disposable copy, not the known-good source. Never silently
        // accept a truncated checkpoint or synthesize missing conversation state.
        let damaged = tempfile::tempdir()?;
        let fragment = original.split_at(original.len() / 2).0;
        fs::write(damaged.path().join("state.json"), fragment)?;
        assert!(migrate(damaged.path()).is_err());
        assert_eq!(fs::read(damaged.path().join("state.json"))?, fragment);
        let candidate = migrate(copy.path())?;
        assert_eq!(fs::read(candidate.path().join("export/run"))?, [0, 255]);
        assert_eq!(fs::read(path)?, original);
    }
    Ok(())
}

#[test]
fn isolated_baseline_survives_object_round_trip() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut state = Session::new("demo".into(), None, ["Edit fixture".into()].into())?;
    state.review = Some(Review::Baseline(fixture()?.project));
    state.project = serde_json::from_value(json!({"δ.bin":["AP8=",false],"run":["bmV3",true]}))?;
    state.begin_context()?;
    for (finished, path) in [
        (false, "/review/Baseline/run"),
        (true, "/review/Changes/originals/run"),
    ] {
        if finished {
            state
                .review
                .as_mut()
                .context("missing review")?
                .finish(&state.project);
            state.active = None;
            state.completed = 1;
        }
        state.save(tmp.path())?;
        let bytes = fs::read(tmp.path().join("state.json"))?;
        let candidate = migrate(tmp.path())?;
        let manifest: Value = serde_json::from_slice(&fs::read(candidate.path().join(MANIFEST))?)?;
        assert_eq!(
            manifest.pointer(path).context("missing review reference")?["sha256"],
            digest(&[0, 255])
        );
        let restored = load(candidate.path())?;
        assert!(restored.workspace.is_none());
        assert_eq!(
            serde_json::to_value(restored)?,
            serde_json::to_value(&state)?
        );
        assert_eq!(fs::read(tmp.path().join("state.json"))?, bytes);
    }
    Ok(())
}
