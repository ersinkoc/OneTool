//! One observation per scripted task, including multi-process recoveries.
//! The parent runner must also see the independent assertions pass.
use super::*;

pub(super) fn verification(run: &Run) -> Option<&str> {
    run.stderr.lines().find_map(|line| {
        let (_, tail) = line
            .strip_prefix("TASK ")?
            .split_once(" | verification: ")?;
        match tail.split_once(" | ")?.0 {
            v @ ("passed" | "failed" | "unavailable" | "not required" | "partial" | "not run") => {
                Some(v)
            }
            _ => None,
        }
    })
}

pub(super) fn record(task: &str, state: &Value, run: &Run) {
    let usage = &state["usage"];
    let data = json!({
        "fixture": "outcomes/v1", "source": "scripted", "task": task,
        "image": crate::shell::DEV_IMAGE, "verification": verification(run),
        "completed": state["completed"], "pending": state["answer_pending"],
        "repairs": state["plan"]["repairs"], "tools": state["task_stats"]["calls"],
        "no_progress": state["plan"]["pause"] == "repeated work",
        "calls": state["metrics"]["attempts"], "retries": state["metrics"]["retries"],
        "input": usage["input"], "output": usage["output"], "cached": usage["cached"],
        "reported": usage["reported"], "missing": usage["missing"],
    });
    eprintln!("OUTCOMES {data}");
}

pub(in crate::acceptance::workflow) fn saved(
    task: &str,
    checkpoint: &Path,
    run: &Run,
) -> Result<Value> {
    let state: Value = serde_json::from_slice(&fs::read(checkpoint)?)?;
    record(task, &state, run);
    Ok(state)
}

#[tokio::test]
async fn equivalent_reads_after_edit_are_not_a_stall() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(host.join("note.txt"), "same")?;
    // The last read has the same output as the two before the edit. Stop
    // deliberately at the turn cap so a loop stop is observable independently.
    let run = invoke(
        root,
        &[
            "--name",
            "rerun",
            "--mode",
            "auto",
            "--turns",
            "4",
            "Edit value.py",
        ],
        "",
        &[
            bash("one", "cat note.txt"),
            bash("two", "cat -- note.txt"),
            bash("edit", "echo 'value = 1' > value.py"),
            bash("three", "cat ./note.txt"),
        ],
        false,
    )
    .await?;
    let state = saved(
        "rerun",
        &root.join(".onetool/sessions/session-rerun/state.json"),
        &run,
    )?;
    assert_eq!(state["plan"]["pause"], "turn budget exhausted");
    ensure!(!run.stderr.contains("Bash loop") && run.stderr.contains("REPEAT   "));
    ensure!(run.stderr.matches("Checkpoint saved").count() == 4);
    ensure!(state["task_stats"]["calls"] == 4 && state["completed"] == 0);
    ensure!(state["project"]["value.py"][0] == STANDARD.encode("value = 1\n"));
    ensure!(!host.join("value.py").exists() && fs::read(host.join("note.txt"))? == b"same");
    Ok(())
}
