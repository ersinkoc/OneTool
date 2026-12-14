//! Full-snapshot comparison at the supported byte and file limits. No model or publication.
use super::{Session, Shell, Workspace, measure_save};
use crate::project::SnapshotChanges;
use crate::session::tests::bash;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{fs, time::Instant};

mod digest;
mod objects;

const BYTES: usize = 8 * 1024 * 1024;
const EDIT: &str = "printf Z | dd of=f0000.txt bs=1 count=1 conv=notrunc status=none";
const OUTPUT: &str = "printf HEAD; printf '%1048576s' x; printf TAIL";

#[tokio::test]
async fn full_snapshot_baseline() -> Result<()> {
    for (case, files, command) in [
        ("unchanged", 16, ":"),
        ("one_byte", 16, EDIT),
        ("many_small", 4096, ":"),
        ("large_output", 16, OUTPUT),
    ] {
        let mut shell = Shell::default();
        let result = measure(&mut shell, files, command).await;
        let (mut row, mut objects) = crate::finish(result, shell.close().await).context(case)?;
        objects["case"] = json!(case);
        eprintln!("OBJECTS {objects}");
        row["case"] = json!(case);
        eprintln!("STORAGE {row}");
    }
    Ok(())
}

async fn measure(shell: &mut Shell, files: usize, command: &str) -> Result<(Value, Value)> {
    let tmp = tempfile::tempdir()?;
    let host = tmp.path().join("project Ω");
    let dir = tmp.path().join("session-bench");
    fs::create_dir(&host)?;
    let mut payload = vec![b'x'; BYTES / files];
    for i in 0..files {
        payload[..4].copy_from_slice(format!("{i:04}").as_bytes());
        fs::write(host.join(format!("f{i:04}.txt")), &payload)?;
    }
    let mut state = Session::new("demo".into(), None, ["Edit fixture".into()].into())?;
    let account = tmp.path().join("account");
    fs::create_dir(&account)?;
    let mut workspace = Workspace::bind(&host, &account).context("bind fixture workspace")?;
    let scan = Instant::now();
    workspace.begin(&mut state.project)?;
    let import_ns = scan.elapsed().as_nanos();
    ensure!(state.project.tool_paths().len() == files);
    state.workspace = Some(workspace);
    state.review = None;
    state.begin_context()?;
    state.start_plan();
    state.create(&dir)?;
    let path = dir.join("state.json");
    let initial = fs::read(&path)?;
    let initial_bytes = initial.len();
    state.agent.accept(bash("probe", command).items)?;
    let edit = shell
        .measure_command(
            &state.project,
            state.workspace.as_ref().context("missing workspace")?,
            command,
            None,
        )
        .await?;
    let modified = usize::from(command == EDIT);
    ensure!(
        edit.project.changes_since(&state.project)
            == SnapshotChanges {
                modified,
                ..Default::default()
            }
    );
    if command == OUTPUT {
        ensure!(edit.output.contains("HEAD") && edit.output.contains("TAIL"));
        ensure!(edit.output.contains("[truncated] 1040392 bytes omitted"));
    }
    let incremental = shell
        .compare_transfer(&state.project, &edit.project, edit.transfer_bytes)
        .await?;
    let output_bytes = edit.output.len();
    state.project = edit.project;
    if modified != 0 {
        state.edited_context()?;
    }
    state.agent.result("probe".into(), edit.output);
    let (save_ns, encode_ns, storage_ns) = measure_save(&dir, &state)?;
    let checkpoint_bytes = fs::metadata(&path)?.len();
    shell.close().await?;

    let reload = Instant::now();
    let restored = Session::load(&dir)?;
    let reload_ns = reload.elapsed().as_nanos();
    ensure!(restored.agent.turns == state.agent.turns);
    ensure!(serde_json::to_vec(&restored.project)? == serde_json::to_vec(&state.project)?);
    ensure!(fs::read(&path)? == serde_json::to_vec(&state)?);
    let restore_ns = shell.measure_restore(&restored.project).await?;

    // Re-snapshot with the ordinary implementation without replaying the edit.
    let mut control = restored.project.clone();
    let result = shell
        .code(":", &mut control, 30, restored.workspace.as_ref())
        .await?;
    ensure!(result.success && !result.changed);
    ensure!(serde_json::to_vec(&control)? == serde_json::to_vec(&state.project)?);
    for i in 0..files {
        let name = format!("f{i:04}.txt");
        payload[..4].copy_from_slice(format!("{i:04}").as_bytes());
        ensure!(fs::read(host.join(&name))? == payload);
        if command == EDIT && i == 0 {
            payload[0] = b'Z';
        }
        ensure!(control.manifest(&name)?.context("missing file")?.as_bytes() == payload);
    }
    shell.close().await?;
    let comparison = objects::compare(&initial, &state, files, modified)?;
    let baseline = json!({
        "fixture": "storage/v1", "project_bytes": BYTES, "files": files,
        "modified_files": modified, "tool_result_bytes": output_bytes,
        "listing_bytes": edit.listing_bytes, "transfer_bytes": edit.transfer_bytes,
        "incremental": incremental,
        "initial_checkpoint_bytes": initial_bytes, "checkpoint_bytes": checkpoint_bytes,
        "checkpoint_total_ns": save_ns,
        "phases_ns": {
            "host_import": import_ns, "initial_restore": edit.restore_ns, "tool": edit.tool_ns,
            "snapshot_listing": edit.listing_ns, "snapshot_selection": edit.selection_ns,
            "snapshot_transfer": edit.transfer_ns, "snapshot_validation": edit.validation_ns,
            "checkpoint_encode": encode_ns, "checkpoint_storage": storage_ns,
            "checkpoint_reload": reload_ns, "docker_restore": restore_ns,
        },
    });
    Ok((baseline, comparison))
}
