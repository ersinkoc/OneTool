//! Run the CLI in fresh processes. Only the test executable has a loopback
//! transport; normal builds never read fixture variables or change endpoints.
mod turns;
mod workflow;

use crate::Cli;
use anyhow::{Context, Result, ensure};
use clap::Parser;
use serde_json::{Value, json};
use std::{fs, io::ErrorKind, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    process::Command,
    time::timeout,
};

fn bash(id: &str, command: &str) -> Value {
    json!({"type":"function_call", "name":"bash", "call_id":id,
        "arguments": json!({"command":command}).to_string()})
}

fn answer(text: &str) -> Value {
    json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":text}]})
}

// One connection per response. A null item deliberately cuts the SSE stream.
async fn serve(
    socket: TcpListener,
    replies: &[Value],
    mut heartbeat: Option<tokio::sync::oneshot::Receiver<()>>,
) -> Result<Vec<Value>> {
    let mut requests = Vec::new();
    while requests.len() < replies.len() {
        let (mut peer, headers) = accept_request(&socket).await?;
        let headers = headers.to_ascii_lowercase();
        ensure!(
            !headers.contains("authorization:"),
            "unexpected authorization"
        );
        let (kind, body) = if headers.starts_with("get /v1/models ") {
            (
                "application/json",
                json!({"data":[{"id":"demo"}]}).to_string(),
            )
        } else {
            ensure!(
                headers.starts_with("post /v1/responses "),
                "unexpected request"
            );
            let len: usize = headers
                .lines()
                .find_map(|s| s.strip_prefix("content-length: "))
                .context("missing length")?
                .parse()?;
            ensure!(len <= 128 * 1024, "request too large");
            let mut payload = vec![0; len];
            peer.read_exact(&mut payload).await?;
            // Withhold the first reply until the CLI actually prints a timed update.
            if let Some(ready) = heartbeat.take() {
                timeout(Duration::from_secs(15), ready)
                    .await
                    .context("no live progress before the model reply")??;
            }
            let reply = &replies[requests.len()];
            requests.push(serde_json::from_slice(&payload)?);
            let event = if reply.is_null() {
                // A finished item isn't a finished response. Never run this script.
                json!({"type":"response.output_item.done", "item":bash("partial", "echo partial > unexpected.txt")})
            } else if reply["type"] == "response.completed" {
                // Preserve explicit usage or its absence in accounting fixtures.
                reply.clone()
            } else {
                json!({"type":"response.completed","response":{"status":"completed","output":[reply],
                    "usage":{"input_tokens":1234,"input_tokens_details":{"cached_tokens":512},"output_tokens":42}}})
            };
            ("text/event-stream", format!("data: {event}\n\n"))
        };
        peer.write_all(
            format!("HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nConnection: close\r\n\r\n{body}")
                .as_bytes(),
        )
        .await?;
    }
    Ok(requests)
}

/// The next connection that sends an HTTP request head, with that head.
/// Local tools may probe a new port with a TLS hello or an empty connection;
/// that is not the client under test and must not take a reply. A CLI that
/// disconnects early is still reported, with its stderr, by an incomplete fixture.
pub(crate) async fn accept_request(socket: &TcpListener) -> Result<(TcpStream, String)> {
    loop {
        let (mut peer, _) = socket.accept().await?;
        if let Some(head) = request_head(&mut peer).await? {
            return Ok((peer, head));
        }
    }
}

/// The request head, or None for a connection that is not an HTTP request.
async fn request_head(peer: &mut TcpStream) -> Result<Option<String>> {
    let mut bytes = Vec::new();
    while !bytes.ends_with(b"\r\n\r\n") {
        ensure!(bytes.len() < 8192, "oversized headers");
        match peer.read_u8().await {
            Ok(byte) if bytes.is_empty() && !byte.is_ascii_uppercase() => return Ok(None),
            Ok(byte) => bytes.push(byte),
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::UnexpectedEof
                        | ErrorKind::ConnectionReset
                        | ErrorKind::ConnectionAborted
                ) =>
            {
                return Ok(None);
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(Some(String::from_utf8(bytes)?))
}

#[tokio::test]
async fn loopback_provider_ignores_port_probes() -> Result<()> {
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    let address = socket.local_addr()?;
    let reply = answer("done");
    let provider = serve(socket, std::slice::from_ref(&reply), None);
    let client = async {
        // A TLS hello left open, then an empty connection, as a port probe sends.
        let mut tls = TcpStream::connect(address).await?;
        tls.write_all(&[0x16, 0x03, 0x01, 0x00, 0xc4]).await?;
        drop(TcpStream::connect(address).await?);
        let body = json!({"input":[]}).to_string();
        let mut cli = TcpStream::connect(address).await?;
        cli.write_all(
            format!(
                "POST /v1/responses HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        )
        .await?;
        let mut response = String::new();
        cli.read_to_string(&mut response).await?;
        drop(tls);
        Ok::<_, anyhow::Error>(response)
    };
    let (requests, response) = timeout(Duration::from_secs(30), async {
        tokio::try_join!(provider, client)
    })
    .await
    .context("provider stalled on a probe")??;
    assert_eq!(requests, [json!({"input":[]})]);
    assert!(response.starts_with("HTTP/1.1 200 OK") && response.contains("\"done\""));
    Ok(())
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
    requests: Vec<Value>,
}

impl Run {
    fn last(&self) -> Result<&Value> {
        self.requests
            .last()
            .and_then(|r| r["input"].as_array())
            .and_then(|v| v.last())
            .context("missing last input")
    }
}

/// On Windows `process::exit` skips the profiler's exit hook, so a re-entered
/// CLI child writes its coverage explicitly; otherwise CLI-only code reports 0%.
/// Elsewhere the hook runs, and a second write would merge the counters twice.
fn flush_coverage() {
    #[cfg(all(coverage, windows))]
    {
        unsafe extern "C" {
            fn __llvm_profile_write_file() -> i32;
        }
        // SAFETY: -C instrument-coverage links the profiler runtime defining this.
        unsafe {
            __llvm_profile_write_file();
        }
    }
}

/// What the CLI itself printed. It runs inside this test executable, whose
/// harness adds one line of its own to stdout once a test takes 60 seconds.
fn cli_output(raw: &str) -> Result<String> {
    const SLOW: &str = "test acceptance::coding_workflow has been running for over 60 seconds\n";
    let raw = raw.replace("\r\n", "\n");
    let (_, stdout) = raw
        .split_once("--CLI--\n")
        .context("child did not enter CLI")?;
    Ok(stdout.replacen(SLOW, "", 1))
}

#[test]
fn a_slow_cli_run_keeps_only_its_own_output() -> Result<()> {
    let slow = "test acceptance::coding_workflow has been running for over 60 seconds";
    let raw = format!("\nrunning 1 test\n--CLI--\n{{\"seq\":1}}\r\n{slow}\n{{\"seq\":2}}\n");
    assert_eq!(cli_output(&raw)?, "{\"seq\":1}\n{\"seq\":2}\n");
    assert!(cli_output("running 1 test\n").is_err());
    Ok(())
}

async fn invoke(
    root: &Path,
    args: &[&str],
    stdin: &str,
    replies: &[Value],
    success: bool,
) -> Result<Run> {
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    let mut child = Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "acceptance::coding_workflow",
            "--nocapture",
            "--quiet",
        ])
        .env("ONETOOL_TEST_CLI", serde_json::to_string(args)?)
        .env("ONETOOL_TEST_PORT", socket.local_addr()?.port().to_string())
        .env("ONETOOL_TEST_ACCOUNT", root.join(".onetool"))
        .current_dir(root.join("project Ω"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    child
        .stdin
        .take()
        .context("missing stdin")?
        .write_all(stdin.as_bytes())
        .await?;
    let mut pipe = BufReader::new(child.stderr.take().context("missing stderr")?);
    let (send, ready) = tokio::sync::oneshot::channel();
    let capture = async move {
        let mut stderr = String::new();
        while pipe.read_line(&mut stderr).await? != 0 {
            if stderr.contains("model: still running | elapsed") {
                let _ = send.send(());
                break;
            }
        }
        pipe.read_to_string(&mut stderr).await?;
        Ok::<_, anyhow::Error>(stderr)
    };
    let provider = serve(
        socket,
        replies,
        replies.contains(&Value::Null).then_some(ready),
    );
    tokio::pin!(provider);
    let process = child.wait_with_output();
    tokio::pin!(process);
    let run = async {
        tokio::select! {
            biased;
            result = &mut provider => {
                let requests = result?;
                Ok::<_, anyhow::Error>((process.await?, requests))
            },
            result = &mut process => {
                let output = result?;
                Ok((output, Vec::new()))
            }
        }
    };
    let ((output, requests), stderr) = timeout(Duration::from_secs(390), async {
        tokio::try_join!(run, capture)
    })
    .await
    .context("CLI timeout")??;
    ensure!(
        requests.len() == replies.len(),
        "CLI exited before fixture completed: {}: {stderr}",
        output.status
    );
    ensure!(
        output.status.success() == success,
        "unexpected CLI exit: {stderr}"
    );
    let raw = String::from_utf8(output.stdout)?;
    let stdout = cli_output(&raw)?;
    Ok(Run {
        code: output.status.code().context("missing CLI exit code")?,
        stdout,
        stderr,
        requests,
    })
}

fn file_call(id: &str, name: &str, args: Value) -> Value {
    json!({"type":"function_call", "namespace":"shell", "name": name, "call_id":id,
           "status":"completed", "arguments": args.to_string()})
}

#[tokio::test]
async fn legacy_resume_preserves_checkpoint_on_hardlink() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let account = root.join(".onetool");
    let dir = account.join("sessions/session-old");
    fs::create_dir(root.join("project Ω"))?;
    fs::create_dir_all(&dir)?;
    fs::write(account.join("session.json"), json!({"host":"demo","client":"fixture","subject":"demo",
        "grant":{"access":"local-only","refresh":"local-only","scope":"chatgpt.tokens.use.direct","expires":u64::MAX}}).to_string())?;
    let agent = crate::agent::Agent::new("demo".into(), None, "Check old file".into());
    let old = json!({"version":1,"agent":agent,"project":{"saved.txt":["a2VlcAo=",false]},
        "active":"Check old file","pending":[],"completed":0,"compactions":0});
    let state = dir.join("state.json");
    let bytes = serde_json::to_vec(&old)?;
    fs::write(&state, &bytes)?;
    let bad = invoke(
        root,
        &["--resume", "old", "--turns", "1"],
        "",
        &[bash("alias", "mkdir target && ln saved.txt target/alias")],
        false,
    )
    .await?;
    assert_eq!(bad.requests[0]["tools"], old["agent"]["base"]["tools"]);
    assert!(bad.stderr.contains("Bash: passed"), "{}", bad.stderr);
    assert!(
        fs::read(&state)? == bytes,
        "hard link replaced the last good checkpoint"
    );
    assert!(bad.stderr.contains("hard link"), "{}", bad.stderr);
    let good = invoke(
        root,
        &["--resume", "old"],
        "",
        &[bash("verify", "cat saved.txt"), answer("Recovered")],
        true,
    )
    .await?;
    assert_eq!(good.requests[0], bad.requests[0]);
    assert!(
        good.last()?["output"]
            .as_str()
            .is_some_and(|s| s.contains("stdout:\nkeep\n"))
    );
    assert_eq!(good.stdout, "Recovered\n");
    let view = invoke(root, &["--resume", "old"], "/diff\n/exit\n", &[], true).await?;
    assert!(view.stderr.contains("No baseline saved") && view.stdout.is_empty());
    let edited = invoke(
        root,
        &["--resume", "old", "-i", "Update saved file"],
        "/exit\n",
        &[bash("edit", "echo updated > saved.txt"), answer("Updated")],
        true,
    )
    .await?;
    assert_eq!(edited.requests[0]["tools"], old["agent"]["base"]["tools"]);
    let checkpoint = fs::read(&state)?;
    let review = invoke(
        root,
        &["--resume", "old"],
        "/changes\n/diff\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(review.stdout.is_empty() && review.requests.is_empty());
    assert!(review.stderr.contains("M  saved.txt") && review.stderr.contains("-keep\n+updated\n"));
    assert!(fs::read(&state)? == checkpoint);
    assert!(!root.join("project Ω/saved.txt").exists());
    Ok(())
}

#[tokio::test]
async fn local_review_uses_last_task_not_live_files() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    let account = root.join(".onetool");
    fs::create_dir(&host)?;
    fs::create_dir(&account)?;
    fs::write(account.join("session.json"), json!({"host":"demo","client":"fixture","subject":"demo",
        "grant":{"access":"local-only","refresh":"local-only","scope":"chatgpt.tokens.use.direct","expires":u64::MAX}}).to_string())?;
    let file = host.join("hello Ω.txt");
    fs::write(&file, "unchanged\nold line\n")?;
    let run = invoke(
        root,
        &["--mode", "auto", "--name", "review", "Edit"],
        "",
        &[
            file_call(
                "edit",
                "apply_patch",
                json!({"path":"hello Ω.txt","old_text":"old line","new_text":"new line"}),
            ),
            bash("add", "echo private > second.txt"),
            answer("Edited"),
        ],
        true,
    )
    .await?;
    assert_eq!(run.stdout, "Edited\n");
    assert_eq!(fs::read_to_string(&file)?, "unchanged\nnew line\n");
    fs::write(&file, "later host edit")?;
    let state = account.join("sessions/session-review/state.json");
    let checkpoint = fs::read(&state)?;
    let view = invoke(
        root,
        &["--resume", "review"],
        "/changes\n/diff hello Ω.txt\n/diff ../session.json\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(view.stdout.is_empty() && view.requests.is_empty());
    for expected in [
        "1 added  |  1 modified  |  0 removed",
        "M  hello Ω.txt",
        "A  second.txt",
        "-old line",
        "+new line",
        "No change for that path",
    ] {
        assert!(
            view.stderr.contains(expected),
            "{expected}: {}",
            view.stderr
        );
    }
    assert!(!view.stderr.contains("private") && !view.stderr.contains("later host edit"));
    assert!(fs::read(&state)? == checkpoint);
    assert_eq!(fs::read_to_string(&file)?, "later host edit");
    let clean = invoke(
        root,
        &["--resume", "review", "-i", "Explain"],
        "/diff\n/exit\n",
        &[answer("No edits")],
        true,
    )
    .await?;
    assert!(clean.stderr.contains("No file changes") && !clean.stderr.contains("+new line"));

    // A task in an isolated session starts from the previous sandbox, not an empty tree.
    let isolated = invoke(
        root,
        &["--name", "local", "--isolated", "-i", "Create"],
        "/diff\n/exit\n",
        &[
            bash("first", "echo original > a && echo keep > b"),
            answer("Created"),
        ],
        true,
    )
    .await?;
    assert!(isolated.stderr.contains("2 added") && isolated.stderr.contains("+original"));
    let paused = invoke(
        root,
        &["--resume", "local", "--turns", "1", "Revise"],
        "",
        &[bash("revise", "rm a && echo revised > b")],
        false,
    )
    .await?;
    assert!(paused.stderr.contains("turn budget"));
    let continued = invoke(
        root,
        &["--resume", "local", "-i"],
        "/diff\n/exit\n",
        &[answer("Revised")],
        true,
    )
    .await?;
    for expected in [
        "0 added  |  1 modified  |  1 removed",
        "D  a",
        "-original",
        "M  b",
        "-keep",
        "+revised",
    ] {
        assert!(
            continued.stderr.contains(expected),
            "{expected}: {}",
            continued.stderr
        );
    }
    assert_eq!(continued.stdout, "Revised\n");
    assert!(!host.join("a").exists() && !host.join("b").exists());
    Ok(())
}

#[tokio::test]
async fn four_tools_share_sandbox_and_resume_once() -> Result<()> {
    let tmp = turns::fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(host.join(".onetoolignore"), "ignored.txt\n")?;
    turns::scenario(root, "stream")?;
    let path = "src/Ω test.py";
    let read = |id| {
        file_call(
            id,
            "read_file",
            json!({"path":path,"start_line":2,"end_line":2}),
        )
    };
    let search = |id, term: &str| file_call(id, "search", json!({"query":term}));
    let patch = |id, old: &str| {
        file_call(
            id,
            "apply_patch",
            json!({"path":path,"old_text":old,"new_text":"value = 42"}),
        )
    };
    let first = invoke(root, &["--mode", "auto", "--name", "four","Fix and test"], "", &[
        bash("seed", r#"mkdir src && printf '# value\nvalue = 41\nassert value == 42\n' > 'src/Ω test.py' && echo 'value = 41' > ignored.txt && printf '\000' > binary.dat && ln -s 'src/Ω test.py' link.py && touch /tmp/same-container"#),
        search("find", "value = 41"), read("inspect"), patch("ambiguous", "value"), patch("stale", "value = 40"),
        file_call("link","apply_patch",json!({"path":"link.py","old_text":"41","new_text":"42"})),
        patch("fix", "value = 41"), read("after"), bash("verify", "test -e /tmp/same-container && python3 'src/Ω test.py' && echo verified"),
        Value::Null,Value::Null,Value::Null,
    ], false).await?;
    assert!(first.stderr.contains("transport:") && first.stderr.contains("after 3 attempts"));
    assert!(first.stdout.is_empty() && !host.join(path).exists());
    assert_eq!(first.stderr.matches("Checkpoint saved").count(), 9);
    assert_eq!(first.stderr.matches("SANDBOX  ").count(), 2);
    let transcript = first.requests.last().context("missing transcript")?["input"]
        .as_array()
        .context("input")?;
    let outputs: Vec<_> = transcript
        .iter()
        .filter_map(|v| v["output"].as_str())
        .collect();
    assert_eq!(outputs.len(), 9);
    assert_eq!(outputs[1], "src/Ω test.py:2:value = 41");
    assert_eq!(outputs[2], "2: value = 41");
    assert!(outputs[3].contains("Ambiguous"));
    assert!(outputs[4].contains("stale"));
    assert!(outputs[5].contains("missing or excluded"));
    assert_eq!(
        outputs[6],
        "Applied one replacement\n[OneTool: 1 file(s) excluded from checkpoint and sync by workspace filters]"
    );
    assert_eq!(outputs[7], "2: value = 42");
    assert!(outputs[8].contains("stdout:\nverified\n"));
    assert!(first.requests[9..].iter().all(|r| r == &first.requests[9]));
    assert_eq!(first.stderr.matches("apply_patch: ok").count(), 1);
    let replay = invoke(
        root,
        &["--resume", "four"],
        "",
        &[patch("fix", "value = 42")],
        false,
    )
    .await?;
    assert!(replay.stderr.contains("replayed call id"));
    let next = invoke(
        root,
        &["--resume", "four", "-i"],
        "/output list\n/exit\n",
        &[
            read("restored"),
            search("literal", "value = .*"),
            answer("Fixed"),
        ],
        true,
    )
    .await?;
    assert_eq!(first.requests.last(), next.requests.first());
    assert_eq!(
        next.requests[1]["input"]
            .as_array()
            .and_then(|a| a.last())
            .context("read output")?["output"],
        "2: value = 42"
    );
    assert_eq!(next.last()?["output"], "No matches");
    assert!(next.stderr.contains("BASH HISTORY  |  2 retained"));
    assert_eq!(next.stdout, "Fixed\n");
    assert_eq!(
        fs::read_to_string(host.join(path))?,
        "# value\nvalue = 42\nassert value == 42\n"
    );
    assert!(!host.join("ignored.txt").exists() && !host.join("link.py").exists());
    Ok(())
}

#[tokio::test]
async fn coding_workflow() -> Result<()> {
    // Re-enter this test executable as a process, without running other tests.
    if let Ok(args) = std::env::var("ONETOOL_TEST_CLI") {
        let args: Vec<String> = serde_json::from_str(&args)?;
        let cli = Cli::try_parse_from(std::iter::once("onetool".to_owned()).chain(args))?;
        ensure!(
            matches!(cli.action, None | Some(crate::Action::Session(_))),
            "session only"
        );
        println!("--CLI--");
        let status = crate::exit_status(crate::launch(cli).await);
        flush_coverage();
        std::process::exit(i32::from(status));
    }
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    let account = root.join(".onetool");
    fs::create_dir(&host)?;
    fs::create_dir(&account)?;
    fs::write(account.join("session.json"), json!({"host":"demo","client":"fixture","subject":"demo",
        "grant":{"access":"local-only","refresh":"local-only","scope":"chatgpt.tokens.use.direct","expires":u64::MAX}}).to_string())?;
    fs::write(host.join(".env"), "not shared")?;
    let source = host.join("src/lib.rs");
    let first = invoke(root, &["--mode", "auto", "--name", "calc"], "/status\nCreate and test a library\n", &[
        bash("create", "test ! -e .env && cargo init --lib --name calc && echo 'pub fn value()->i32 { 41 } #[test] fn check(){assert_eq!(value(),42)}' > src/lib.rs && cargo test"),
        Value::Null, Value::Null, Value::Null,
    ], false).await?;
    assert_eq!(first.requests.len(), 4);
    assert_eq!(first.requests[1], first.requests[2]);
    assert_eq!(first.requests[2], first.requests[3]);
    assert_eq!(first.stderr.matches("retrying model request").count(), 2);
    assert!(first.stderr.contains("transport:") && first.stderr.contains("after 3 attempts"));
    assert_eq!(first.stderr.matches("Checkpoint saved").count(), 1);
    assert_eq!(first.stderr.matches("SANDBOX  ").count(), 1);
    assert!(!first.stderr.contains("Synced "));
    assert_eq!(first.stderr.matches("Bash + snapshot: running").count(), 1);
    let schema = &first.requests[0];
    assert_eq!(schema["parallel_tool_calls"], false);
    assert_eq!(schema["tools"].as_array().map(Vec::len), Some(1));
    let shell = &schema["tools"][0];
    assert_eq!(shell["name"], "shell");
    let tools = shell["tools"].as_array().context("missing coding tools")?;
    assert_eq!(tools.len(), 4);
    for (tool, name) in tools
        .iter()
        .zip(["bash", "read_file", "search", "apply_patch"])
    {
        assert_eq!(tool["name"], name);
        assert_eq!(tool["type"], "function");
        assert_eq!(tool["strict"], true);
        let params = &tool["parameters"];
        assert_eq!(params["type"], "object");
        assert_eq!(params["additionalProperties"], false);
        let required = params["required"].as_array().context("required fields")?;
        let properties = params["properties"].as_object().context("properties")?;
        assert_eq!(required.len(), properties.len());
        assert!(properties.keys().all(|key| required.contains(&json!(key))));
    }
    ensure!(
        first.last()?["output"]
            .as_str()
            .is_some_and(|s| s.contains("FAILED")),
        "expected real failing test"
    );
    assert!(first.stdout.is_empty());
    assert!(first.stderr.contains("PROJECT  ") && first.stderr.contains("no checkpoint yet"));
    assert!(!first.stderr.replace("\r\n", "\n").contains(['\r', '\x1b']));
    assert!(!first.stderr.contains("test result: FAILED"));
    assert!(!source.exists() && !host.join("Cargo.toml").exists());
    for message in [
        "onetool[calc]>",
        "Bash: failed (exit 101)",
        "Checkpoint saved",
        "stream ended without completion",
        "Prompt paused",
        "onetool --resume calc",
    ] {
        assert!(
            first.stderr.contains(message),
            "{message}: {}",
            first.stderr
        );
    }
    let (_, recovery) = first
        .stderr
        .split_once("Prompt paused")
        .context("missing pause")?;
    assert!(recovery.contains("onetool --resume calc"));
    let fixed = invoke(
        root,
        &["--resume", "calc", "-i", "--context-kib", "64"],
        "/status\n/output list\n/output\n/output 2\n/output 0\n/output 3\n/exit\n",
        &[
            bash("fix", "sed -i 's/41/42/' src/lib.rs && echo once >> edits.txt && printf '%10000s' x && cargo test"),
            Value::Null,
            answer("Tests passed"),
        ],
        true,
    )
    .await?;
    assert_eq!(first.requests.last(), fixed.requests.first());
    assert_eq!(fixed.requests[1], fixed.requests[2]);
    assert_eq!(fixed.stderr.matches("retrying model request").count(), 1);
    assert_eq!(fixed.stderr.matches("Bash + snapshot: running").count(), 1);
    let summary = "SANDBOX  1 added  |  1 modified  |  0 removed";
    assert_eq!(fixed.stderr.matches(summary).count(), 1, "{}", fixed.stderr);
    assert!(
        !fixed.last()?["output"]
            .as_str()
            .context("missing output")?
            .contains(summary)
    );
    assert_eq!(fs::read_to_string(host.join("edits.txt"))?, "once\n");
    assert!(!host.join("unexpected.txt").exists());
    assert!(
        fixed.last()?["output"]
            .as_str()
            .is_some_and(|s| s.contains("[truncated]"))
    );
    assert!(
        fixed.last()?["output"]
            .as_str()
            .is_some_and(|s| s.contains("1 passed"))
    );
    assert_eq!(fixed.stdout, "Tests passed\n");
    eprintln!("{}", fixed.stderr);
    let (progress, preview) = fixed
        .stderr
        .split_once("BASH OUTPUT")
        .context("missing local output preview")?;
    assert!(progress.contains(" B (truncated)  |  stderr:") && !progress.contains("1 passed"));
    // Live progress counts changes. Only the requested preview names them.
    assert!(!progress.contains("edits.txt"));
    assert!(preview.contains("edits.txt"));
    let (latest, earlier) = preview
        .split_once("BASH OUTPUT")
        .context("missing earlier Bash result")?;
    assert!(latest.contains("1 passed"));
    assert!(earlier.contains("101") && earlier.contains("FAILED") && !earlier.contains("1 passed"));
    assert!(progress.contains("/output 1  |  exit 0"));
    assert!(progress.contains("/output 2  |  exit 101"));
    assert!(!progress.contains("FAILED"));
    assert!(earlier.contains("usage: /output") && earlier.contains("Only 2 Bash results retained"));
    for message in [
        "model: running",
        "Bash: passed (exit 0)",
        "elapsed",
        "Prompt complete",
        "Answered: 1",
        "CONTEXT  [",
        "/ 64.0 KiB",
        "TOKENS   1234 in  |  512 cached  |  42 out",
        "stdout:",
        "stderr:",
        "BASH OUTPUT",
        "1 passed",
    ] {
        assert!(
            fixed.stderr.contains(message),
            "{message}: {}",
            fixed.stderr
        );
    }
    assert!(!fixed.stderr.contains("sed -i"));
    assert!(host.join("Cargo.toml").is_file() && !host.join("target").exists());
    let before = fs::read_to_string(&source)?;
    assert!(before.contains("{ 42 }"));
    fs::write(&source, format!("{before}// local edit\n"))?;
    let edited = invoke(root, &["--resume", "calc", "Add an API"], "", &[
        bash("edit", "grep -q 'local edit' src/lib.rs && echo 'pub fn other() {}' >> src/lib.rs && cargo test"),
        answer("Added API")
    ], true).await?;
    assert_eq!(edited.stdout, "Added API\n");
    let stalled = invoke(
        root,
        &["--name", "stalled", "--isolated", "Create dist/test"],
        "",
        &[
            bash("prepare", "mkdir dist && echo keep > dist/test"),
            bash("one", "cat dist/test"),
            bash("two", "cat dist/test"),
            bash("three", "cat dist/test"),
        ],
        false,
    )
    .await?;
    assert!(stalled.stderr.contains("Bash loop") && stalled.stdout.is_empty());
    assert_eq!(stalled.stderr.matches("Checkpoint saved").count(), 4);
    let resumed = invoke(
        root,
        &["--resume", "stalled"],
        "",
        &[answer("Stopped repeating")],
        true,
    )
    .await?;
    assert_eq!(resumed.last()?["call_id"], "three");
    assert!(
        resumed.last()?["output"]
            .as_str()
            .is_some_and(|s| s.contains("keep") && s.contains("repeated results"))
    );
    assert!(!resumed.stderr.contains("Bash + snapshot: running"));
    assert_eq!(resumed.stdout, "Stopped repeating\n");
    invoke(
        root,
        &["--resume", "stalled", "--export", "../isolated-copy"],
        "",
        &[],
        true,
    )
    .await?;
    assert_eq!(
        fs::read_to_string(root.join("isolated-copy/dist/test"))?,
        "keep\n"
    );
    fs::write(host.join(".onetoolignore"), "local-cache/\n")?;
    let filtered = invoke(root, &["--mode", "auto", "--name", "filter", "Save just the source"], "", &[
        bash("build", "mkdir -p local-cache Dist src/build && truncate -s 9000000 local-cache/large && echo skip > Dist/file && echo skip > src/build/file && echo skip > .hidden && echo skip > credentials.txt && echo keep > keep.txt"),
        answer("Saved")
    ], true).await?;
    assert_eq!(filtered.stdout, "Saved\n");
    assert_eq!(fs::read_to_string(host.join("keep.txt"))?, "keep\n");
    for skipped in [
        "local-cache",
        "Dist",
        "src/build",
        ".hidden",
        "credentials.txt",
    ] {
        assert!(!host.join(skipped).exists());
    }
    assert!(
        filtered
            .stderr
            .contains("SANDBOX  1 added  |  0 modified  |  0 removed")
    );
    assert!(filtered.stderr.contains("excluded by workspace filters"));
    assert!(first.stderr.contains("RESULT   paused"));
    assert!(
        fixed
            .stderr
            .contains("RESULT   answered  |  Bash: 2 calls, 1 failed")
    );
    assert!(
        fixed
            .stderr
            .contains("TOTAL    3828 tokens  |  3702 in  |  126 out")
    );
    assert!(edited.stderr.contains("TOTAL    6380 tokens"));
    assert!(
        edited.last()?["output"]
            .as_str()
            .is_some_and(|s| s.contains("1 passed"))
    );
    assert!(fs::read_to_string(&source)?.contains("// local edit\npub fn other()"));
    assert_eq!(fs::read_to_string(host.join(".env"))?, "not shared");
    let saved = account.join("sessions/session-calc");
    assert!(saved.join("before-2.json").is_file());
    let interrupted = invoke(
        root,
        &["--resume", "calc", "--turns", "1", "Edit again"],
        "",
        &[bash("conflict", "echo '// sandbox' >> src/lib.rs")],
        false,
    )
    .await?;
    assert!(interrupted.stderr.contains("turn budget"));
    assert!(
        interrupted
            .stderr
            .contains("SANDBOX  0 added  |  1 modified  |  0 removed")
    );
    assert!(!interrupted.stderr.contains("Synced "));
    assert!(!fs::read_to_string(&source)?.contains("sandbox"));
    fs::write(&source, "// concurrent change")?;
    let conflict = invoke(
        root,
        &["--resume", "calc"],
        "",
        &[answer("Saved edit")],
        false,
    )
    .await?;
    assert!(conflict.stdout.is_empty());
    assert!(conflict.stderr.contains("RESULT   delivery pending"));
    assert!(
        conflict
            .stderr
            .contains("onetool --resume calc --export NEW_DIR")
    );
    assert_eq!(fs::read_to_string(&source)?, "// concurrent change");
    let pending = invoke(root, &["--resume", "calc"], "", &[], false).await?;
    assert!(pending.stderr.contains("RESULT   delivery pending"));
    assert!(!pending.stderr.contains("Selecting model"));
    invoke(
        root,
        &["--resume", "calc", "--export", "../recovered"],
        "",
        &[],
        true,
    )
    .await?;
    assert!(fs::read_to_string(root.join("recovered/src/lib.rs"))?.contains("// sandbox"));
    Ok(())
}
