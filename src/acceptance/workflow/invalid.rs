//! A live model sent a `search` call with a query the engine refuses, and the
//! whole task stopped. The refusal must reach the model instead.
use super::*;

fn state(root: &Path, name: &str) -> Result<Value> {
    let path = root.join(format!(".onetool/sessions/session-{name}/state.json"));
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

#[tokio::test]
async fn a_refused_call_is_answered_and_the_task_goes_on() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let secret = root.join("outside.txt");
    fs::write(&secret, "host-only-marker")?;
    let read = |id, path: &str| {
        file_call(
            id,
            "read_file",
            json!({"path":path,"start_line":1,"end_line":1}),
        )
    };
    let run = invoke(
        root,
        &["--name", "refused", "--turns", "3", "Explain the project"],
        "",
        &[
            file_call("lines", "search", json!({"query":"a\nb"})),
            read("escape", "../outside.txt"),
            file_call("good", "search", json!({"query":"fn"})),
        ],
        false,
    )
    .await?;
    let output = |request: &Value, id: &str| -> Option<String> {
        request["input"]
            .as_array()?
            .iter()
            .find(|item| item["type"] == "function_call_output" && item["call_id"] == id)?["output"]
            .as_str()
            .map(str::to_owned)
    };
    assert_eq!(run.requests.len(), 3, "{}", run.stderr);
    let refused = output(&run.requests[1], "lines").context("two lines")?;
    assert!(
        refused.starts_with("Nothing ran: invalid search literal") && refused.contains("up to 512"),
        "{refused}"
    );
    let escape = output(&run.requests[2], "escape").context("escape")?;
    assert!(escape.starts_with("Nothing ran: expected an eligible"));
    assert!(!run.requests[2].to_string().contains("host-only-marker"));
    assert!(run.stderr.contains("search: rejected, nothing ran"));

    // The saved exchange resumes, and the valid call after it has its result.
    let run = invoke(root, &["--resume", "refused"], "", &[answer("Done")], true).await?;
    assert!(output(&run.requests[0], "good").is_some());
    assert_eq!(state(root, "refused")?["usage"]["reported"], 4);
    Ok(())
}

#[tokio::test]
async fn the_same_refused_call_stops_after_three() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let calls: Vec<_> = ["a", "b", "c", "d"]
        .map(|id| file_call(id, "search", json!({"query":"a\nb"})))
        .into();
    let run = invoke(
        root,
        &["--name", "stuck", "Explain the project"],
        "",
        &calls[..3],
        false,
    )
    .await?;
    assert_eq!(run.requests.len(), 3);
    assert!(run.stderr.contains("search loop: three identical cycles"));
    Ok(())
}

#[tokio::test]
async fn a_fatal_response_keeps_its_usage() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let unknown = file_call("x", "delete_file", json!({"path":"a"}));
    let run = invoke(
        root,
        &["--name", "fatal", "Explain the project"],
        "",
        &[unknown],
        false,
    )
    .await?;
    assert!(run.stderr.contains("unknown coding tool"), "{}", run.stderr);
    assert!(run.stderr.contains(" | 1276 tokens\n"), "{}", run.stderr);
    let saved = state(root, "fatal")?;
    assert_eq!(saved["usage"]["input"], 1234);
    assert_eq!(saved["usage"]["output"], 42);
    assert_eq!(saved["agent"]["turns"], json!([]));
    // A resumed task therefore still counts it against --tokens.
    let run = invoke(
        root,
        &["--resume", "fatal", "--tokens", "1276"],
        "",
        &[],
        false,
    )
    .await;
    assert!(run?.stderr.contains("token budget exhausted"));
    Ok(())
}
