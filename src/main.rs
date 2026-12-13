mod agent;
mod api;
mod auth;
mod shell;

use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, Subcommand};
use std::{path::PathBuf, time::Duration};
use tokio::time::timeout;

#[derive(Parser)]
#[command(version, about = "OneTool — one automatic, isolated Bash tool")]
struct Cli {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Continue with ChatGPT in your browser
    Login,
    /// Revoke the session and remove local tokens
    Logout,
    /// List ChatGPT models for this account
    Models,
    /// Run one task; print the answer to stdout
    Run {
        /// Model slug from `onetool models` (default: first listed)
        #[arg(short, long)]
        model: Option<String>,
        /// Reasoning effort (default: model default)
        #[arg(short, long, value_parser=["none","minimal","low","medium","high","xhigh"])]
        effort: Option<String>,
        /// Optional directory of non-secret input files to expose read-only
        #[arg(long)]
        source: Option<PathBuf>,
        prompt: String,
    },
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let action = Cli::parse().action;
    let http = reqwest::Client::builder()
        .user_agent(concat!("OneTool/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(40))
        .timeout(Duration::from_secs(120))
        .build()?;
    let mut shell = shell::Shell::default();
    let result = tokio::select! {
        _ = tokio::signal::ctrl_c() => Err(anyhow::anyhow!("cancelled")),
        r = timeout(Duration::from_secs(900),execute(action,&http,&mut shell)) => r.context("session deadline reached").and_then(|done|done),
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
    let mut login = auth::Login::open()?;
    match action {
        Action::Login => login.sign_in(http).await,
        Action::Logout => login.logout(http).await,
        Action::Models => {
            for model in api::models(http, login.access(http).await?).await? {
                println!("{model}");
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
                !prompt.trim().is_empty() && prompt.len() <= 16384,
                "expected a prompt of 1–16384 bytes"
            );
            let bearer = login.access(http).await?;
            let model = match model {
                Some(m) if api::valid_slug(&m) => m,
                Some(_) => bail!("invalid model slug"),
                None => api::models(http, bearer)
                    .await?
                    .into_iter()
                    .next()
                    .context("no available ChatGPT models")?,
            };
            shell.source = source;
            let agent = agent::Agent::new(model, effort, prompt);
            let text = run_task(agent, shell, async |request| {
                api::respond(http, login.access(http).await?, request).await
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
    mut respond: impl AsyncFnMut(&serde_json::Value) -> Result<Vec<serde_json::Value>>,
) -> Result<String> {
    for _ in 0..24 {
        let response = respond(&agent.request()?).await?;
        match agent.accept(response)? {
            agent::Step::Answer(text) => return Ok(text),
            agent::Step::Bash { id, command } => {
                let output = shell.run(&command).await?;
                agent.result(id, output);
            }
        }
    }
    bail!("turn limit reached without a final answer")
}
