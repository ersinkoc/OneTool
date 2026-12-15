//! Account-free phase probe. Use the real writer once, with a transparent
//! serializer to measure the nested encoding interval, not a second save.
use super::{Session, Shell};
use crate::project::sync::{Conflict, Workspace};
use crate::session::write_json;
use anyhow::{Context, Result};
use serde::{Serialize, Serializer};
use serde_json::json;
use std::{cell::Cell, fs, time::Instant};

mod scale;
mod storage;

struct TimedCheckpoint<'a> {
    session: &'a Session,
    encode_ns: Cell<Option<u128>>,
}

impl Serialize for TimedCheckpoint<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let start = Instant::now();
        let result = self.session.serialize(serializer);
        self.encode_ns.set(Some(start.elapsed().as_nanos()));
        result
    }
}

fn measure_save(dir: &std::path::Path, state: &Session) -> Result<(u128, u128, u128)> {
    let probe = TimedCheckpoint {
        session: state,
        encode_ns: Cell::new(None),
    };
    let start = Instant::now();
    write_json(dir, "state.json", &probe)?;
    let save_ns = start.elapsed().as_nanos();
    let encode_ns = probe
        .encode_ns
        .get()
        .context("missing serialization interval")?;
    let storage_ns = save_ns
        .checked_sub(encode_ns)
        .context("encoding outside save")?;
    Ok((save_ns, encode_ns, storage_ns))
}

#[tokio::test]
async fn docker_edit_through_publication() -> Result<()> {
    for conflict in [false, true] {
        let mut shell = Shell::default();
        let result = measure_pipeline(&mut shell, conflict).await;
        let row = crate::finish(result, shell.close().await)?;
        eprintln!("PHASES {row}");
    }
    Ok(())
}

async fn measure_pipeline(shell: &mut Shell, conflict: bool) -> Result<serde_json::Value> {
    use anyhow::ensure;

    let tmp = tempfile::tempdir()?;
    let host = tmp.path().join("project Ω");
    let dir = tmp.path().join("session-demo");
    fs::create_dir(&host)?;
    let file = host.join("note.txt");
    fs::write(&file, "one")?;
    fs::write(host.join(".onetoolignore"), "ignored.txt\n")?;
    let mut state = Session::new("demo".into(), None, ["edit".into()].into())?;
    state.create(&dir)?;
    let mut workspace = Workspace::bind(&host, &dir)?;
    workspace.begin(&mut state.project)?;
    let mut control = state.project.clone();
    let original = serde_json::to_vec(&control)?;
    state.review = None;
    if conflict {
        // Change the host after import, before starting the timer.
        fs::write(&file, "editor")?;
    }

    let start = Instant::now();
    let edit = shell.measure_edit(&state.project, &workspace).await?;
    state.project = edit.project;
    state.workspace = Some(workspace);
    let (save_ns, encode_ns, storage_ns) = measure_save(&dir, &state)?;
    let reload = Instant::now();
    let mut restored = Session::load(&dir)?;
    let workspace = restored.workspace.as_mut().context("missing workspace")?;
    let publishing = Instant::now();
    let result = workspace.publish(&restored.project, |before| {
        write_json(&dir, "before-1.json", before)
    });
    let end = Instant::now();

    // Re-snapshot with the ordinary path outside the timed interval. A no-op
    // reads the same container; it must not repeat the measured edit.
    let check = shell
        .code(":", &mut control, 30, state.workspace.as_ref())
        .await?;
    ensure!(check.success && check.changed);
    ensure!(serde_json::to_vec(&control)? == serde_json::to_vec(&restored.project)?);
    ensure!(!host.join("ignored.txt").exists());
    let backup = dir.join("before-1.json");
    let outcome = if conflict {
        ensure!(result.err().is_some_and(|err| err.is::<Conflict>()));
        ensure!(workspace.pending() && !backup.exists());
        ensure!(fs::read_to_string(file)? == "editor");
        "conflict"
    } else {
        ensure!(result?.is_some() && !workspace.pending());
        ensure!(fs::read(backup)? == original && fs::read_to_string(file)? == "two");
        "published"
    };

    // Only leaf intervals are additive. Account for gaps between probes without
    // attributing harness overhead to a Docker or filesystem operation.
    let total_ns = (end - start).as_nanos();
    let phases = std::collections::BTreeMap::from([
        ("restore", edit.restore_ns),
        ("tool", edit.tool_ns),
        ("snapshot_listing", edit.listing_ns),
        ("snapshot_selection", edit.selection_ns),
        ("snapshot_transfer", edit.transfer_ns),
        ("snapshot_validation", edit.validation_ns),
        ("checkpoint_encode", encode_ns),
        ("checkpoint_storage", storage_ns),
        ("checkpoint_reload", (publishing - reload).as_nanos()),
        ("host_publish", (end - publishing).as_nanos()),
    ]);
    let overhead_ns = total_ns
        .checked_sub(phases.values().sum())
        .context("overlapping phase timings")?;
    Ok(json!({
        "fixture": "docker-phases/v1", "publication": outcome,
        "total_ns": total_ns, "phases_ns": phases, "overhead_ns": overhead_ns,
        "checkpoint_total_ns": save_ns, "checkpoint_bytes": fs::metadata(dir.join("state.json"))?.len(),
        "listing_bytes": edit.listing_bytes, "transfer_bytes": edit.transfer_bytes,
    }))
}

#[test]
fn checkpoint_and_guarded_publication() -> Result<()> {
    for conflict in [false, true] {
        let tmp = tempfile::tempdir()?;
        let host = tmp.path().join("project Ω");
        let dir = tmp.path().join("session-demo");
        fs::create_dir(&host)?;
        let file = host.join("note.txt");
        fs::write(&file, "one")?;
        let mut state = Session::new("demo".into(), None, ["edit".into()].into())?;
        state.create(&dir)?;
        let mut workspace = Workspace::bind(&host, &dir)?;
        workspace.begin(&mut state.project)?;
        let original = serde_json::to_vec(&state.project)?;
        state.workspace = Some(workspace);
        state.review = None;
        state.project = serde_json::from_value(json!({"note.txt": ["dHdv", false]}))?;

        let (save_ns, encode_ns, storage_ns) = measure_save(&dir, &state)?;

        // Validate the bytes and restore outside both measured intervals.
        let checkpoint = fs::read(dir.join("state.json"))?;
        assert_eq!(checkpoint, serde_json::to_vec(&state)?);
        let mut restored = Session::load(&dir)?;
        let workspace = restored.workspace.as_mut().context("missing workspace")?;
        if conflict {
            fs::write(&file, "editor")?;
        }
        let start = Instant::now();
        let result = workspace.publish(&restored.project, |before| {
            write_json(&dir, "before-1.json", before)
        });
        let publish_ns = start.elapsed().as_nanos();
        let backup = dir.join("before-1.json");
        let outcome = if conflict {
            assert!(result.err().is_some_and(|err| err.is::<Conflict>()));
            assert!(workspace.pending());
            assert!(!backup.exists());
            assert_eq!(fs::read_to_string(&file)?, "editor");
            "conflict"
        } else {
            assert!(result?.is_some());
            assert!(!workspace.pending());
            assert_eq!(fs::read(backup)?, original);
            assert_eq!(fs::read_to_string(&file)?, "two");
            "published"
        };
        assert_eq!(fs::read(dir.join("state.json"))?, checkpoint);
        let row = json!({
            "fixture": "session-phases/v1", "publication": outcome,
            "checkpoint_bytes": checkpoint.len(), "checkpoint_total_ns": save_ns,
            "checkpoint_encode_ns": encode_ns, "checkpoint_storage_ns": storage_ns,
            "host_publish_ns": publish_ns,
        });
        eprintln!("PHASES {row}");
    }
    Ok(())
}
