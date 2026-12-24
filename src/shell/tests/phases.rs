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

pub(crate) struct ScaleEdit {
    pub output: String,
    pub request_bytes: usize,
    pub response_bytes: usize,
    pub snapshot_ns: u128,
}

impl Shell {
    // The full-capture control below deliberately does not use digest reuse.
    // Here measure the synchronized second pass, including listing both ways.
    pub(crate) async fn apply_scale_edit(
        &mut self,
        command: &str,
        project: &mut Project,
        workspace: &Workspace,
    ) -> Result<ScaleEdit> {
        let result = self.execute(command, 30).await?;
        ensure!(result.success, "scale edit failed");
        let start = Instant::now();
        let query = serde_json::to_vec("list")?;
        let query_bytes = query.len();
        let listing = self.transfer(SAVE, query).await?;
        let paths = workspace.select_paths(serde_json::from_slice(&listing)?)?;
        ensure!(project.matches_selection(&paths));
        let transfer = project.transfer_for(paths)?;
        let request = transfer.request()?;
        let request_bytes = query_bytes + request.len();
        let data = self.transfer(SAVE, request).await?;
        *project = transfer.finish(&data)?;
        Ok(ScaleEdit {
            snapshot_ns: start.elapsed().as_nanos(),
            output: result.output,
            request_bytes,
            response_bytes: listing.len() + data.len(),
        })
    }

    // Older kernels do not expose memory.peak. Never substitute a point
    // sample or the configured maximum for an observed high-water mark.
    pub(crate) async fn scale_peak(&mut self) -> Result<Option<u64>> {
        let probe = self
            .execute_output(
                r#"
            cd /sys/fs/cgroup || exit 1
            if test -r memory.peak; then
                test "$(cat memory.max)" = 1073741824 || exit 1
                read -r quota period < cpu.max && test "$quota" = "$period" || exit 1
                cat memory.peak
            fi
        "#,
                30,
                super::super::LIMIT,
            )
            .await?;
        ensure!(
            probe.status.success() && !probe.truncated,
            "invalid cgroup budget"
        );
        if probe.stdout.is_empty() {
            return Ok(None);
        }
        let peak = probe.stdout.trim().parse()?;
        ensure!((1..=1073741824).contains(&peak));
        Ok(Some(peak))
    }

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
