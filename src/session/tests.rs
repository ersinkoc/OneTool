use super::{Limits, Session, chain};
use crate::{project::Project, shell::Shell};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::fs;

fn answer(text: &str) -> Vec<Value> {
    vec![
        json!({"role":"assistant","type":"message","content":[{"type":"output_text","text":text}]}),
    ]
}

fn bash(id: &str, command: &str) -> Vec<Value> {
    vec![
        json!({"type":"function_call","namespace":"shell","name":"bash","arguments":json!({"command":command}).to_string(),"call_id":id}),
    ]
}

#[test]
fn quick_cli_accepts_prompts_and_rejects_mixed_modes() {
    use clap::Parser;
    for args in [
        vec![],
        vec!["build a calculator"],
        vec!["--name", "demo", "-i", "--file", "tasks.md"],
        vec!["--resume", "demo", "add tests"],
        vec!["--model", "demo", "--effort", "low", "--", "-task"],
        vec!["session", "demo", "--resume", "-i"],
    ] {
        crate::Cli::try_parse_from(["onetool"].into_iter().chain(args))
            .unwrap_or_else(|e| panic!("{e}"));
    }
    for args in [
        "--name a --resume b",
        "--resume a --model b",
        "--file tasks.md extra",
        "--turns 0",
        "--name a logout",
        "-i --export out",
        "--resume a --effort high",
    ] {
        assert!(
            crate::Cli::try_parse_from(["onetool"].into_iter().chain(args.split_whitespace()))
                .is_err(),
            "{args}"
        );
    }
}

#[test]
fn session_cli_rejects_ambiguous_or_unbounded_work() {
    use clap::Parser;
    for args in [
        "demo --file prompts.md extra",
        "demo --resume --model other",
        "demo --turns 0",
        "demo --context-kib 0",
        "demo --command-seconds 601",
    ] {
        assert!(
            crate::Cli::try_parse_from(
                ["onetool", "session"]
                    .into_iter()
                    .chain(args.split_whitespace())
            )
            .is_err(),
            "{args}"
        );
    }
}

#[tokio::test]
async fn chain_resumes_failed_test_fixes_build_and_exports() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let tasks = dir.join("tasks.md");
    fs::write(&tasks, "Create a Rust library\r\n---\r\nVerify its API\r\n")?;
    let mut session = Session::new("demo".into(), None, chain(&tasks)?)?;
    let mut shell = Shell::default();
    let mut limits = Limits {
        turns: 1,
        command_seconds: 30,
        context_kib: 64,
    };
    let failed=session.task(dir,&mut shell,&limits,async |req| {
        ensure!(!req.to_string().contains("Verify its API"),"future task leaked");
        Ok(bash("create",r#"cargo init --lib --vcs none --name calc && echo 'pub fn sum() -> i32 { 41 } #[test] fn check(){ assert_eq!(sum(),42); }' > src/lib.rs && cargo test"#))
    }).await;
    shell.close().await?;
    assert!(failed.unwrap_err().to_string().contains("turn budget"));
    drop(session);
    let mut restored = Session::load(dir)?;
    assert_eq!(restored.pending.len(), 1);
    assert!(restored.next(dir)?);
    limits.turns = 3;
    let fixed = restored
        .task(dir, &mut shell, &limits, async |request| {
            let last = request["input"]
                .as_array()
                .and_then(|i| i.last())
                .context("no history")?;
            let out = last["output"].as_str().context("missing output")?;
            if last["call_id"] == "create" {
                ensure!(out.contains("FAILED"), "expected failing test: {out}");
                return Ok(bash("fix", "sed -i 's/41/42/' src/lib.rs && cargo test"));
            }
            ensure!(
                last["call_id"] == "fix" && out.contains("1 passed"),
                "test not fixed: {out}"
            );
            Ok(answer("Rust test passes"))
        })
        .await;
    shell.close().await?;
    assert_eq!(fixed?, "Rust test passes");
    let mut second = Session::load(dir)?;
    assert!(second.next(dir)?);
    let checked = second
        .task(dir, &mut shell, &limits, async |request| {
            let history = request["input"].to_string();
            ensure!(
                history.contains("Rust test passes") && history.contains("Verify its API"),
                "lost prior history"
            );
            if history.contains("checked API") {
                return Ok(answer("verified"));
            }
            Ok(bash(
                "verify",
                "cargo test && echo checked-API | tr '-' ' '",
            ))
        })
        .await;
    shell.close().await?;
    assert_eq!(checked?, "verified");
    let mut done = Session::load(dir)?;
    assert!(!done.next(dir)?);
    assert_eq!(done.completed, 2);
    done.project.export(&dir.join("result"))?;
    assert!(fs::read_to_string(dir.join("result/src/lib.rs"))?.contains("{ 42 }"));
    assert!(!dir.join("result/target").exists());
    Ok(())
}

#[tokio::test]
async fn compaction_is_bounded_and_preserves_task_and_pairs() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let mut state = Session::new(
        "demo".into(),
        None,
        ["original goal".into(), "current task".into()].into(),
    )?;
    state.completed = 1;
    state.active = None;
    state.next(dir)?;
    for cycle in 0..3 {
        for n in 0..8 {
            let id = format!("{cycle}-{n}");
            state.agent.accept(bash(&id, "echo demo"))?;
            state.agent.result(id, "Ω".repeat(4000));
        }
        state.save(dir)?;
        let request = state
            .request(dir, 65536, async |summary| {
                ensure!(
                    summary.get("tools").is_none() && serde_json::to_vec(summary)?.len() <= 65536,
                    "bad summary request"
                );
                if cycle > 0 {
                    ensure!(
                        summary.to_string().contains("saved notes"),
                        "lost earlier summary"
                    );
                }
                Ok(answer("saved notes"))
            })
            .await?;
        assert!(serde_json::to_vec(&request)?.len() < 65536);
        assert_eq!(request["input"][0]["content"], "original goal");
        assert!(
            request["input"][1]["content"]
                .as_str()
                .is_some_and(|s| s.contains("saved notes"))
        );
        assert_eq!(request["input"][2]["content"], "current task");
        let items = request["input"].as_array().context("missing input")?;
        assert!(items.len() > 4);
        for pair in items[3..].chunks(2) {
            assert_eq!(pair[0]["type"], "function_call");
            assert_eq!(pair[0]["call_id"], pair[1]["call_id"]);
        }
        state = Session::load(dir)?;
        assert_eq!(state.agent.assembled()?, request);
        assert!(dir.join(format!("history-{cycle}.json")).exists());
    }
    Ok(())
}

#[tokio::test]
async fn invalid_compaction_cannot_execute_or_replace_saved_history() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut session = Session::new("demo".into(), None, ["goal".into()].into())?;
    session.agent.turns.push_back(vec![
        json!({"role":"assistant","content":"x".repeat(70000)}),
    ]);
    session.save(tmp.path())?;
    let before = session.agent.assembled()?;
    let error = session
        .request(tmp.path(), 65536, async |_| Ok(bash("invalid", "false")))
        .await;
    assert!(error.is_err());
    assert_eq!(Session::load(tmp.path())?.agent.assembled()?, before);
    Ok(())
}

#[tokio::test]
async fn repl_resumes_paused_queue_then_accepts_follow_ups() -> Result<()> {
    use super::repl::{Event, command};
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let dir = root.join("session-demo");
    fs::create_dir(&dir)?;
    let file = root.join("tasks Ω.md");
    fs::write(&file, "first\r\n---\r\nsecond\r\n")?;
    let Some(Event::Tasks(tasks)) = command(&format!("/tasks {}", file.display()), root, None)?
    else {
        anyhow::bail!("expected a queue")
    };
    let mut session = Session::new("demo".into(), None, tasks)?;
    session.save(&dir)?;
    let mut shell = Shell::default();
    let limits = Limits {
        turns: 2,
        command_seconds: 30,
        context_kib: 64,
    };
    let error = session
        .drain("demo", &dir, &mut shell, &limits, async |req| {
            if req["input"][0]["content"] == "first" && !req.to_string().contains("second") {
                return Ok(answer("first done"));
            }
            anyhow::bail!("provider interrupted")
        })
        .await
        .unwrap_err();
    assert!(error.to_string().contains("interrupted"));
    let Some(Event::Resume(name, mut restored)) = command("/resume demo", root, None)? else {
        anyhow::bail!("expected a checkpoint")
    };
    assert_eq!(name, "demo");
    assert_eq!(restored.completed, 1);
    assert_eq!(restored.active.as_deref(), Some("second"));
    assert!(restored.enqueue(["replace".into()].into()).is_err());
    restored
        .drain(&name, &dir, &mut shell, &limits, async |req| {
            ensure!(
                req["input"][1]["content"] == "first done"
                    && req["input"][2]["content"] == "second",
                "lost history"
            );
            Ok(answer("second done"))
        })
        .await?;
    let Some(Event::Tasks(next)) = command("follow up", root, Some(&restored))? else {
        anyhow::bail!("expected follow up")
    };
    restored.enqueue(next)?;
    restored
        .drain(&name, &dir, &mut shell, &limits, async |req| {
            ensure!(
                req["input"][3]["content"] == "second done"
                    && req["input"][4]["content"] == "follow up",
                "wrong task order"
            );
            Ok(answer("done"))
        })
        .await?;
    assert_eq!(Session::load(&dir)?.completed, 3);
    Ok(())
}

#[test]
fn repl_commands_stay_local() -> Result<()> {
    use super::repl::{Event, command};
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    for input in ["", "/help", "/sessions", "/status"] {
        assert!(command(input, root, None)?.is_none());
    }
    for input in ["/resume ../demo", "/tasks", "/typo", "/export somewhere"] {
        assert!(command(input, root, None).is_err());
    }
    assert!(matches!(command("/exit", root, None)?, Some(Event::Exit)));
    assert!(
        matches!(command("//work is empty",root,None)?, Some(Event::Tasks(tasks)) if tasks == ["/work is empty"])
    );
    assert_eq!(fs::read_dir(root)?.count(), 0);
    Ok(())
}

#[test]
fn rejects_empty_steps_and_malformed_checkpoint() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("state.json");
    fs::write(&path, "one\n---\n---\ntwo")?;
    assert!(chain(&path).is_err());
    assert!(Session::load(dir.path()).is_err());
    Ok(())
}

#[tokio::test]
async fn project_restores_after_container_replacement() -> Result<()> {
    let mut shell = Shell::default();
    let mut project = Project::default();
    let first=shell.code("echo 'fn main(){println!(\"hello\")}' > main.rs; ln -s /etc/passwd not_a_file; cat /sys/fs/cgroup/memory.max /sys/fs/cgroup/cpu.max",&mut project,30).await;
    shell.close().await?;
    let output = first?;
    assert!(
        output.contains("1073741824") && output.contains("100000 100000"),
        "{output}"
    );
    let second = shell
        .code(
            "test ! -e not_a_file && rustc main.rs -o hello && ./hello",
            &mut project,
            30,
        )
        .await;
    shell.close().await?;
    let output = second?;
    assert!(output.contains("stdout:\nhello"), "{output}");
    Ok(())
}
