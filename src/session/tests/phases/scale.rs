//! Account-free capacity probe: exercise the supported import, incremental edit,
//! checkpoint, cold resume and guarded write, not the experimental object store.
use super::{Session, Shell, Workspace, measure_save, write_json};
use crate::{project::SnapshotChanges, session::tests::bash};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{fs, path::Path, time::Instant};

const FILE_BYTES: usize = 2048;
const MEDIUM: usize = 1024;
const LARGE: usize = 4096;
const TARGET: &str = "part000/module00000.py";
const EDIT: &str = "sed -i 's/^value = 0$/value = 1/' part000/module00000.py";

// Keep only one file in memory while building the fixture. The index and
// content are independent of directory traversal order and host line endings.
fn populate(root: &Path, indices: std::ops::Range<usize>) -> Result<()> {
    for i in indices {
        let parent = root.join(format!("part{:03}", i / 128));
        if i % 128 == 0 {
            fs::create_dir(&parent)?;
        }
        let mut data = format!("value = {i}\n# ").into_bytes();
        data.resize(FILE_BYTES - 1, b'x');
        data.push(b'\n');
        fs::write(parent.join(format!("module{i:05}.py")), data)?;
    }
    Ok(())
}

#[tokio::test]
async fn medium() -> Result<()> {
    run("medium", MEDIUM).await
}

#[tokio::test]
async fn large() -> Result<()> {
    run("large", LARGE).await
}

async fn run(task: &str, files: usize) -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let host = tmp.path().join("project Ω");
    let dir = tmp.path().join("session-scale");
    fs::create_dir(&host)?;
    populate(&host, 0..files)?;
    let mut shell = Shell::default();
    let attempt = measure(&mut shell, &host, &dir, files).await;
    let mut row = crate::finish(attempt, shell.close().await)?;
    tmp.close()?;
    row["task"] = json!(task);
    eprintln!("SCALE {row}");
    Ok(())
}

async fn measure(shell: &mut Shell, host: &Path, dir: &Path, files: usize) -> Result<Value> {
    let mut state = Session::new("demo".into(), None, ["Edit fixture".into()].into())?;
    state.create(dir)?;
    let path = dir.join("state.json");
    let empty_bytes = fs::metadata(&path)?.len();
    let mut workspace = Workspace::bind(host, dir)?;
    let start = Instant::now();
    workspace.begin(&mut state.project)?;
    let import_ns = start.elapsed().as_nanos();
    ensure!(state.project.tool_paths().len() == files);
    let original_digest = crate::session::verify::digest(&state.project)?;
    state.workspace = Some(workspace);
    state.review = None;
    state.begin_context()?;
    state.start_plan();
    state.save(dir)?;
    let initial_bytes = fs::metadata(&path)?.len();
    state.agent.accept(bash("edit", EDIT).items)?;
    shell.measure_restore(&state.project).await?;
    let first_action_ns = start.elapsed().as_nanos();
    let result = shell
        .apply_scale_edit(
            EDIT,
            &mut state.project,
            state.workspace.as_ref().context("missing workspace")?,
        )
        .await?;
    state.edited_context()?;
    state.agent.result("edit".into(), result.output);
    let (checkpoint_ns, _, _) = measure_save(dir, &state)?;
    let checkpoint_bytes = fs::metadata(&path)?.len();
    let edit_peak = shell.scale_peak().await?;
    shell.close().await?;
    let turns = state.agent.turns;
    drop(state.project);
    drop(state.workspace);

    let reload = Instant::now();
    let mut restored = Session::load(dir)?;
    let reload_ns = reload.elapsed().as_nanos();
    let restore_ns = shell.measure_restore(&restored.project).await?;
    let resume_ns = reload.elapsed().as_nanos();
    ensure!(restored.agent.turns == turns);
    let workspace = restored
        .workspace
        .as_mut()
        .context("missing restored baseline")?;
    workspace.check(host, dir)?;
    let before = workspace.baseline().context("missing original")?;
    ensure!(
        restored.project.changes_since(before)
            == SnapshotChanges {
                modified: 1,
                ..Default::default()
            }
    );
    // Verify the actual new container, not just the decoded checkpoint.
    let check = shell
        .code(
            "python3 -B -c 'from part000.module00000 import value; assert value == 1'",
            &mut restored.project,
            30,
            Some(workspace),
        )
        .await?;
    ensure!(check.success && !check.changed);
    let resume_peak = shell.scale_peak().await?;
    let backup = dir.join("before-1.json");
    let published = workspace.publish(&restored.project, |baseline| {
        write_json(dir, "before-1.json", baseline)
    })?;
    let total_ns = start.elapsed().as_nanos();
    ensure!(published.is_some() && !workspace.pending());

    // Independent controls outside the clock: all original bytes, all current
    // host files and the one intended change must agree after publication.
    let original: crate::project::Project = serde_json::from_slice(&fs::read(&backup)?)?;
    ensure!(crate::session::verify::digest(&original)? == original_digest);
    let (current, project_bytes) = Workspace::preview(host, dir)?;
    ensure!(project_bytes == files * FILE_BYTES && current.tool_paths().len() == files);
    ensure!(current.changes_since(&restored.project) == SnapshotChanges::default());
    ensure!(
        current.changes_since(&original)
            == SnapshotChanges {
                modified: 1,
                ..Default::default()
            }
    );
    let old = original
        .manifest(TARGET)?
        .context("missing original module")?;
    ensure!(
        old.starts_with("value = 0\n")
            && current.manifest(TARGET)? == Some(old.replacen('0', "1", 1))
    );
    let backup_bytes = fs::metadata(backup)?.len();
    let retained_bytes = checkpoint_bytes + backup_bytes;
    let written_bytes = empty_bytes + initial_bytes + retained_bytes + u64::try_from(FILE_BYTES)?;
    let peak = edit_peak.zip(resume_peak).map(|(a, b)| a.max(b));
    Ok(json!({
        "fixture": "scale/v1", "image": crate::shell::DEV_IMAGE,
        "project_files": files, "project_bytes": project_bytes,
        "checkpoint_bytes": checkpoint_bytes, "backup_bytes": backup_bytes,
        "retained_bytes": retained_bytes, "written_bytes": written_bytes,
        "snapshot_request_bytes": result.request_bytes, "snapshot_response_bytes": result.response_bytes,
        "container_peak_bytes": peak, "import_ns": import_ns, "first_action_ns": first_action_ns,
        "snapshot_ns": result.snapshot_ns, "checkpoint_ns": checkpoint_ns, "reload_ns": reload_ns,
        "restore_ns": restore_ns, "resume_ns": resume_ns, "total_ns": total_ns,
    }))
}

#[test]
fn reject_oversized_trees_without_partial_import() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let host = tmp.path().join("project");
    let account = tmp.path().join("account");
    fs::create_dir(&host)?;
    fs::create_dir(&account)?;
    let mut workspace = Workspace::bind(&host, &account)?;
    let mut snapshot = crate::project::Project::default();
    let reject = |workspace: &mut Workspace,
                  snapshot: &mut crate::project::Project,
                  message: &str|
     -> Result<()> {
        let error = workspace
            .begin(snapshot)
            .err()
            .context("oversized input accepted")?;
        ensure!(
            error.to_string().contains(message),
            "unexpected failure: {error}"
        );
        ensure!(!workspace.pending() && snapshot.tool_paths().is_empty());
        Ok(())
    };
    let file = host.join("payload");
    fs::File::create(&file)?.set_len(8 * 1024 * 1024 + 1)?;
    reject(&mut workspace, &mut snapshot, "1 eligible files, 8.1 MiB")?;
    fs::remove_file(file)?;
    // 4,097 tiny files isolate the count guard from the byte guard.
    for i in 0..=LARGE {
        fs::write(host.join(format!("tiny{i}")), b"x")?;
    }
    reject(&mut workspace, &mut snapshot, "4,097 eligible files")?;
    ensure!(fs::read_dir(&host)?.count() == LARGE + 1);
    tmp.close()?;
    Ok(())
}

// Roadmap experiments only. Grow one tree in place; the production scanner
// must stop on file 4,097, before either oversized tree reaches Docker.
#[test]
fn reject_experimental_sizes() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let host = tmp.path().join("project");
    let account = tmp.path().join("account");
    fs::create_dir(&host)?;
    fs::create_dir(&account)?;
    let mut workspace = Workspace::bind(&host, &account)?;
    let mut snapshot = crate::project::Project::default();
    let mut start = 0;
    for files in [16_384, 65_536] {
        populate(&host, start..files)?;
        let error = workspace
            .begin(&mut snapshot)
            .err()
            .context("unsupported project imported")?;
        ensure!(
            error.to_string().contains("The limit is 4,096 files"),
            "unexpected failure: {error}"
        );
        ensure!(!workspace.pending() && snapshot.tool_paths().is_empty());
        eprintln!(
            "Rejected {files} files / {} bytes before Docker",
            files * FILE_BYTES
        );
        start = files;
    }
    tmp.close()?;
    Ok(())
}
