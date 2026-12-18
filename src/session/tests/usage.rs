use super::{Limits, Session, Shell, answer, bash};
use crate::stats::Usage;
use anyhow::{Result, ensure};
use serde_json::json;

#[tokio::test]
async fn task_usage_reconciles_with_session_after_resume() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let mut session = Session::new("demo".into(), None, ["Read-only: first".into()].into())?;
    let limits = Limits {
        turns: Some(1),
        tool_details: crate::session::activity::Details::Auto,
        command_seconds: 30,
        context_kib: None,
        memory: false,
        agents_md: false,
        caps: Default::default(),
    };
    let mut shell = Shell::default();
    let mut out = Vec::new();
    // Track the scripted responses independently of the checkpoint.
    let mut first = Usage::default();
    session
        .drain("demo", &mut out, dir, &mut shell, &limits, async |_| {
            let mut reply = answer("first");
            reply.usage = json!({
                "input_tokens": 20, "output_tokens": 8,
                "input_tokens_details": {"cached_tokens": 12},
                "output_tokens_details": {"reasoning_tokens": 5}
            });
            first.record(&reply.usage);
            Ok(reply)
        })
        .await?;
    assert_eq!(
        first.summary(),
        "TOTAL    28 tokens  |  20 in  |  8 out  |  12 cached  |  5 reasoning"
    );
    let mut session = Session::load(dir)?;
    assert_eq!(session.usage.summary(), first.summary());
    assert_eq!(
        session.task_usage.as_ref().map(Usage::summary),
        Some(first.summary())
    );

    // The read-only workflow rejects the tool locally. Its model response still
    // counts as unreported, including after the one-turn pause.
    session.enqueue(["Read-only: second".into()].into())?;
    let mut second = Usage::default();
    let pause = session
        .drain("demo", &mut out, dir, &mut shell, &limits, async |_| {
            let reply = bash("blocked", "true");
            second.record(&reply.usage);
            Ok(reply)
        })
        .await
        .unwrap_err();
    ensure!(format!("{pause:#}").contains("turn budget"), "{pause:#}");
    assert_eq!(second.summary(), "TOTAL    Token usage unavailable");
    let mut session = Session::load(dir)?;
    assert_eq!(
        session.task_usage.as_ref().map(Usage::summary),
        Some(second.summary())
    );
    assert_eq!(
        session.usage.summary(),
        format!("{}  |  partial: 1 unreported", first.summary())
    );
    session
        .drain("demo", &mut out, dir, &mut shell, &limits, async |_| {
            let mut reply = answer("second");
            reply.usage = json!({
                "input_tokens": 7, "output_tokens": 3,
                "input_tokens_details": {"cached_tokens": 2},
                "output_tokens_details": {"reasoning_tokens": 1}
            });
            second.record(&reply.usage);
            Ok(reply)
        })
        .await?;
    assert_eq!(
        second.summary(),
        "TOTAL    10 tokens  |  7 in  |  3 out  |  2 cached  |  1 reasoning  |  partial: 1 unreported"
    );
    let session = Session::load(dir)?;
    assert_eq!(
        session.task_usage.as_ref().map(Usage::summary),
        Some(second.summary())
    );
    assert_eq!(session.completed, 2);
    assert_eq!(out, b"first\nsecond\n");
    assert_eq!(
        session.usage.summary(),
        "TOTAL    38 tokens  |  27 in  |  11 out  |  14 cached  |  6 reasoning  |  partial: 1 unreported"
    );
    assert_eq!(
        serde_json::to_value(&session.usage)?,
        json!({
            "input": 27, "output": 11, "cached": 14, "reasoning": 6, "reported": 2, "missing": 1
        })
    );
    Ok(())
}
