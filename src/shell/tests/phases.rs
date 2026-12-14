//! Test-only boundaries for the two SAVE passes inside Shell::code.
use super::Shell;
use crate::project::{Project, SAVE, sync::Workspace};
use anyhow::{Result, ensure};
use std::time::Instant;

pub(crate) struct MeasuredEdit {
    pub project: Project,
    pub output: String,
    pub restore_ns: u128,
    pub tool_ns: u128,
    pub listing_ns: u128,
    pub selection_ns: u128,
    pub transfer_ns: u128,
    pub validation_ns: u128,
    pub listing_bytes: usize,
    pub transfer_bytes: usize,
}

impl Shell {
    // Use the normal coding container and bounded transports. The session test
    // independently checks this split against the ordinary snapshot path.
    pub(crate) async fn measure_edit(
        &mut self,
        project: &Project,
        workspace: &Workspace,
    ) -> Result<MeasuredEdit> {
        let edit = self.measure_command(
            project, workspace,
            "test \"$(cat note.txt)\" = one && printf two > note.txt && printf skip > ignored.txt",
            Some("ignored.txt"),
        ).await?;
        ensure!(edit.project.tool_paths() == ["note.txt"]);
        ensure!(edit.project.changes_since(project).modified == 1);
        Ok(edit)
    }

    pub(crate) async fn measure_restore(&mut self, project: &Project) -> Result<u128> {
        ensure!(self.container.is_none(), "restore requires a new container");
        let start = Instant::now();
        self.restore(project).await?;
        Ok(start.elapsed().as_nanos())
    }

    pub(crate) async fn measure_command(
        &mut self,
        project: &Project,
        workspace: &Workspace,
        command: &str,
        ignored: Option<&str>,
    ) -> Result<MeasuredEdit> {
        let restore_ns = self.measure_restore(project).await?;
        let restored = Instant::now();
        let result = self.execute(command, 30).await?;
        let executed = Instant::now();
        ensure!(result.success, "fixture edit failed");

        let listing = self.transfer(SAVE, serde_json::to_vec("list")?).await?;
        let listed = Instant::now();
        let names: Vec<String> = serde_json::from_slice(&listing)?;
        let count = names.len();
        if let Some(path) = ignored {
            ensure!(count == 2 && names.iter().any(|p| p == path));
        }
        let paths = workspace.select_paths(names)?;
        ensure!(paths.len() + usize::from(ignored.is_some()) == count);
        let selected = Instant::now();
        let data = self.transfer(SAVE, serde_json::to_vec(&paths)?).await?;
        let transferred = Instant::now();
        let next: Project = serde_json::from_slice(&data)?;
        next.validate()?;
        ensure!(next.matches_selection(&paths));
        let validated = Instant::now();
        Ok(MeasuredEdit {
            project: next,
            output: result.output,
            restore_ns,
            tool_ns: (executed - restored).as_nanos(),
            listing_ns: (listed - executed).as_nanos(),
            selection_ns: (selected - listed).as_nanos(),
            transfer_ns: (transferred - selected).as_nanos(),
            validation_ns: (validated - transferred).as_nanos(),
            listing_bytes: listing.len(),
            transfer_bytes: data.len(),
        })
    }
}
