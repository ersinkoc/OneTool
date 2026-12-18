use super::*;
use crate::{api::Completion, shell::Shell};
use serde_json::json;

fn limits(caps: Caps) -> Limits {
    Limits {
        turns: None,
        memory: false,
        agents_md: false,
        caps,
        command_seconds: 30,
        context_kib: Some(64),
        tool_details: activity::Details::Off,
    }
}

#[tokio::test]
async fn task_budget_compaction_stops_before_next_request() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let mut s = Session::new("demo".into(), None, ["Explain".into()].into())?;
    s.start_plan();
    s.agent.turns.push_back(vec![
        json!({"role":"assistant","content":"x".repeat(80000)}),
    ]);
    s.save(dir)?;
    let limits = limits(Caps {
        tokens: Some(35),
        ..Default::default()
    });
    let mut requests = 0;
    let mut output = Vec::new();
    let mut shell = Shell::default();
    let error = s.drain("demo", &mut output, dir, &mut shell, &limits, async |req| {
        requests += 1;
        ensure!(req.get("tools").is_none(), "main request after compaction");
        Ok(Completion {
            items: vec![json!({"role":"assistant", "type":"message", "content":[{"type":"output_text","text":"short"}]})],
            usage: json!({"input_tokens":30, "output_tokens":5}),
        })
    }).await.unwrap_err();
    assert!(
        matches!(error.downcast_ref::<Stop>(), Some(Stop::Tokens)),
        "{error:#}"
    );
    let saved = Session::load(dir)?;
    assert!(output.is_empty() && saved.active.is_some());
    assert_eq!(requests, 1);
    assert_eq!(saved.compactions, 1);
    assert_eq!(saved.task_usage.and_then(|u| u.complete_total()), Some(35));
    Ok(())
}

#[tokio::test]
async fn task_budget_timeout_keeps_response_usage_but_not_partial_tool() -> Result<()> {
    interrupted_tool(false).await
}

#[tokio::test]
async fn task_budget_legacy_timeout_preserves_spend() -> Result<()> {
    interrupted_tool(true).await
}

async fn interrupted_tool(legacy: bool) -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let mut s = Session::new("demo".into(), None, ["Edit note".into()].into())?;
    if legacy {
        s.agent = crate::agent::Agent::new("demo".into(), None, "Edit note".into());
    }
    s.start_plan();
    s.save(dir)?;
    let mut shell = Shell::default();
    let mut output = Vec::new();
    let limits = limits(Caps {
        task_seconds: Some(1),
        ..Default::default()
    });
    // The command waits for the task deadline, not a guessed startup delay.
    let result = s.drain("demo", &mut output, dir, &mut shell, &limits, async |_| {
        Ok(Completion {
            items: vec![json!({"type":"function_call", "namespace":"shell", "name":"bash", "call_id":"pending", "arguments":json!({"command":"echo partial > note; sleep infinity"}).to_string()})],
            usage: json!({"input_tokens":7,"output_tokens":4}),
        })
    }).await;
    shell.close().await?;
    let error = result.unwrap_err();
    assert!(
        matches!(error.downcast_ref::<Stop>(), Some(Stop::Time)),
        "{error:#}"
    );
    let saved = Session::load(dir)?;
    assert!(output.is_empty() && saved.active.is_some());
    assert!(saved.agent.turns.is_empty() && saved.project.tool_paths().is_empty());
    assert_eq!(saved.usage.complete_total(), Some(11));
    assert_eq!(
        saved.task_usage.as_ref().and_then(|u| u.complete_total()),
        Some(11)
    );
    assert!(limits.caps.remaining(&saved).is_err());
    Ok(())
}
