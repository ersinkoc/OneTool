//! Initial checkpoint selection, policy validation and pending work.
use super::*;

#[cfg(test)]
mod tests;

/// `/only` before the first task: like starting with `--only`.
pub(super) fn first_only(
    only: &mut Option<Only>,
    arg: &str,
    isolated: bool,
    cwd: &Path,
    account: &Path,
) -> Result<()> {
    let current = only.clone().unwrap_or_default();
    if arg.is_empty() {
        repl::selection((!isolated).then_some(&current));
        return Ok(());
    }
    ensure!(!isolated, "--only requires a synchronized session");
    let next = current.edit(arg)?;
    let (project, bytes) = Workspace::preview_only(cwd, account, next.clone())?;
    repl::selected(&next, Some((project.tool_paths().len(), bytes)));
    *only = Some(next);
    Ok(())
}

pub(super) enum Opening {
    Exported,
    New,
    Resume(Box<Session>),
}

pub(super) fn open(
    dir: &Path,
    name: &str,
    resume: bool,
    mode: Option<WorkingMode>,
    empty: bool,
    export: Option<&Path>,
) -> Result<Opening> {
    if resume {
        let saved = Session::load(dir)?;
        saved.check_mode(mode)?;
        if empty && let Some(dest) = export {
            saved.project.export(dest)?;
            return Ok(Opening::Exported);
        }
        Ok(Opening::Resume(Box::new(saved)))
    } else {
        ensure!(
            !dir.try_exists()?,
            "session exists; use --resume {name} or choose another name"
        );
        ensure!(
            !empty || export.is_none(),
            "start with a prompt or --file before exporting"
        );
        Ok(Opening::New)
    }
}

pub(super) struct Settings {
    pub format: automation::Format,
    pub chat: bool,
    pub selected_mode: WorkingMode,
    pub policy: Policy,
    pub sync: bool,
}

pub(super) fn validate(
    input: &Input,
    session: Option<&Session>,
    queued: usize,
    name: &str,
) -> Result<Settings> {
    let format = automation::Format::select(input.json, input.jsonl);
    format.validate(session, queued, input.publish, input.non_interactive, name)?;
    // Preserve unattended resume: a paused chain exits after draining unless -i was given.
    let chat = input.interactive
        || (format.can_prompt(input.non_interactive)
            && queued == 0
            && session
                .is_none_or(|s| !s.answer_pending && s.active.is_none() && s.pending.is_empty()));
    // Only change the implicit default for new synchronized sessions. An explicit
    // policy (including verified) keeps its existing contract unless mode is set.
    let default_mode = if input.isolated || input.publish.is_some() {
        WorkingMode::Auto
    } else {
        WorkingMode::Edit
    };
    let selected_mode = session.map_or(input.mode.unwrap_or(default_mode), |s| s.mode);
    let policy = input
        .publish
        .unwrap_or_else(|| session.map_or_else(|| selected_mode.default_policy(), |s| s.policy));
    let sync = session.map_or(!input.isolated, |s| s.workspace.is_some());
    if sync {
        selected_mode.check_policy(policy)?;
    }
    Ok(Settings {
        format,
        chat,
        selected_mode,
        policy,
        sync,
    })
}

impl Session {
    /// A new checkpoint for the selected model, not yet created on disk. A
    /// working mode other than auto starts at version 3; a synchronized
    /// project gets its policy, its baseline and the sandbox description.
    pub(super) fn start(
        model: api::Model,
        effort: Option<String>,
        queue: VecDeque<String>,
        limits: &Limits,
        workspace: Option<Workspace>,
        mode: WorkingMode,
        policy: Policy,
    ) -> Result<Self> {
        let mut state = Session::new(model.slug, effort, queue)?;
        state.agent.budget = Some(limits.budget(model.budget));
        state.workspace = workspace;
        state.mode = mode;
        state.stamp();
        if state.workspace.is_some() {
            state.set_policy(policy)?;
        }
        if let Some(workspace) = &mut state.workspace {
            workspace.begin(&mut state.project)?;
            state.review = None;
            state.agent.base["instructions"] = super::instructions(
                "Offline Debian with Rust, GCC and Python 3 (python3, or python in Bash; pytest is not installed). /work is a filtered project copy. Inspect first. Eligible regular file creations and edits are subject to the host publication policy. No deletes, renames, dotfiles or secrets. Use target/ for build output. 8 MiB project limit. No network or new packages.",
            );
        }
        state.begin_context()?;
        state.start_plan();
        Ok(state)
    }

    /// Change the selected part between tasks. The conversation stays; the
    /// next task takes a fresh snapshot. A refusal, also of a part over the
    /// project limits, leaves the checkpoint as is. Returns the files and bytes
    /// of the new part, or nothing if it is the current one.
    pub(super) fn resume_only(
        &mut self,
        only: &Only,
        dir: &Path,
        cwd: &Path,
        account: &Path,
    ) -> Result<Option<(usize, usize)>> {
        let workspace = self
            .workspace
            .as_ref()
            .context("--only requires a synchronized session")?;
        workspace.check(cwd, account)?;
        if workspace.only() == only {
            return Ok(None);
        }
        ensure!(
            self.active.is_none()
                && !self.held
                && !self.answer_pending
                && !self.sync_conflict
                && !workspace.pending(),
            "finish the current task and its sync before changing --only"
        );
        let (project, bytes) = Workspace::preview_only(cwd, account, only.clone())?;
        // Nothing is pending, so a new binding differs in the selection only.
        let mut next = Workspace::bind(cwd, account)?;
        next.select(only.clone())?;
        let before = self.workspace.replace(next);
        self.stamp();
        if let Err(error) = self.save(dir) {
            // The prompt stays open: keep what the checkpoint says.
            self.workspace = before;
            self.stamp();
            return Err(error);
        }
        Ok(Some((project.tool_paths().len(), bytes)))
    }

    /// `/only` with an argument, between tasks.
    pub(super) fn change_only(
        &mut self,
        arg: &str,
        dir: &Path,
        cwd: &Path,
        account: &Path,
    ) -> Result<()> {
        let workspace = self
            .workspace
            .as_ref()
            .context("--only requires a synchronized session")?;
        let only = workspace.only().edit(arg)?;
        let size = self.resume_only(&only, dir, cwd, account)?;
        repl::selected(&only, size);
        Ok(())
    }

    pub(super) async fn resume_work(
        &mut self,
        queue: VecDeque<String>,
        policy: Option<Policy>,
        dir: &Path,
        cwd: &Path,
        account: &Path,
        can_prompt: bool,
    ) -> Result<()> {
        if let Some(policy) = policy {
            self.workspace
                .as_ref()
                .context("--publish requires a synchronized session")?
                .check(cwd, account)?;
            ensure!(
                queue.is_empty()
                    || (self.active.is_none() && self.pending.is_empty() && !self.held),
                "resume without a new prompt before changing publication policy"
            );
            self.resume_policy(policy, dir, can_prompt).await?;
        }
        if !queue.is_empty() {
            self.enqueue(queue)?;
        }
        Ok(())
    }
}
