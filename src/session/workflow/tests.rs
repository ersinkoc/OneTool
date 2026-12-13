use super::*;
use crate::session::activity;

#[test]
fn stale_pass_does_not_survive_content_or_mode_change() -> Result<()> {
    let before: Project = serde_json::from_value(json!({"x":["YQ==",false]}))?;
    let mut plan = Plan::new("Edit x", &before);
    for (data, mode) in [("Yg==", false), ("YQ==", true)] {
        let after: Project = serde_json::from_value(json!({"x":[data,mode]}))?;
        let pass = || -> Result<Evidence> {
            Ok(Evidence {
                snapshot: verify::digest(&before)?,
                check: "test".into(),
                outcome: Outcome::Passed,
                diagnostic: String::new(),
            })
        };
        plan.checks.push(pass()?);
        plan.manual = Some(pass()?);
        assert_ne!(verify::digest(&after)?, verify::digest(&before)?);
        plan.invalidate(&after);
        assert!(plan.checks.is_empty() && plan.manual.is_none());
    }
    Ok(())
}

#[tokio::test]
async fn cancelled_after_compaction_keeps_only_durable_task_state() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let goal = "Fix parser\nConstraints: no downloads\nAcceptance: parse UTF-8";
    let mut s = Session::new("demo".into(), None, [goal.into()].into())?;
    s.start_plan();
    let plan = s.plan.as_mut().context("missing plan")?;
    plan.invalidate(&s.project);
    plan.repairs = 1;
    plan.phase = Phase::Repair;
    s.agent.turns.push_back(vec![
        json!({"role":"assistant", "content":"x".repeat(80000)}),
    ]);
    s.save(dir)?;
    let limits = Limits {
        turns: None,
        command_seconds: 10,
        context_kib: Some(64),
        tool_details: activity::Details::Off,
    };
    let mut shell = Shell::default();
    let mut out = Vec::new();
    let (ready, wait) = tokio::sync::oneshot::channel();
    let mut signal = Some(ready);
    {
        let work = s.drain("demo", &mut out, dir, &mut shell, &limits, async |req| {
            if req.get("tools").is_none() {
                return Ok(crate::api::Completion { items:vec![json!({"role":"assistant","type":"message","content":[{"type":"output_text","text":"short"}]})], usage:serde_json::Value::Null });
            }
            signal.take().context("duplicate model turn")?.send(()).map_err(|_|anyhow::anyhow!("no receiver"))?;
            std::future::pending().await
        });
        tokio::select! {
            done = work => anyhow::bail!("unexpected completion {done:?}"),
            ready = wait => ready?,
        }
    }
    let reloaded = Session::load(dir)?;
    assert_eq!(reloaded.compactions, 1);
    let plan = reloaded.plan.context("missing plan")?;
    assert_eq!(plan.goal, goal);
    assert_eq!(plan.phase, Phase::Repair);
    assert_eq!(plan.milestone, 1);
    assert!(
        plan.pause
            .as_deref()
            .is_some_and(|s| s.contains("cancelled"))
    );
    assert_eq!(plan.repairs, 1);
    Ok(())
}

#[test]
fn repair_budgets_survive_reload() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut s = Session::new("demo".into(), None, ["Fix parser".into()].into())?;
    s.start_plan();
    for (started, calls) in [(0, 0), (now(), REPAIR_CALLS), (u64::MAX, 0)] {
        let p = s.plan.as_mut().context("missing plan")?;
        p.repair_started = Some(started);
        p.repair_calls = calls;
        s.save(dir.path())?;
        assert!(Session::load(dir.path())?.repair_stop().is_some());
    }
    Ok(())
}
