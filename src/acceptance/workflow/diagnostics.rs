use super::*;

#[tokio::test]
async fn verbose_diagnostics_preserve_failure_and_capture_limits_on_resume() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let command = r#"echo 'running 501 tests'
for i in {1..500}; do echo "test suite::check_$i ... ok"; done
echo 'test suite::broken ... FAILED'
echo 'test result: FAILED. 500 passed; 1 failed'
echo 'error[E0308]: mismatched types' >&2
echo '  --> src/örnek.rs:42:7' >&2
exit 1"#;
    let paused = invoke(
        root,
        &["--name", "logs", "--turns", "1", "Edit the parser"],
        "",
        &[bash("noisy", command)],
        false,
    )
    .await?;
    assert_eq!(paused.requests.len(), 1);
    let path = root.join(".onetool/sessions/session-logs/state.json");
    let checkpoint: Value = serde_json::from_slice(&fs::read(&path)?)?;
    let pair = &checkpoint["agent"]["turns"][0];
    let captured = pair[1]["output"].as_str().context("missing Bash output")?;
    let marker = captured
        .lines()
        .find(|line| line.starts_with("[truncated] "))
        .context("missing capture marker")?;
    assert!(captured.contains("test suite::check_30 ... ok"));
    let resumed = invoke(
        root,
        &["--resume", "logs"],
        "",
        &[answer("observed failure")],
        true,
    )
    .await?;
    assert_eq!(resumed.requests.len(), 1);
    let request = &resumed.requests[0];
    let input = request["input"].as_array().context("missing input")?;
    let [.., call, result] = input.as_slice() else {
        anyhow::bail!("missing tool pair")
    };
    assert_eq!(call, &pair[0]);
    assert_eq!(result["call_id"], "noisy");
    assert_eq!(result["type"], "function_call_output");
    let shown = result["output"]
        .as_str()
        .context("missing projected output")?;
    let mut baseline = request.clone();
    *baseline["input"]
        .as_array_mut()
        .and_then(|a| a.last_mut())
        .context("missing result")? = pair[1].clone();
    let before = serde_json::to_vec(&baseline)?.len();
    let after = serde_json::to_vec(request)?.len();
    eprintln!("DIAGNOSTIC_WIRE before={before} after={after}");
    assert!(after + 6000 < before);
    assert_eq!(shown.lines().next(), captured.lines().next());
    for evidence in [
        "stdout:",
        "running 501 tests",
        "test suite::check_1 ... ok",
        marker,
        "test suite::check_500 ... ok",
        "test suite::broken ... FAILED",
        "test result: FAILED. 500 passed; 1 failed",
        "stderr:",
        "error[E0308]: mismatched types",
        "src/örnek.rs:42:7",
    ] {
        assert!(shown.contains(evidence), "missing {evidence}");
    }
    assert!(!shown.contains("test suite::check_30 ... ok"));
    let saved: Value = serde_json::from_slice(&fs::read(path)?)?;
    assert_eq!(saved["agent"]["turns"][0], *pair);
    Ok(())
}
