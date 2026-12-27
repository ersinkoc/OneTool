//! Command-line options shared by quick and named coding sessions.
use super::{Limits, Policy, WorkingMode};
use crate::limits::PROMPT_BYTES;
use anyhow::{Result, ensure};
use std::path::PathBuf;

pub(super) fn validate(prompt: &str) -> Result<()> {
    ensure!(
        !prompt.trim().is_empty() && prompt.len() <= PROMPT_BYTES && !prompt.contains('\0'),
        "each prompt must be 1–{PROMPT_BYTES} bytes of nonempty text"
    );
    Ok(())
}

#[derive(clap::Args)]
#[command(after_help = "Examples:
  session calculator
  session calculator --resume 'Add tests and run them.'
  session demo --file tasks.md
  session trial --isolated --file tasks.md --export ./trial

No prompt: interactive, one prompt per line, /exit to save and quit.
New synchronized sessions ask before writing here. See --mode and --publish.
Use --isolated for a blank project. Code runs offline in Docker. Prompts, results
and files are saved locally. Never include secrets. Export only to a new directory.")]
pub struct Options {
    /// A local session name (letters, digits, hyphens and underscores)
    pub(super) name: String,
    /// Reopen the last saved checkpoint and continue unfinished work
    #[arg(long)]
    pub(super) resume: bool,
    /// A single prompt; omit to enter interactive mode
    pub(super) prompt: Option<String>,
    #[command(flatten)]
    pub(super) input: Input,
}

#[derive(clap::Args)]
pub struct Quick {
    /// Name the new project (default: generated and printed)
    #[arg(long, conflicts_with = "resume")]
    pub(super) name: Option<String>,
    /// Continue a saved project, including any unfinished queue
    #[arg(long, value_name = "NAME")]
    pub(super) resume: Option<String>,
    /// A single quoted task; omit to enter interactive mode
    #[arg(value_parser = quick_prompt)]
    pub(super) prompt: Option<String>,
    #[command(flatten)]
    pub(super) input: Input,
}

// With root options present, clap otherwise treats e.g. `--name demo logout`
// as a task to send to the provider rather than a misplaced command.
fn quick_prompt(text: &str) -> Result<String> {
    use clap::Subcommand;
    ensure!(
        !crate::Action::has_subcommand(text),
        "put the subcommand before its options"
    );
    validate(text)?;
    Ok(text.to_owned())
}

impl From<Quick> for Options {
    fn from(quick: Quick) -> Self {
        let resume = quick.resume.is_some();
        let name = quick
            .resume
            .or(quick.name)
            .unwrap_or_else(|| format!("work-{:08x}", uuid::Uuid::new_v4().as_fields().0));
        Self {
            name,
            resume,
            prompt: quick.prompt,
            input: quick.input,
        }
    }
}

pub async fn run(
    options: Options,
    http: &reqwest::Client,
    login: &super::Login,
    shell: &mut super::Shell,
) -> Result<()> {
    use crate::progress::{LEVEL, Level};
    let level = if options.input.quiet {
        Level::Quiet
    } else if options.input.verbose {
        Level::Verbose
    } else {
        Level::Normal
    };
    LEVEL
        .scope(level, super::run_session(options, http, login, shell))
        .await
}

pub(super) fn queue(
    file: Option<PathBuf>,
    prompt: Option<String>,
) -> Result<std::collections::VecDeque<String>> {
    match file {
        Some(path) => super::chain(&path),
        None => Ok(prompt.into_iter().collect()),
    }
}

#[derive(clap::Args)]
pub(super) struct Input {
    #[command(flatten)]
    pub(super) config: super::budget::config::Sources,
    /// Never prompt or enter chat. Stop with exit 3 if publication needs approval.
    #[arg(long, conflicts_with = "interactive")]
    pub(super) non_interactive: bool,
    /// Hide routine progress and tool previews, not approvals, outcomes or errors
    #[arg(short, long, conflicts_with = "verbose")]
    pub(super) quiet: bool,
    /// Add request sizes and verification details on stderr (does not enable tool previews)
    #[arg(short, long)]
    pub(super) verbose: bool,
    /// One v1 task result on stdout (one task only; ask holds edits without prompting)
    #[arg(long, conflicts_with_all = ["jsonl", "interactive", "export"])]
    pub(super) json: bool,
    /// Ordered v1 session events on stdout (queues allowed; ask holds edits without prompting)
    #[arg(long, conflicts_with_all = ["interactive", "export"])]
    pub(super) jsonl: bool,
    /// Saved mode: edit (default, asks before sync), read-only ask/plan/review, or auto
    #[arg(long, value_enum)]
    pub(super) mode: Option<WorkingMode>,
    /// Explicit policy selects auto unless --mode is given. Edit permits ask or never. Saved across resume; use never for a project copy without write-back.
    #[arg(long, value_enum, conflicts_with = "isolated")]
    pub(super) publish: Option<Policy>,
    /// Work on this file or directory of a large project; repeat for more. Saved across resume; --only . selects everything again
    #[arg(long, value_name = "PATH", conflicts_with = "isolated")]
    pub(super) only: Vec<String>,
    /// Start empty and never sync to this directory. Use --export for a copy.
    #[arg(long, conflicts_with = "resume")]
    pub(super) isolated: bool,
    /// Stay at the prompt after the initial task or queue. Use /export there.
    #[arg(short, long, conflicts_with = "export")]
    pub(super) interactive: bool,
    /// UTF-8 prompt chain separated by lines containing only ---
    #[arg(long, conflicts_with = "prompt")]
    pub(super) file: Option<PathBuf>,
    /// Print the last delivered task result from --resume without continuing the session
    #[arg(long, value_enum, requires = "resume", conflicts_with_all = [
        "prompt", "file", "publish", "mode", "interactive", "json", "jsonl", "export", "only"
    ])]
    pub(super) export_result: Option<super::automation::Export>,
    /// Save a copy of the project to a new directory
    #[arg(long)]
    pub(super) export: Option<PathBuf>,
    /// Model ID for a new session (default: first listed)
    #[arg(short, long, conflicts_with = "resume")]
    pub(super) model: Option<String>,
    /// Reasoning effort for a new session
    #[arg(short,long,conflicts_with="resume",value_parser=["none","minimal","low","medium","high","xhigh"])]
    pub(super) effort: Option<String>,
    #[command(flatten)]
    pub(super) limits: Limits,
}
