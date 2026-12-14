use super::*;
use crate::project::{Project, SAVE, SnapshotChanges, sync::Workspace};

// The baseline probe already captured this container in full. Compare the
// second passes on the same selection without repeating the command.
impl Shell {
    pub(crate) async fn compare_transfer(
        &self,
        previous: &Project,
        full: &Project,
        full_response_bytes: usize,
    ) -> Result<serde_json::Value> {
        let paths = full.tool_paths().into_iter().map(str::to_owned).collect();
        ensure!(full.matches_selection(&paths));
        let full_request_bytes = serde_json::to_vec(&paths)?.len();
        let start = std::time::Instant::now();
        let delta = previous.transfer_for(paths)?;
        let request = delta.request()?;
        let request_bytes = request.len();
        let wire = self.transfer(SAVE, request).await?;
        let snapshot = delta.finish(&wire)?;
        let elapsed_ns = start.elapsed().as_nanos();
        ensure!(serde_json::to_vec(&snapshot)? == serde_json::to_vec(full)?);
        ensure!(request_bytes + wire.len() < full_request_bytes + full_response_bytes);
        Ok(serde_json::json!({
            "full_request_bytes": full_request_bytes, "request_bytes": request_bytes,
            "response_bytes": wire.len(), "elapsed_ns": elapsed_ns,
        }))
    }
}

#[tokio::test]
async fn incremental_transfer_matches_full_capture() -> Result<()> {
    let mut shell = Shell::default();
    let result = compare(&mut shell).await;
    crate::finish(result, shell.close().await)
}

async fn compare(shell: &mut Shell) -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("project Ω");
    let account = tmp.path().join("account");
    fs::create_dir(&root)?;
    fs::create_dir(&account)?;
    fs::write(root.join(".onetoolignore"), "ignored.txt\n")?;
    fs::write(root.join("old.txt"), b"same")?;
    fs::write(root.join("remove.txt"), b"gone")?;
    fs::write(root.join("mode.txt"), vec![0x80; 512 * 1024])?;
    let mut workspace = Workspace::bind(&root, &account)?;
    let mut project = Project::default();
    workspace.begin(&mut project)?;
    let before = project.clone();
    let command = "printf edit > old.txt && rm remove.txt && chmod +x mode.txt && printf new > 'λ.txt' && printf secret > ignored.txt";
    let result = shell
        .code(command, &mut project, 30, Some(&workspace))
        .await?;
    ensure!(result.success && result.changed);
    ensure!(
        project.changes_since(&before)
            == SnapshotChanges {
                added: 1,
                modified: 2,
                removed: 1
            }
    );
    ensure!(project.manifest("ignored.txt")?.is_none());
    ensure!(project.manifest("old.txt")?.as_deref() == Some("edit"));
    ensure!(serde_json::to_value(&project)?["mode.txt"][1] == true);
    ensure!(project.manifest("λ.txt")?.as_deref() == Some("new"));
    let paths = workspace.select_paths(serde_json::from_slice(
        &shell.transfer(SAVE, serde_json::to_vec("list")?).await?,
    )?)?;
    let full = shell.transfer(SAVE, serde_json::to_vec(&paths)?).await?;
    let control: Project = serde_json::from_slice(&full)?;
    ensure!(serde_json::to_vec(&control)? == serde_json::to_vec(&project)?);
    let delta = before.transfer_for(paths)?;
    let wire = shell.transfer(SAVE, delta.request()?).await?;
    ensure!(serde_json::to_vec(&delta.finish(&wire)?)? == serde_json::to_vec(&control)?);
    eprintln!("mixed snapshot full={} actual={}", full.len(), wire.len());
    ensure!(wire.len() < 1024, "unchanged mode-only payload was resent");
    let result = shell.code(":", &mut project, 30, Some(&workspace)).await?;
    ensure!(result.success && !result.changed);
    let saved = serde_json::to_vec(&project)?;
    // Each body fits individually, but adding it to the reused data must fail.
    let oversized = shell
        .code(
            "truncate -s 8388608 extra.txt",
            &mut project,
            30,
            Some(&workspace),
        )
        .await;
    ensure!(oversized.is_err() && serde_json::to_vec(&project)? == saved);
    let recovery = shell
        .code("rm extra.txt", &mut project, 30, Some(&workspace))
        .await?;
    ensure!(recovery.success && !recovery.changed);
    ensure!(
        shell
            .code("ln mode.txt link.txt", &mut project, 30, Some(&workspace))
            .await
            .is_err()
    );
    ensure!(serde_json::to_vec(&project)? == saved);
    ensure!(fs::read(root.join("old.txt"))? == b"same" && root.join("remove.txt").exists());
    Ok(())
}
