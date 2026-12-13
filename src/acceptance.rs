//! Run the CLI in fresh processes. Only the test executable has a loopback
//! transport; normal builds never read fixture variables or change endpoints.
use crate::Cli;
use anyhow::{Context, Result, ensure};
use clap::Parser;
use serde_json::{Value, json};
use std::{fs, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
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
        let (mut peer, _) = socket.accept().await?;
        let mut bytes = Vec::new();
        while !bytes.ends_with(b"\r\n\r\n") {
            ensure!(bytes.len() < 8192, "oversized headers");
            bytes.push(peer.read_u8().await?);
        }
        let headers = String::from_utf8(bytes)?.to_ascii_lowercase();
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
                json!({"type":"response.created"})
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

struct Run {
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
                anyhow::bail!("CLI exited before fixture completed: {}", output.status)
            }
        }
    };
    let ((output, requests), stderr) = timeout(Duration::from_secs(390), async {
        tokio::try_join!(run, capture)
    })
    .await
    .context("CLI timeout")??;
    ensure!(
        output.status.success() == success,
        "unexpected CLI exit: {stderr}"
    );
    let raw = String::from_utf8(output.stdout)?;
    let (_, stdout) = raw
        .split_once("--CLI--\n")
        .context("child did not enter CLI")?;
    Ok(Run {
        stdout: stdout.replace("\r\n", "\n"),
        stderr,
        requests,
    })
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
        let code = match crate::launch(cli).await {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("Error: {e:#}");
                1
            }
        };
        std::process::exit(code);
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
    let first = invoke(root, &["--name", "calc"], "Create and test a library\n", &[
        bash("create", "test ! -e .env && cargo init --lib --name calc && echo 'pub fn value()->i32 { 41 } #[test] fn check(){assert_eq!(value(),42)}' > src/lib.rs && cargo test"),
        Value::Null,
    ], false).await?;
    ensure!(
        first.last()?["output"]
            .as_str()
            .is_some_and(|s| s.contains("FAILED")),
        "expected real failing test"
    );
    assert!(first.stdout.is_empty());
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
            bash("fix", "sed -i 's/41/42/' src/lib.rs && cargo test"),
            answer("Tests passed"),
        ],
        true,
    )
    .await?;
    assert_eq!(first.requests.last(), fixed.requests.first());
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
    assert!(progress.contains(" B  |  stderr:") && !progress.contains("1 passed"));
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
    assert!(
        conflict
            .stderr
            .contains("onetool --resume calc --export NEW_DIR")
    );
    assert_eq!(fs::read_to_string(&source)?, "// concurrent change");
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
