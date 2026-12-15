use super::*;

const ORIGINAL: &str = "import unittest, value\nclass Case(unittest.TestCase):\n def test_value(self): self.assertEqual(value.number, 2)\n";

#[tokio::test]
async fn preserved_repair_survives_pause_and_publishes_only_final_tests() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(host.join("value.py"), "number = 2\n")?;
    fs::write(host.join("test_case.py"), ORIGINAL)?;
    let paused = invoke(root, &["--name", "demo", "--publish", "verified", "--turns", "2", "Edit: update value.py"], "", &[
        bash("weaken", "echo 'number = 1' > value.py && sed -i 's/self.assertEqual(value.number, 2)/self.assertTrue(True)/' test_case.py"),
        answer("premature"),
    ], false).await?;
    assert!(
        paused.stderr.contains("PRESERVED failed") && paused.stderr.contains("REPAIR   1/2"),
        "{}",
        paused.stderr
    );
    assert_eq!(fs::read_to_string(host.join("test_case.py"))?, ORIGINAL);
    let run = invoke(
        root,
        &["--resume", "demo", "--jsonl", "--non-interactive"],
        "",
        &[
            bash(
                "fix",
                "grep -q assertTrue test_case.py && echo 'number = 2' > value.py",
            ),
            answer("fixed"),
        ],
        true,
    )
    .await?;
    assert!(
        run.requests[0]
            .to_string()
            .contains("Preserved regression failed")
    );
    let rows = events(
        &run,
        &[
            "session.resumed",
            "task.started",
            "task.result",
            "session.finished",
        ],
    )?;
    let result = &rows[2]["result"];
    assert_eq!(result["preserved"], "passed");
    assert_eq!(result["verification"], "passed");
    assert_eq!(result["publication"], "sync complete");
    let test = host.join("test_case.py");
    assert!(fs::read_to_string(&test)?.contains("assertTrue"));
    let export = invoke(
        root,
        &["--resume", "demo", "--export-result", "json"],
        "",
        &[],
        true,
    )
    .await?;
    assert_eq!(record(export.stdout.trim_end())?, *result);
    fs::write(&test, "host edit")?;
    let local = invoke(
        root,
        &["--resume", "demo"],
        "/plan\n/changes\n/verify\n/checks\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(local.requests.is_empty());
    assert_eq!(
        local
            .stderr
            .matches("Preserved regression: running")
            .count(),
        1,
        "{}",
        local.stderr
    );
    assert!(local.stderr.matches("PRESERVED passed").count() >= 4);
    assert_eq!(fs::read_to_string(test)?, "host edit");
    Ok(())
}

#[tokio::test]
async fn incompatible_original_is_unavailable_without_repair_or_approval() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(host.join("value.py"), "number = 2\n")?;
    fs::write(host.join("test_case.py"), ORIGINAL)?;
    let run = invoke(
        root,
        &[
            "--json",
            "--non-interactive",
            "--name",
            "demo",
            "--publish",
            "verified",
            "Edit: rename number",
        ],
        "",
        &[
            bash("rename", "sed -i s/number/other/g value.py test_case.py"),
            answer("done"),
        ],
        true,
    )
    .await?;
    let result = record(run.stdout.trim_end())?;
    assert_eq!(result["checks"][0]["outcome"], "passed");
    assert_eq!(result["verification"], "unavailable");
    assert_eq!(result["preserved"], "unavailable");
    assert_eq!(result["publication"], "held");
    assert!(!run.stderr.contains("REPAIR   ") && !run.stderr.contains("[y/N]"));
    let export = invoke(
        root,
        &["--resume", "demo", "--export-result", "markdown"],
        "",
        &[],
        true,
    )
    .await?;
    assert!(export.stdout.contains("Preserved regressions: unavailable"));
    assert_eq!(fs::read_to_string(host.join("test_case.py"))?, ORIGINAL);
    Ok(())
}

#[tokio::test]
async fn preserved_existing_failure_blocks_verified_without_repair() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(host.join("value.py"), "number = 1\n")?;
    fs::write(host.join("test_case.py"), ORIGINAL)?;
    let run = invoke(
        root,
        &[
            "--json",
            "--non-interactive",
            "--name",
            "demo",
            "--publish",
            "verified",
            "Refactor value.py",
        ],
        "",
        &[
            bash("weaken", "sed -i 's/number, 2/number, 1/' test_case.py"),
            answer("looks good"),
        ],
        true,
    )
    .await?;
    let result = record(run.stdout.trim_end())?;
    assert_eq!(result["checks"][0]["outcome"], "passed");
    assert_eq!(result["verification"], "failed", "{}", run.stderr);
    assert_eq!(result["preserved"], "failed");
    assert_eq!(result["publication"], "held");
    assert!(
        result["answer"]
            .as_str()
            .is_some_and(|s| s.contains("pre-existing"))
    );
    assert!(!run.stderr.contains("REPAIR   ") && !run.stderr.contains("Publish these changes?"));
    assert!(!run.stdout.contains("assertEqual"));
    assert_eq!(fs::read_to_string(host.join("test_case.py"))?, ORIGINAL);
    let export = invoke(
        root,
        &["--resume", "demo", "--export-result", "json"],
        "",
        &[],
        true,
    )
    .await?;
    assert_eq!(record(export.stdout.trim_end())?, result);
    assert_eq!(
        run.stderr.matches("Preserved regression: running").count(),
        1
    );
    let state = root.join(".onetool/sessions/session-demo/state.json");
    let mut legacy: Value = serde_json::from_slice(&fs::read(&state)?)?;
    legacy["plan"].as_object_mut().unwrap().remove("preserved");
    fs::write(&state, serde_json::to_vec(&legacy)?)?;
    let local = invoke(
        root,
        &["--resume", "demo", "--export-result", "json"],
        "",
        &[],
        true,
    )
    .await?;
    let legacy = record(local.stdout.trim_end())?;
    assert_eq!(legacy["verification"], "unavailable");
    assert_eq!(legacy["preserved"], "unavailable");
    assert_eq!(legacy["checks"], result["checks"]);
    Ok(())
}
