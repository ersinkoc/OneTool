use super::{Limits, Session, Shell, answer};
use crate::project::sync::Workspace;
use anyhow::Result;
use serde_json::{Value, json};
use std::{fs, io, path::Path};

// Move only the fixture's directory after output succeeds. The real atomic
// checkpoint writer then fails even when the test runs with elevated rights.
struct DisconnectOnFlush<'a> {
    output: Vec<u8>,
    dir: &'a Path,
    offline: &'a Path,
}

impl io::Write for DisconnectOnFlush<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.output.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        fs::rename(self.dir, self.offline)
    }
}

#[tokio::test]
async fn failed_ack_replays_only_the_answer_after_sync() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let host = tmp.path().join("project");
    let dir = tmp.path().join("session-demo");
    let offline = tmp.path().join("offline");
    fs::create_dir(&host)?;
    fs::create_dir(&dir)?;
    let file = host.join("a");
    fs::write(&file, "one")?;
    let mut state = Session::new("demo".into(), None, ["edit".into()].into())?;
    let mut workspace = Workspace::bind(&host, &dir)?;
    workspace.begin(&mut state.project)?;
    state.workspace = Some(workspace);
    state.project = serde_json::from_value(json!({"a": ["dHdv", false]}))?;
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
    let mut out = DisconnectOnFlush {
        output: Vec::new(),
        dir: &dir,
        offline: &offline,
    };
    let err = state
        .drain("demo", &mut out, &dir, &mut shell, &limits, async |_| {
            Ok(answer("done"))
        })
        .await
        .unwrap_err();
    assert!(format!("{err:#}").contains("could not acknowledge"));
    assert_eq!(out.output, b"done\n");
    assert_eq!(fs::read_to_string(&file)?, "two");
    fs::rename(&offline, &dir)?;

    // The edit belongs to the user, not to the already published task.
    fs::write(&file, "later edit")?;
    let mut saved = Session::load(&dir)?;
    assert!(saved.answer_pending);
    assert_eq!(
        saved.outcome()?,
        "TASK     Answered | verification: unavailable | publication: sync complete | delivery: pending"
    );
    assert_eq!(saved.completed, 1);
    assert!(saved.plan.is_some());
    assert_eq!(
        saved.usage.summary(),
        "TOTAL    35 tokens  |  30 in  |  5 out"
    );
    let mut expected = serde_json::to_value(&state)?;
    assert_eq!(serde_json::to_value(&saved)?, expected);
    expected["answer_pending"] = Value::Bool(false);
    let mut replay = Vec::new();
    saved
        .drain("demo", &mut replay, &dir, &mut shell, &limits, async |_| {
            anyhow::bail!("completed task replayed")
        })
        .await?;
    let mut acknowledged = Session::load(&dir)?;
    assert_eq!(serde_json::to_value(&acknowledged)?, expected);
    assert_eq!(
        acknowledged.outcome()?,
        "TASK     Answered | verification: unavailable | publication: sync complete | delivery: delivered"
    );
    acknowledged.publish(&dir, &mut replay).await?;
    assert_eq!(replay, out.output);
    assert_eq!(fs::read_to_string(&file)?, "later edit");
    Ok(())
}
