#[cfg(test)]
mod acceptance;
mod agent;
mod api;
mod auth;
mod doctor;
mod limits;
mod locking;
mod progress;
mod project;
mod session;
mod shell;
mod stats;
mod tools;

use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, Subcommand};
use std::{path::PathBuf, time::Duration};
use tokio::time::timeout;

#[derive(Parser)]
#[command(
    version,
    about = "Code with ChatGPT in offline Docker: bash, read_file, search and apply_patch. No arguments opens the prompt.",
    args_conflicts_with_subcommands = true,
    after_help = "First sign in with onetool login and start Docker with Linux containers.
  onetool                                  Start typing; /help lists local commands
  onetool --name calc -i 'Build a Rust CLI'  Start with a task, then keep chatting
  onetool --resume calc 'Add tests'         Continue a saved project
  onetool --file tasks.md                  Run prompts separated by --- lines

New sessions ask before syncing eligible files here. Use --isolated for an
empty project without write-back. Bash runs without approvals. Prompts and tool
results go to OpenAI. For disposable tasks or read-only sharing see run --help."
)]
struct Cli {
    #[command(subcommand)]
    action: Option<Action>,
    #[command(flatten)]
    quick: session::Quick,
}

#[derive(Subcommand)]
enum Action {
    /// Check Docker, cached images, local login and this workspace without making changes
    Doctor {
        /// Check only this file or directory of a large project; repeat for more
        #[arg(long, value_name = "PATH")]
        only: Vec<String>,
    },
    /// Fingerprint or stage a filtered offline development project (no login or execution)
    Prepare(project::prepare::Options),
    /// Continue with ChatGPT in your browser
    Login,
    /// Revoke the session and remove local tokens
    Logout,
    /// List ChatGPT models for this account
    Models,
    /// Build a project over multiple prompts. Use --resume to reopen a named session.
    Session(session::Options),
    /// Run one task. The answer goes to stdout; usage and timing go to stderr.
    #[command(after_help = "Examples (arguments after the executable):
  run 'Use Bash to sum the integers from 1 to 100.'
  run --source ./src 'Count lines by file in /input.'
  run --model gpt-6.2-sol --effort low 'Use Bash to calculate 137 * 29.'

Use a model listed by the models command. No files are shared by default.
Bash runs automatically in offline Docker. Files in /tmp last for one task.
Prompts and tool results go to OpenAI. Never include secrets.
Limits: 24 turns, 15 minutes per task, 30 seconds per Bash call. Ctrl+C cancels.")]
    Run {
        /// Model ID from the models command (default: first listed)
        #[arg(short, long)]
        model: Option<String>,
        /// Reasoning effort; support and default depend on the selected model
        #[arg(short, long, value_parser=["none","minimal","low","medium","high","xhigh"])]
        effort: Option<String>,
        /// Share a read-only snapshot at /input (32 MiB, 4096 entries; skips dotfiles and links)
        #[arg(long, value_name = "DIR")]
        source: Option<PathBuf>,
        /// One quoted task, up to 16384 bytes. Use -- before a leading dash.
        prompt: String,
    },
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::process::ExitCode {
    exit_status(launch(Cli::parse()).await).into()
}

fn exit_status(result: Result<()>) -> u8 {
    match result {
        Ok(()) => 0,
        Err(error) if error.is::<session::ApprovalRequired>() => {
            eprintln!("{error:#}");
            3
        }
        Err(error) => {
            eprintln!("Error: {error:#}");
            1
        }
    }
}

async fn launch(Cli { action, quick }: Cli) -> Result<()> {
    let action = action.unwrap_or_else(|| Action::Session(quick.into()));
    let builder = reqwest::Client::builder();
    #[cfg(test)]
    let builder = builder.no_proxy();
    let http = builder
        .user_agent(concat!("OneTool/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(40))
        .timeout(Duration::from_secs(120))
        .build()?;
    let mut shell = shell::Shell::default();
    let result = tokio::select! {
        _ = tokio::signal::ctrl_c() => Err(anyhow::anyhow!("cancelled")),
        r = async {
            let deadline = if matches!(action, Action::Session(_)) { 86400 } else { 900 };
            timeout(Duration::from_secs(deadline),execute(action,&http,&mut shell)).await.context("session deadline reached")?
        } => r,
    };
    finish(result, shell.close().await)
}

fn finish<T>(task: Result<T>, cleanup: Result<()>) -> Result<T> {
    match (task, cleanup) {
        (Err(task), Err(cleanup)) => {
            Err(task.context(format!("sandbox cleanup also failed: {cleanup:#}")))
        }
        (Ok(_), Err(cleanup)) => Err(cleanup),
        (task, Ok(())) => task,
    }
}

#[test]
fn help_explains_startup_and_file_sharing() {
    for (args, terms) in [
        (vec!["onetool", "--help"], ["login", "Docker", "run --help"]),
        (
            vec!["onetool", "run", "--help"],
            ["/input", "--effort", "OpenAI"],
        ),
    ] {
        let error = Cli::try_parse_from(args).err().expect("help should exit");
        assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
        let help = error.to_string();
        for term in terms {
            assert!(help.contains(term), "missing {term}: {help}");
        }
    }
}

#[test]
fn cleanup_preserves_task_failure() {
    let error = finish::<()>(
        Err(anyhow::anyhow!("startup failed")),
        Err(anyhow::anyhow!("cleanup failed")),
    )
    .unwrap_err();
    assert_eq!(error.root_cause().to_string(), "startup failed");
    assert!(error.to_string().contains("cleanup failed"));
    assert!(finish(Ok(()), Err(anyhow::anyhow!("cleanup failed"))).is_err());
}

async fn execute(action: Action, http: &reqwest::Client, shell: &mut shell::Shell) -> Result<()> {
    match action {
        Action::Doctor { only } => doctor::run(&only).await,
        Action::Prepare(options) => options.run(),
        Action::Session(options) => session::run(options, http, &auth::Login::open()?, shell).await,
        Action::Login => auth::Login::open()?.sign_in(http).await,
        Action::Logout => auth::Login::open()?.logout(http).await,
        Action::Models => {
            for model in api::models(http, &auth::Login::open()?.access(http).await?).await? {
                println!("{}", model.describe());
            }
            Ok(())
        }
        Action::Run {
            model,
            effort,
            source,
            prompt,
        } => {
            ensure!(
                !prompt.trim().is_empty() && prompt.len() <= limits::PROMPT_BYTES,
                "expected a prompt of 1–{} bytes",
                limits::PROMPT_BYTES
            );
            let login = auth::Login::open()?;
            let bearer = login.access(http).await?;
            let model = api::select_model(http, &bearer, model.as_deref()).await?;
            shell.source = source;
            let mut agent = agent::Agent::new(model.slug, effort, prompt);
            agent.budget = model.budget;
            let text = run_task(agent, shell, async |request| {
                api::respond(http, &login.access(http).await?, request).await
            })
            .await?;
            println!(
                "{}",
                text.replace(|c: char| c.is_control() && !matches!(c, '\n' | '\t'), "")
            );
            Ok(())
        }
    }
}

async fn run_task(
    mut agent: agent::Agent,
    shell: &mut shell::Shell,
    mut respond: impl AsyncFnMut(&serde_json::Value) -> Result<api::Completion>,
) -> Result<String> {
    let mut usage = stats::Usage::default();
    let mut task = stats::Task::default();
    let mut guard = agent::LoopGuard::default();
    let result = async {
        for _ in 0..24 {
            let response = progress::watch("Model", respond(&agent.request()?)).await?;
            usage.record(&response.usage);
            match agent.accept(response.items)? {
                agent::Step::Answer(text) => return Ok(text),
                agent::Step::File { .. } | agent::Step::Invalid { .. } => {
                    bail!("disposable run only supports Bash")
                }
                agent::Step::Bash { id, command } => {
                    let mut result = shell.run(&command).await?;
                    task.record(result.success);
                    ensure!(
                        !guard.check(&command, &mut result),
                        "Bash loop without new output; try a narrower task"
                    );
                    agent.result(id, result.output);
                }
            }
        }
        bail!("turn limit reached without a final answer")
    }
    .await;
    task.report(if result.is_ok() { "answered" } else { "failed" }, &usage);
    result
}
