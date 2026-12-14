use super::*;
use std::io::{Error, ErrorKind};

fn edited() -> Result<Session> {
    let mut state = fixture()?;
    state
        .agent
        .accept(crate::session::tests::bash("probe", "edit").items)?;
    state.project = serde_json::from_value(json!({"δ.bin":["bmV3",false],"run":["cnVu",true]}))?;
    state.edited_context()?;
    state.agent.result("probe".into(), "saved result".into());
    Ok(state)
}

#[test]
fn failed_object_sync_preserves_previous_manifest_and_retry_reuses_bytes() -> Result<()> {
    for kind in [ErrorKind::StorageFull, ErrorKind::Interrupted] {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let original = fixture()?;
        save(dir, &original)?;
        let previous = fs::read(dir.join(MANIFEST))?;
        let next = edited()?;
        let failed = save_with_sync(dir, &next, |dir| {
            assert_eq!(fs::read(dir.join(digest(b"run")))?, b"run");
            assert_eq!(fs::read(dir.join(digest(b"new")))?, b"new");
            assert_eq!(fs::read(dir.join(MANIFEST))?, previous);
            Err(Error::from(kind))
        });
        let error = failed.err().context("published despite failed sync")?;
        assert_eq!(error.downcast_ref::<Error>().map(Error::kind), Some(kind));
        assert_eq!(fs::read(dir.join(MANIFEST))?, previous);
        assert_eq!(
            serde_json::to_value(load(dir)?)?,
            serde_json::to_value(original)?
        );

        // A retry must sync the directory even if all objects are already visible.
        let mut synced = false;
        let writes = save_with_sync(dir, &next, |dir| {
            sync_directory(dir)?;
            synced = true;
            Ok(())
        })?;
        assert!(synced);
        assert_eq!((writes.objects, writes.payload), (0, 0));
        assert_eq!(
            serde_json::to_value(load(dir)?)?,
            serde_json::to_value(next)?
        );
    }
    Ok(())
}

#[test]
fn interrupted_object_batch_does_not_mix_tool_history_and_files() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let original = fixture()?;
    save(dir, &original)?;
    let previous = fs::read(dir.join(MANIFEST))?;
    let next = edited()?;
    // The second digest is unavailable after the first object is installed.
    let blocked = dir.join(digest(b"new"));
    fs::create_dir(&blocked)?;
    assert!(save(dir, &next).is_err());
    assert_eq!(fs::read(dir.join(digest(b"run")))?, b"run");
    assert_eq!(fs::read(dir.join(MANIFEST))?, previous);
    assert_eq!(
        serde_json::to_value(load(dir)?)?,
        serde_json::to_value(original)?
    );
    fs::remove_dir(blocked)?;
    assert_eq!(save(dir, &next)?.objects, 1);
    assert_eq!(
        serde_json::to_value(load(dir)?)?,
        serde_json::to_value(next)?
    );
    Ok(())
}

#[cfg(windows)]
#[test]
fn locked_manifest_survives_failed_replacement() -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;

    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let original = fixture()?;
    save(dir, &original)?;
    let path = dir.join(MANIFEST);
    let previous = fs::read(&path)?;
    let next = edited()?;
    // FILE_SHARE_READ allows reopening the checkpoint but prevents replacement.
    let held = fs::File::options().read(true).share_mode(1).open(&path)?;
    let error = save(dir, &next).err().context("replaced locked manifest")?;
    assert!(error.is::<tempfile::PersistError>(), "{error:#}");
    assert_eq!(fs::read(&path)?, previous);
    assert_eq!(
        serde_json::to_value(load(dir)?)?,
        serde_json::to_value(original)?
    );
    drop(held);
    assert_eq!(save(dir, &next)?.objects, 0);
    assert_eq!(
        serde_json::to_value(load(dir)?)?,
        serde_json::to_value(next)?
    );
    Ok(())
}

#[test]
fn invalid_snapshot_cannot_replace_a_readable_manifest() -> Result<()> {
    for pointer in SNAPSHOTS {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let state = fixture()?;
        save(dir, &state)?;
        let previous = fs::read(dir.join(MANIFEST))?;
        let mut candidate = serde_json::to_value(&state)?;
        *candidate.pointer_mut(pointer).context("missing snapshot")? =
            json!({"../invalid": ["YmFk", false]});
        let invalid: Session = serde_json::from_value(candidate)?;
        assert!(save(dir, &invalid).is_err(), "accepted invalid {pointer}");
        assert_eq!(fs::read(dir.join(MANIFEST))?, previous);
        assert_eq!(
            serde_json::to_value(load(dir)?)?,
            serde_json::to_value(state)?
        );
    }
    Ok(())
}
