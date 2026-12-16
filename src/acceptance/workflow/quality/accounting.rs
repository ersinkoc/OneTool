//! Account for observed Responses POSTs across fresh CLI processes, not catalog GETs.
use super::*;

#[derive(Default, serde::Serialize)]
struct Counts {
    attempts: usize,
    retries: usize,
    completed: usize,
    compaction_attempts: usize,
    compactions: usize,
    tool_calls: usize,
}

impl Counts {
    fn observe(&mut self, run: &Run, replies: &[Value], checkpoint: &Path) -> Result<()> {
        assert_eq!(run.requests.len(), replies.len());
        let mut retries = 0;
        for (i, (request, reply)) in run.requests.iter().zip(replies).enumerate() {
            // A cut stream followed by another POST in this process is a retry.
            // An identical first request on explicit resume is a new attempt.
            if i > 0 && replies[i - 1].is_null() {
                ensure!(request == &run.requests[i - 1], "retry changed the request");
                retries += 1;
            }
            self.attempts += 1;
            let summary = request.get("tools").is_none();
            self.compaction_attempts += usize::from(summary);
            if !reply.is_null() {
                self.completed += 1;
                self.compactions += usize::from(summary);
                self.tool_calls += usize::from(reply["type"] == "function_call");
            }
        }
        assert_eq!(
            run.stderr.matches("retrying model request").count(),
            retries
        );
        self.retries += retries;

        // The loopback server supplies the same usage for every complete response.
        // Compare cumulative counters, never sum successive checkpoint snapshots.
        let saved: Value = serde_json::from_slice(&fs::read(checkpoint)?)?;
        let usage = &saved["usage"];
        assert_eq!(usage["reported"], self.completed);
        assert_eq!(usage["missing"], 0);
        assert_eq!(usage["input"], 1234 * self.completed);
        assert_eq!(usage["output"], 42 * self.completed);
        assert_eq!(usage["cached"], 512 * self.completed);
        assert_eq!(saved["compactions"], self.compactions);
        assert_eq!(saved["task_stats"]["calls"], self.tool_calls);
        assert_eq!(saved["metrics"]["attempts"], self.attempts);
        assert_eq!(saved["metrics"]["retries"], self.retries);
        assert!(saved["metrics"]["task_ms"].as_u64().is_some());
        Ok(())
    }
}

#[tokio::test]
async fn usage_is_local_and_resets_only_the_task() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let checkpoint = root.join(".onetool/sessions/session-meter/state.json");
    let empty = invoke(root, &["--name", "meter"], "/usage\n/exit\n", &[], true).await?;
    assert!(empty.stderr.contains("No task yet"), "{}", empty.stderr);
    assert!(empty.stdout.is_empty() && !checkpoint.exists());

    let run = invoke(
        root,
        &["--name", "meter"],
        "First question?\nSecond question?\n/usage\n/exit\n",
        &[answer("one"), answer("two")],
        true,
    )
    .await?;
    assert_eq!(run.stdout, "one\ntwo\n");
    let task = "TASK     1276 tokens  |  1234 in  |  42 out  |  512 cached";
    let total = "SESSION  2552 tokens  |  2468 in  |  84 out  |  1024 cached";
    assert!(
        run.stderr.contains(task) && run.stderr.contains(total),
        "{}",
        run.stderr
    );
    let saved = fs::read(&checkpoint)?;
    let resume = ["--resume", "meter"];
    let view = invoke(root, &resume, "/usage\n/usage\n/exit\n", &[], true).await?;
    assert!(view.stdout.is_empty());
    assert_eq!(view.stderr.matches(task).count(), 2);
    assert_eq!(view.stderr.matches(total).count(), 2);
    assert_eq!(fs::read(&checkpoint)?, saved);

    // Older checkpoints have cumulative usage but no per-task breakdown.
    let mut legacy: Value = serde_json::from_slice(&saved)?;
    assert!(
        legacy
            .as_object_mut()
            .context("checkpoint")?
            .remove("task_usage")
            .is_some()
    );
    assert_eq!(legacy["metrics"]["attempts"], 2);
    legacy
        .as_object_mut()
        .context("checkpoint")?
        .remove("metrics");
    let bytes = serde_json::to_vec(&legacy)?;
    fs::write(&checkpoint, &bytes)?;
    let view = invoke(root, &resume, "/usage\n/status\n/exit\n", &[], true).await?;
    assert!(view.stderr.contains("duration unavailable"));
    assert!(
        view.stderr
            .contains("TASK     Unavailable for this checkpoint")
    );
    assert!(view.stderr.contains(total) && view.stdout.is_empty());
    assert_eq!(fs::read(&checkpoint)?, bytes);
    let next = invoke(
        root,
        &resume,
        "Third question?\n/usage\n/exit\n",
        &[answer("three")],
        true,
    )
    .await?;
    assert!(next.stderr.contains(task) && next.stderr.contains("SESSION  3828 tokens"));
    assert!(
        next.stderr
            .contains("1 attempts, 0 retries (since upgrade)")
    );
    assert!(!next.stderr.contains("duration unavailable"));
    Ok(())
}

#[tokio::test]
async fn usage_distinguishes_missing_partial_and_zero_after_reload() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let completed = |item: Value| {
        json!({
            "type": "response.completed", "response": {"status": "completed", "output": [item]}
        })
    };
    let check = async |name: &str, expected: &str| -> Result<()> {
        let checkpoint = root.join(format!(".onetool/sessions/session-{name}/state.json"));
        let bytes = fs::read(&checkpoint)?;
        let view = invoke(root, &["--resume", name], "/usage\n/exit\n", &[], true).await?;
        assert!(view.stderr.contains(expected), "{}", view.stderr);
        assert!(view.stdout.is_empty());
        assert_eq!(fs::read(&checkpoint)?, bytes);
        Ok(())
    };

    let missing = invoke(
        root,
        &["--name", "missing", "Question?"],
        "",
        &[completed(answer("one"))],
        true,
    )
    .await?;
    assert_eq!(missing.stdout, "one\n");
    check(
        "missing",
        "TASK     Token usage unavailable\nSESSION  Token usage unavailable\n",
    )
    .await?;

    // A read-only task rejects the proposed Bash call locally, but its completed
    // response still counts as unreported when the next turn supplies usage.
    let mut reported = completed(answer("two"));
    reported["response"]["usage"] = json!({
        "input_tokens": 9, "output_tokens": 4,
        "input_tokens_details": {"cached_tokens": 5},
        "output_tokens_details": {"reasoning_tokens": 2}
    });
    let mixed = invoke(
        root,
        &["--name", "mixed", "Read-only: inspect"],
        "",
        &[completed(bash("blocked", "true")), reported],
        true,
    )
    .await?;
    assert_eq!(mixed.stdout, "two\n");
    let partial =
        "13 tokens  |  9 in  |  4 out  |  5 cached  |  2 reasoning  |  partial: 1 unreported";
    check(
        "mixed",
        &format!("TASK     {partial}\nSESSION  {partial}\n"),
    )
    .await?;

    let mut zero = completed(answer("three"));
    zero["response"]["usage"] = json!({"input_tokens":0, "output_tokens":0});
    let next = invoke(
        root,
        &["--resume", "mixed", "Another question?"],
        "",
        &[zero],
        true,
    )
    .await?;
    assert_eq!(next.stdout, "three\n");
    check(
        "mixed",
        &format!("TASK     0 tokens  |  0 in  |  0 out\nSESSION  {partial}\n"),
    )
    .await?;
    Ok(())
}

#[tokio::test]
async fn retries_compaction_and_delivery_across_resume() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let checkpoint = root.join(".onetool/sessions/session-counts/state.json");
    let host = root.join("project Ω");
    let mut counts = Counts::default();
    // Escaped tabs in two complete exchanges cross the 64 KiB compaction
    // threshold. Appends make replay of either Docker command visible.
    let append = |id: &str| {
        bash(
            id,
            &format!(
                r#"printf {id} >> trace.txt && python3 -c 'import sys; s="\t"*7000; print(s); print(s,file=sys.stderr)'"#
            ),
        )
    };
    let replies = [
        append("first"),
        append("second"),
        Value::Null,
        answer("First append complete."),
        Value::Null,
        Value::Null,
        Value::Null,
    ];
    let paused = invoke(
        root,
        &[
            "--name",
            "counts",
            "--mode",
            "auto",
            "--context-kib",
            "64",
            "Edit trace.txt",
        ],
        "",
        &replies,
        false,
    )
    .await?;
    assert!(
        paused.stderr.contains("after 3 attempts"),
        "{}",
        paused.stderr
    );
    assert!(paused.stdout.is_empty() && !host.join("trace.txt").exists());
    assert!(paused.requests[2].get("tools").is_none());
    assert!(paused.requests[4]["tools"].is_array());
    counts.observe(&paused, &replies, &checkpoint)?;
    assert_eq!(
        (counts.attempts, counts.retries, counts.completed),
        (7, 3, 3)
    );
    assert_eq!(
        (
            counts.compaction_attempts,
            counts.compactions,
            counts.tool_calls
        ),
        (2, 1, 2)
    );

    let resume = ["--resume", "counts", "--context-kib", "64"];
    let final_reply = [answer("Finished")];
    let delivered = invoke(root, &resume, "", &final_reply, true).await?;
    ensure!(
        paused.requests.last() == delivered.requests.first(),
        "resume lost the compacted request"
    );
    counts.observe(&delivered, &final_reply, &checkpoint)?;
    outcomes::saved("stream", &checkpoint, &delivered)?;
    assert_eq!(delivered.stdout, "Finished\n");
    assert_eq!(fs::read_to_string(host.join("trace.txt"))?, "firstsecond");
    assert!(!host.join("unexpected.txt").exists());

    let acknowledged = fs::read(&checkpoint)?;
    let reopened = invoke(root, &resume, "/status\n/usage\n/exit\n", &[], true).await?;
    for scope in ["TASK", "SESSION"] {
        assert!(reopened.stderr.contains(&format!(
            "{scope:<9}5104 tokens  |  4936 in  |  168 out  |  2048 cached"
        )));
    }
    counts.observe(&reopened, &[], &checkpoint)?;
    assert!(reopened.stdout.is_empty() && reopened.stderr.contains("delivery: delivered"));
    assert_eq!(fs::read(checkpoint)?, acknowledged);
    assert_eq!(
        (counts.attempts, counts.retries, counts.completed),
        (8, 3, 4)
    );
    assert_eq!(
        (
            counts.compaction_attempts,
            counts.compactions,
            counts.tool_calls
        ),
        (2, 1, 2)
    );
    eprintln!("ACCOUNTING {}", serde_json::to_string(&counts)?);
    Ok(())
}
