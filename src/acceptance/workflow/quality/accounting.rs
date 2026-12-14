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
        Ok(())
    }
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
        &["--name", "counts", "--context-kib", "64", "Edit trace.txt"],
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
    assert_eq!(delivered.stdout, "Finished\n");
    assert_eq!(fs::read_to_string(host.join("trace.txt"))?, "firstsecond");
    assert!(!host.join("unexpected.txt").exists());

    let acknowledged = fs::read(&checkpoint)?;
    let reopened = invoke(root, &resume, "/status\n/exit\n", &[], true).await?;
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
