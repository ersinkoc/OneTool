use super::{Limits, Session, chain};
use crate::{project::Project, shell::Shell};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::fs;

pub(super) fn answer(text: &str) -> crate::api::Completion {
    crate::api::Completion {
        items: vec![
            json!({"role":"assistant","type":"message","content":[{"type":"output_text","text":text}]}),
        ],
        usage: json!({"input_tokens": 30, "output_tokens": 5}),
    }
}

fn bash(id: &str, command: &str) -> crate::api::Completion {
    crate::api::Completion {
        items: vec![
            json!({"type":"function_call","namespace":"shell","name":"bash","arguments":json!({"command":command}).to_string(),"call_id":id}),
        ],
        usage: Value::Null,
    }
}

#[test]
fn strict_tool_calls_and_legacy_checkpoint() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut session = Session::new("demo".into(), None, ["task".into()].into())?;
    let call = |name: &str, raw: &str| json!({"type":"function_call","namespace":"shell","name":name,"call_id":"id","arguments":raw});
    let valid = call("search", r#"{"query":"hello"}"#);
    let mut unfinished = valid.clone();
    unfinished["status"] = json!("in_progress");
    for items in [
        vec![unfinished],
        vec![valid.clone(), bash("another", "true").items.remove(0)],
        vec![call("unknown", "{}")],
        vec![call("search", r#"["hello"]"#)],
        vec![call("search", r#"{"query":"#)],
        vec![call("search", r#"{"query":"a\nb"}"#), valid.clone()],
    ] {
        assert!(session.agent.accept(items).is_err());
    }
    assert!(session.agent.turns.is_empty());
    session.agent.accept(vec![valid.clone()])?;
    session.agent.result("id".into(), "No matches".into());
    session.save(tmp.path())?;
    let mut restored = Session::load(tmp.path())?;
    assert!(restored.agent.accept(vec![valid.clone()]).is_err());
    assert!(restored.agent.accept(bash("id", "true").items).is_err());
    // The v1 format stores the original tool definitions alongside the history.
    let mut old = Session::new("demo".into(), None, ["task".into()].into())?;
    old.agent = crate::agent::Agent::new("demo".into(), None, "task".into());
    old.agent.accept(bash("legacy", "true").items)?;
    old.agent.result("legacy".into(), "ok".into());
    old.save(tmp.path())?;
    let mut saved = Session::load(tmp.path())?;
    assert_eq!(old.agent.assembled()?, saved.agent.assembled()?);
    assert!(!saved.agent.coding_tools());
    assert!(saved.agent.accept(vec![valid]).is_err());
    saved.agent.accept(bash("id", "pwd").items)?;
    Ok(())
}

/// Bad values in a known call are feedback for the model, never an action. The
/// saved exchange must stay readable by everything that later walks the history.
#[tokio::test]
async fn refused_calls_are_saved_and_stay_readable() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let mut session = Session::new("demo".into(), None, ["task".into()].into())?;
    let mut calls: Vec<(&str, String)> = [
        ("search", r#"{"query":"a","query":"b"}"#),
        ("search", r#"{"query":"x","extra":true}"#),
        ("search", r#"{"query":"a\nb"}"#),
        ("read_file", r#"{"path":"a","start_line":1}"#),
        ("read_file", r#"{"path":"a","start_line":1,"end_line":201}"#),
        (
            "apply_patch",
            r#"{"path":"src/lib.rs","old_text":"","new_text":"x"}"#,
        ),
        (
            "apply_patch",
            r#"{"path":"src/lib.rs","old_text":"x","new_text":"y","all":true}"#,
        ),
        ("bash", r#"{"command":" "}"#),
        ("bash", r#"{"cmd":"ls"}"#),
        ("bash", r#"{"command":"true","extra":1}"#),
    ]
    .map(|(name, raw)| (name, raw.to_owned()))
    .into();
    calls.push(("search", json!({"query":"a".repeat(513)}).to_string()));
    for path in [
        "../escape",
        "src/./file",
        "/etc/passwd",
        "C:/file",
        "src\\file",
        ".env",
        "key.pem",
        "node_modules/a",
    ] {
        let raw = json!({"path":path,"start_line":1,"end_line":2}).to_string();
        calls.push(("read_file", raw));
    }
    for (n, (name, raw)) in calls.iter().enumerate() {
        let id = format!("call-{n}");
        let item = json!({"type":"function_call","namespace":"shell","name":name,"call_id":id,"arguments":raw});
        let step = session.agent.accept(vec![item.clone()])?;
        let crate::agent::Step::Invalid {
            id: found, reason, ..
        } = step
        else {
            anyhow::bail!("not refused: {raw}")
        };
        assert_eq!(found, id);
        // The id is spent, also after a reload.
        assert!(session.agent.accept(vec![item]).is_err());
        let output = format!("Nothing ran: {reason}.");
        session.agent.result(id.clone(), output.clone());
        session.save(dir)?;
        session = Session::load(dir)?;
        let request = session
            .request(dir, 96 * 1024, async |_: &Value| unreachable!())
            .await?;
        let input = request["input"].as_array().unwrap();
        let [.., call, result] = &input[..] else {
            anyhow::bail!("missing pair")
        };
        assert_eq!(
            (&call["call_id"], &call["arguments"]),
            (&json!(id), &json!(raw))
        );
        assert_eq!(result["output"], output);
    }
    let mut shown = Vec::new();
    super::activity::history(dir, Some(&session), "", &mut shown)?;
    super::activity::history(dir, Some(&session), "1", &mut shown)?;
    let older = calls.len() - calls.iter().position(|c| c.1.contains("cmd")).unwrap();
    super::activity::history(dir, Some(&session), &older.to_string(), &mut shown)?;
    let shown = String::from_utf8(shown)?;
    assert!(shown.contains("read_file (refused)"), "{shown}");
    assert!(shown.contains("bash (refused)"), "{shown}");
    assert!(!shown.contains("(input unavailable)"), "{shown}");

    session.agent.turns.push_back(vec![
        json!({"role":"assistant","content":"x".repeat(80000)}),
    ]);
    let mut summaries = 0;
    session
        .request(dir, 64 * 1024, async |_: &Value| {
            summaries += 1;
            Ok(answer("short summary"))
        })
        .await?;
    assert_eq!(summaries, 1);
    session.save(dir)?;
    Session::load(dir)?;
    Ok(())
}

#[test]
fn quick_cli_accepts_prompts_and_rejects_mixed_modes() {
    use clap::Parser;
    for args in [
        vec![],
        vec!["build a calculator"],
        vec!["--turns", "1000", "--tool-details", "off", "test"],
        vec![
            "session",
            "draft",
            "--turns",
            "513",
            "--tool-details",
            "auto",
        ],
        vec!["--isolated", "build a calculator"],
        vec!["session", "draft", "--isolated"],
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
        "--isolated --resume a",
        "--resume a --model b",
        "--file tasks.md extra",
        "--turns 0",
        "--tool-details invalid",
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
fn session_cli_rejects_ambiguous_or_invalid_limits() {
    use clap::Parser;
    for args in [
        "demo --file prompts.md extra",
        "demo --resume --model other",
        "demo --turns 0",
        "demo --context-kib 0",
        "demo --command-seconds 601",
        "demo --isolated --agents-md",
        "demo --resume --export-result json --agents-md",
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
    // The last two conflicts come from --agents-md, not from the base arguments.
    for args in ["demo --isolated x", "demo --resume --export-result json"] {
        if let Err(error) = crate::Cli::try_parse_from(
            ["onetool", "session"]
                .into_iter()
                .chain(args.split_whitespace()),
        ) {
            panic!("{args}: {error}");
        }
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
        turns: Some(1),
        memory: false,
        agents_md: false,
        caps: Default::default(),
        tool_details: super::activity::Details::Auto,
        command_seconds: 30,
        context_kib: Some(64),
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
    limits.turns = Some(3);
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
            state.agent.accept(bash(&id, "echo demo").items)?;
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
        assert!(
            state
                .usage
                .summary()
                .contains(&format!("{} tokens", (cycle + 1) * 35))
        );
        assert!(dir.join(format!("history-{cycle}.json")).exists());
        // Archives repeat the groups that compaction kept; list each call once.
        let show = |arg: &str| -> Result<String> {
            let mut out = Vec::new();
            super::activity::history(dir, Some(&state), arg, &mut out)?;
            Ok(String::from_utf8(out)?)
        };
        let calls = (cycle + 1) * 8;
        let index = show("")?;
        assert!(!index.contains("Cannot read"), "{index}");
        assert!(show(&calls.to_string())?.contains("archived"));
        assert!(show(&(calls + 1).to_string()).is_err(), "{index}");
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
async fn compaction_archives_before_saving_and_rolls_back_a_failed_save() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut session = Session::new("demo".into(), None, ["goal".into()].into())?;
    session.agent.turns.push_back(vec![
        json!({"role":"assistant","content":"x".repeat(70000)}),
    ]);
    let before = session.agent.assembled()?;
    let input = session.agent.base["input"].clone();
    let turns = serde_json::to_value(&session.agent.turns)?;
    // A non-empty directory where the checkpoint goes makes the save fail.
    fs::create_dir(tmp.path().join("state.json"))?;
    fs::write(tmp.path().join("state.json").join("keep"), "")?;
    let error = session
        .request(tmp.path(), 65536, async |_| Ok(answer("notes")))
        .await;
    assert!(error.is_err());
    let archived: Value = serde_json::from_slice(&fs::read(tmp.path().join("history-0.json"))?)?;
    assert_eq!(archived[0], input);
    assert_eq!(archived[1], turns);
    assert_eq!(session.agent.assembled()?, before);
    assert_eq!(session.compactions, 0);
    Ok(())
}

#[tokio::test]
async fn model_request_fits_history_to_the_budget_left_after_the_workflow() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let limits = Limits {
        turns: None,
        memory: false,
        agents_md: false,
        caps: Default::default(),
        tool_details: super::activity::Details::Auto,
        command_seconds: 30,
        context_kib: None,
    };
    let fresh = || -> Result<Session> {
        let mut session = Session::new("demo".into(), None, ["goal".into()].into())?;
        session.agent.turns.push_back(vec![
            json!({"role":"assistant","content":"x".repeat(50000)}),
        ]);
        session
            .agent
            .turns
            .push_back(vec![json!({"role":"user","content":"next"})]);
        Ok(session)
    };
    let size = serde_json::to_vec(&fresh()?.agent.assembled()?)?.len();
    // History alone stays under the 4/5 compaction threshold of this budget.
    let budget = size * 5 / 4 + 8;
    let workflow = " Follow the plan.".repeat(8);
    for (text, summaries) in [("", 0), (workflow.as_str(), 1)] {
        let mut session = fresh()?;
        let base = session.agent.base["instructions"].clone();
        let mut calls = 0;
        let request = session
            .model_request(tmp.path(), &limits, text, budget, async |_| {
                calls += 1;
                Ok(answer("notes"))
            })
            .await?;
        assert_eq!(calls, summaries, "{text:?}");
        let expected = format!("{}{text}", base.as_str().context("instructions")?);
        assert_eq!(request["instructions"], expected.as_str());
    }
    Ok(())
}

#[test]
fn resume_from_the_prompt_refuses_another_policy_then_another_mode() -> Result<()> {
    use super::{Policy, WorkingMode};
    let mut saved = Session::new("demo".into(), None, ["goal".into()].into())?;
    saved.policy = Policy::Never;
    saved.mode = WorkingMode::Edit;
    let publish = "different --publish policy; reopen this session directly";
    let mode = "different --mode; reopen this session directly";
    for (requested, open, refusal) in [
        (None, WorkingMode::Edit, None),
        (Some(Policy::Never), WorkingMode::Edit, None),
        (Some(Policy::Ask), WorkingMode::Edit, Some(publish)),
        (None, WorkingMode::Auto, Some(mode)),
        (Some(Policy::Never), WorkingMode::Review, Some(mode)),
        (Some(Policy::Always), WorkingMode::Auto, Some(publish)),
    ] {
        let result = saved.check_switch(requested, None, open);
        assert_eq!(
            result.err().map(|e| e.to_string()).as_deref(),
            refusal,
            "{requested:?} {open:?}"
        );
    }
    Ok(())
}

#[test]
fn a_refused_resume_keeps_a_terminal_open_and_stops_piped_input() -> Result<()> {
    use super::repl::settle;
    let refusal = || Err(anyhow::anyhow!("different --mode"));
    assert!(settle("RESUME", Ok(()), true)? && settle("RESUME", Ok(()), false)?);
    assert!(!settle("RESUME", refusal(), true)?);
    let stopped = settle("RESUME", refusal(), false).unwrap_err();
    assert_eq!(format!("{stopped:#}"), "RESUME blocked: different --mode");
    // A session of another directory is refused before the prompt switches to it.
    let tmp = tempfile::tempdir()?;
    let (here, there) = (tmp.path().join("here"), tmp.path().join("there"));
    fs::create_dir(&here)?;
    fs::create_dir(&there)?;
    let account = tmp.path().join("account");
    fs::create_dir(&account)?;
    let mut saved = Session::new("demo".into(), None, ["goal".into()].into())?;
    saved.check_open(true, &there, &account)?;
    saved.workspace = Some(super::Workspace::bind(&here, &account)?);
    saved.check_open(false, &here, &account)?;
    let elsewhere = saved.check_open(false, &there, &account).unwrap_err();
    assert!(elsewhere.to_string().contains("original project directory"));
    assert!(saved.check_open(true, &here, &account).is_err());
    Ok(())
}

#[test]
fn an_omitted_policy_reads_back_as_the_new_session_policy() -> Result<()> {
    use super::Policy;
    let tmp = tempfile::tempdir()?;
    let session = Session::new("demo".into(), None, ["goal".into()].into())?;
    assert!(Policy::default().automatic());
    assert_eq!(session.policy, Policy::default());
    session.save(tmp.path())?;
    let saved: Value = serde_json::from_slice(&fs::read(tmp.path().join("state.json"))?)?;
    assert!(saved.get("policy").is_none());
    assert_eq!(Session::load(tmp.path())?.policy, Policy::Always);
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
        turns: Some(2),
        memory: false,
        agents_md: false,
        caps: Default::default(),
        tool_details: super::activity::Details::Auto,
        command_seconds: 30,
        context_kib: Some(64),
    };
    let error = session
        .drain(
            "demo",
            &mut Vec::new(),
            &dir,
            &mut shell,
            &limits,
            async |req| {
                if req["input"][0]["content"] == "first" && !req.to_string().contains("second") {
                    return Ok(answer("first done"));
                }
                anyhow::bail!("provider interrupted")
            },
        )
        .await
        .unwrap_err();
    assert!(error.to_string().contains("interrupted"));
    let Some(Event::Resume(name, mut restored, _owner)) = command("/resume demo", root, None)?
    else {
        anyhow::bail!("expected a checkpoint")
    };
    assert_eq!(name, "demo");
    assert_eq!(restored.completed, 1);
    assert_eq!(restored.active.as_deref(), Some("second"));
    assert!(restored.enqueue(["replace".into()].into()).is_err());
    restored
        .drain(
            &name,
            &mut Vec::new(),
            &dir,
            &mut shell,
            &limits,
            async |req| {
                ensure!(
                    req["input"][1]["content"] == "first done"
                        && req["input"][2]["content"] == "second",
                    "lost history"
                );
                Ok(answer("second done"))
            },
        )
        .await?;
    let Some(Event::Tasks(next)) = command("follow up", root, Some(&restored))? else {
        anyhow::bail!("expected follow up")
    };
    restored.enqueue(next)?;
    restored
        .drain(
            &name,
            &mut Vec::new(),
            &dir,
            &mut shell,
            &limits,
            async |req| {
                ensure!(
                    req["input"][3]["content"] == "second done"
                        && req["input"][4]["content"] == "follow up",
                    "wrong task order"
                );
                Ok(answer("done"))
            },
        )
        .await?;
    assert_eq!(Session::load(&dir)?.completed, 3);
    Ok(())
}

#[test]
fn repl_commands_stay_local() -> Result<()> {
    use super::repl::{Event, command};
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    for input in [
        "",
        "/help",
        "/sessions",
        "/checkpoints",
        "/status",
        "/usage",
    ] {
        assert!(command(input, root, None)?.is_none());
    }
    for input in [
        "/last",
        "/last arg",
        "/usage arg",
        "/resume ../demo",
        "/tasks",
        "/typo",
        "/export somewhere",
        "/instructions",
    ] {
        assert!(command(input, root, None).is_err());
    }
    let saved = Session::new("demo".into(), None, ["Explain".into()].into())?;
    assert!(command("/instructions", root, Some(&saved))?.is_none());
    assert!(command("/instructions all", root, Some(&saved)).is_err());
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

#[test]
fn chain_accepts_trailing_separator_and_padded_max_prompt() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let trail = dir.path().join("trail.md");
    fs::write(&trail, "first task\n---\n")?;
    assert_eq!(chain(&trail)?, ["first task"]);
    for empty in ["---\n", "first task\n---\n---\n"] {
        fs::write(&trail, empty)?;
        assert!(chain(&trail).is_err(), "{empty:?}");
    }
    let padded = dir.path().join("padded.md");
    let body = "a".repeat(crate::limits::PROMPT_BYTES);
    fs::write(&padded, format!("{body}\n\n"))?;
    assert_eq!(chain(&padded)?, [body]);
    Ok(())
}

#[tokio::test]
async fn cargo_init_publishes_a_tested_library_without_touching_host_git_files() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let host = tmp.path().join("calculator");
    let dir = tmp.path().join("checkpoints");
    fs::create_dir(&host)?;
    fs::create_dir(&dir)?;
    fs::write(host.join(".gitignore"), "local-only/\n")?;
    let mut state = Session::new("demo".into(), None, ["Create a Rust library".into()].into())?;
    let mut workspace = super::Workspace::bind(&host, &dir)?;
    workspace.begin(&mut state.project)?;
    state.workspace = Some(workspace);
    let limits = Limits {
        turns: Some(2),
        memory: false,
        agents_md: false,
        caps: Default::default(),
        tool_details: super::activity::Details::Auto,
        command_seconds: 30,
        context_kib: None,
    };
    let mut shell = Shell::default();
    let mut out = Vec::new();
    let result = state
        .drain("calc", &mut out, &dir, &mut shell, &limits, async |req| {
            let last = req["input"]
                .as_array()
                .and_then(|a| a.last())
                .context("no input")?;
            if last["role"] == "user" {
                return Ok(bash(
                    "init",
                    "cargo init --lib --name calc && cargo test && echo VERIFIED",
                ));
            }
            let output = last["output"].as_str().context("missing cargo output")?;
            ensure!(output.contains("VERIFIED"), "cargo failed: {output}");
            Ok(answer("tested"))
        })
        .await;
    shell.close().await?;
    result?;
    assert_eq!(String::from_utf8(out)?.trim(), "tested");
    assert!(fs::read_to_string(host.join("Cargo.toml"))?.contains("calc"));
    assert!(host.join("src/lib.rs").is_file());
    assert_eq!(
        fs::read_to_string(host.join(".gitignore"))?,
        "local-only/\n"
    );
    assert!(!host.join(".git").exists());
    assert!(!host.join("target").exists());
    Ok(())
}

#[tokio::test]
async fn synced_docker_task_survives_interruption_then_publishes_and_refreshes() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let host = tmp.path().join("project Ω");
    let dir = tmp.path().join("checkpoints");
    fs::create_dir(&host)?;
    fs::create_dir(&dir)?;
    fs::write(host.join("source.txt"), "original")?;
    fs::write(host.join(".env"), "excluded")?;
    let mut state = Session::new("demo".into(), None, ["edit".into()].into())?;
    let mut sync = super::Workspace::bind(&host, &dir)?;
    sync.begin(&mut state.project)?;
    state.workspace = Some(sync);
    state.save(&dir)?;
    let mut limits = Limits {
        turns: Some(1),
        memory: false,
        agents_md: false,
        caps: Default::default(),
        tool_details: super::activity::Details::Auto,
        command_seconds: 30,
        context_kib: None,
    };
    let mut shell = Shell::default();
    let stopped = state.drain("demo", &mut Vec::new(), &dir, &mut shell, &limits, async |_| {
        Ok(bash("edit", "test ! -e .env && grep -q original source.txt && printf edited > source.txt && mkdir src && printf added > src/new.txt && echo READY"))
    }).await;
    shell.close().await?;
    assert!(stopped.unwrap_err().to_string().contains("turn budget"));
    assert_eq!(fs::read_to_string(host.join("source.txt"))?, "original");
    assert!(!host.join("src").exists());
    let mut state = Session::load(&dir)?;
    state
        .drain(
            "demo",
            &mut Vec::new(),
            &dir,
            &mut shell,
            &limits,
            async |req| {
                ensure!(
                    req["input"][2]["output"]
                        .as_str()
                        .is_some_and(|s| s.contains("READY")),
                    "missing tool result"
                );
                Ok(answer("edited"))
            },
        )
        .await?;
    assert_eq!(fs::read_to_string(host.join("source.txt"))?, "edited");
    assert_eq!(fs::read_to_string(host.join("src/new.txt"))?, "added");
    assert_eq!(fs::read_to_string(host.join(".env"))?, "excluded");
    let backup: Project = serde_json::from_slice(&fs::read(dir.join("before-1.json"))?)?;
    backup.export(&tmp.path().join("backup"))?;
    assert_eq!(
        fs::read_to_string(tmp.path().join("backup/source.txt"))?,
        "original"
    );
    fs::write(host.join("source.txt"), "editor")?;
    state.enqueue(["continue".into()].into())?;
    limits.turns = Some(2);
    let result = state
        .drain(
            "demo",
            &mut Vec::new(),
            &dir,
            &mut shell,
            &limits,
            async |req| {
                if req.to_string().contains("refresh-id") {
                    return Ok(answer("done"));
                }
                Ok(bash("refresh-id", "cat source.txt > src/new.txt"))
            },
        )
        .await;
    shell.close().await?;
    result?;
    assert_eq!(fs::read_to_string(host.join("src/new.txt"))?, "editor");
    Ok(())
}

#[tokio::test]
async fn sync_conflict_keeps_answer_and_queue_for_publish_only_retry() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let host = tmp.path().join("host");
    let dir = tmp.path().join("account");
    fs::create_dir(&host)?;
    fs::create_dir(&dir)?;
    let file = host.join("a");
    fs::write(&file, "one")?;
    let mut state = Session::new(
        "demo".into(),
        None,
        ["first".into(), "second".into()].into(),
    )?;
    let mut sync = super::Workspace::bind(&host, &dir)?;
    sync.begin(&mut state.project)?;
    state.workspace = Some(sync);
    state.project = serde_json::from_value(json!({"a":["dHdv",false]}))?;
    fs::write(&file, "other")?;
    let limits = Limits {
        turns: Some(1),
        memory: false,
        agents_md: false,
        caps: Default::default(),
        tool_details: super::activity::Details::Auto,
        command_seconds: 30,
        context_kib: None,
    };
    let mut shell = Shell::default();
    let mut output = Vec::new();
    let err = state
        .drain("demo", &mut output, &dir, &mut shell, &limits, async |_| {
            Ok(answer("done"))
        })
        .await
        .unwrap_err();
    assert!(format!("{err:#}").contains("conflict"));
    assert_eq!(fs::read_to_string(&file)?, "other");
    assert!(output.is_empty());

    // Cancel a resume while another session owns the publication window.
    // The pending answer must survive and the next owner must recheck the host.
    let checkpoint = dir.join("state.json");
    let before = fs::read(&checkpoint)?;
    {
        let publisher = fs::File::create(tmp.path().join("publish.lock"))?;
        publisher.try_lock()?;
        let _owner = super::claim(tmp.path(), "demo")?;
        let mut saved = Session::load(&dir)?;
        tokio::select! {
            biased;
            _ = saved.publish(&dir, &mut output) => anyhow::bail!("did not wait for publisher"),
            _ = tokio::task::yield_now() => (),
        }
        fs::write(&file, "other session")?;
    }
    let _owner = super::claim(tmp.path(), "demo")?;
    let mut waiting = Session::load(&dir)?;
    let conflict = waiting.publish(&dir, &mut output).await.unwrap_err();
    assert!(format!("{conflict:#}").contains("conflict"));
    assert_eq!(fs::read_to_string(&file)?, "other session");
    assert_eq!(fs::read(&checkpoint)?, before);
    assert!(output.is_empty());

    // Simulate resuming a v0.0.2 checkpoint without the delivery flag.
    let path = dir.join("state.json");
    let mut old: Value = serde_json::from_slice(&fs::read(&path)?)?;
    let legacy = old.as_object_mut().context("missing checkpoint object")?;
    for key in ["answer_pending", "usage", "task_stats"] {
        legacy.remove(key);
    }
    fs::write(&path, serde_json::to_vec(&old)?)?;
    let mut saved = Session::load(&dir)?;
    assert_eq!(saved.completed, 1);
    assert_eq!(saved.pending, ["second"]);
    fs::write(&file, "one")?;
    saved
        .drain(
            "demo",
            &mut output,
            &dir,
            &mut shell,
            &limits,
            async |req| {
                ensure!(
                    req["input"][2]["content"] == "second" && fs::read_to_string(&file)? == "two",
                    "replayed first prompt or advanced before sync"
                );
                Ok(answer("ok"))
            },
        )
        .await?;
    assert_eq!(saved.completed, 2);
    assert_eq!(output, b"done\nok\n");
    assert!(!Session::load(&dir)?.answer_pending);
    Ok(())
}

#[test]
fn context_cap_never_enlarges_reported_model_budget() {
    let mut limits = Limits {
        turns: Some(2),
        memory: false,
        agents_md: false,
        caps: Default::default(),
        tool_details: super::activity::Details::Auto,
        command_seconds: 30,
        context_kib: None,
    };
    assert_eq!(limits.budget(Some(500000)), 500000);
    assert_eq!(limits.budget(Some(272000)), 272000);
    limits.context_kib = Some(64);
    assert_eq!(limits.budget(Some(500000)), 65536);
    assert_eq!(limits.budget(Some(32000)), 32000);
}

#[tokio::test]
async fn project_restores_after_container_replacement() -> Result<()> {
    let mut shell = Shell::default();
    let mut project = Project::default();
    let first=shell.code("echo 'fn main(){println!(\"hello\")}' > main.rs; ln -s /etc/passwd not_a_file; cat /sys/fs/cgroup/memory.max /sys/fs/cgroup/cpu.max",&mut project,30,None).await;
    shell.close().await?;
    let output = first?.output;
    assert!(
        output.contains("1073741824") && output.contains("100000 100000"),
        "{output}"
    );
    let second = shell
        .code(
            "test ! -e not_a_file && rustc main.rs -o hello && ./hello",
            &mut project,
            30,
            None,
        )
        .await;
    shell.close().await?;
    let output = second?.output;
    assert!(output.contains("stdout:\nhello"), "{output}");
    Ok(())
}

#[test]
fn initial_save_failure_releases_only_the_new_name() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("session-demo");
    let mut state = Session::new("demo".into(), None, ["task".into()].into())?;
    // JSON escapes each NUL into six bytes, exceeding the real checkpoint limit.
    state.pending.push_back("\0".repeat(6 * 1024 * 1024));
    let err = state.create(&dir).unwrap_err();
    assert!(err.to_string().contains("checkpoint exceeds"));
    assert!(!dir.exists());
    state.pending.clear();
    state.create(&dir)?;
    assert!(state.create(&dir).is_err());
    assert_eq!(Session::load(&dir)?.active.as_deref(), Some("task"));
    Ok(())
}

#[tokio::test]
async fn failed_output_resumes_once_without_inference_and_last_is_local() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let mut state = Session::new("demo".into(), None, ["task".into()].into())?;
    let limits = Limits {
        turns: Some(1),
        memory: false,
        agents_md: false,
        caps: Default::default(),
        tool_details: super::activity::Details::Auto,
        command_seconds: 30,
        context_kib: None,
    };
    let mut shell = Shell::default();
    let mut full = &mut [][..];
    let result = state
        .drain("demo", &mut full, dir, &mut shell, &limits, async |_| {
            Ok(answer("done\x1b\tOK"))
        })
        .await;
    assert!(result.is_err());
    let mut saved = Session::load(dir)?;
    assert!(saved.answer_pending);
    let mut output = Vec::new();
    saved
        .drain("demo", &mut output, dir, &mut shell, &limits, async |_| {
            anyhow::bail!("completed task replayed")
        })
        .await?;
    let mut saved = Session::load(dir)?;
    saved.publish(dir, &mut output).await?;
    assert_eq!(output, b"done\tOK\n");
    let checkpoint = fs::read(dir.join("state.json"))?;
    assert!(super::repl::command("/last", dir, Some(&saved))?.is_none());
    assert_eq!(fs::read(dir.join("state.json"))?, checkpoint);
    Ok(())
}

mod delivery;
mod diagnostics;
mod journal;
mod phases;
mod reads;
mod structured;
mod usage;

#[test]
fn turn_cap_counts_only_this_invocation() -> Result<()> {
    use super::turn_label;
    assert_eq!(turn_label(7, 0, None)?, "Turn 7");
    assert_eq!(turn_label(2, 0, Some(3))?, "Turn 2/3");
    assert_eq!(turn_label(6, 4, Some(2))?, "Turn 6 (2/2 this invocation)");
    let error = turn_label(7, 4, Some(2)).unwrap_err();
    assert_eq!(
        error.to_string(),
        "turn budget exhausted (2); resume without --turns to continue until answered"
    );
    Ok(())
}

#[test]
fn protection_has_its_own_checkpoint_version() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    fs::write(tmp.path().join("a.py"), "x")?;
    let mut s = Session::new("demo".into(), None, ["Edit".into()].into())?;
    s.active = Some("Edit: improve a.py. Do not change the tests.".into());
    let bound = json!({"root": tmp.path(), "before": s.project});
    s.workspace = Some(serde_json::from_value(bound)?);
    s.review = None;
    s.start_plan();
    let saved = serde_json::to_value(&s)?;
    assert_eq!(saved["version"], 4);
    let load = |value: &Value| Session::decode(&serde_json::to_vec(value)?);
    assert_eq!(load(&saved)?.version, 4);
    // Unreleased builds wrote the same rules under version 1.
    let mut early = saved.clone();
    early["version"] = json!(1);
    assert_eq!(load(&early)?.version, 4);
    let mut bare = saved.clone();
    bare.as_object_mut().context("object")?.remove("protected");
    assert!(load(&bare).is_err());
    // Advice cannot hold a sync, and an isolated session never syncs.
    s.active = Some("Edit: improve a.py. Do not change the API.".into());
    s.start_plan();
    assert_eq!(s.version, 1);
    s.active = Some("Edit: improve a.py. Do not change the tests.".into());
    s.workspace = None;
    s.start_plan();
    assert_eq!(s.version, 1);
    Ok(())
}
