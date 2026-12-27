use super::{turns::fixture, *};

#[tokio::test]
async fn test_review_warns_before_approval_and_survives_local_resume() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let file = root.join("project Ω/test_math.py");
    let original = "import unittest\nclass Case(unittest.TestCase):\n    def test_math(self):\n        self.assertEqual(2 + 2, 4)\n";
    fs::write(&file, original)?;
    let result = invoke(
        root,
        &["--name", "math", "Edit test_math.py"],
        "no\n",
        &[
            bash(
                "edit",
                "sed -i 's/self.assertEqual(2 + 2, 4)/self.assertTrue(True)/' test_math.py",
            ),
            answer("done"),
        ],
        true,
    )
    .await?;
    let (preview, _) = result
        .stderr
        .split_once("Publish these changes?")
        .context("missing approval")?;
    assert!(
        preview.contains("TEST REVIEW") && preview.contains("assertion changed or removed"),
        "{preview}"
    );
    assert_eq!(fs::read_to_string(&file)?, original);
    fs::write(&file, "unrelated host edit")?;
    let state = root.join(".onetool/sessions/session-math/state.json");
    let saved = fs::read(&state)?;
    let local = invoke(root, &["--resume", "math"], "/changes\n/exit\n", &[], true).await?;
    assert!(local.stderr.contains("assertion changed or removed"));
    assert!(!local.stderr.contains("assertEqual") && !local.stderr.contains("assertTrue"));
    assert!(local.requests.is_empty() && local.stdout.is_empty());
    assert_eq!(fs::read(state)?, saved);
    assert_eq!(fs::read_to_string(file)?, "unrelated host edit");
    Ok(())
}

#[tokio::test]
async fn task_status_survives_conflict_retry_and_local_review() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let file = root.join("project Ω/note.txt");
    fs::write(&file, "before")?;
    turns::scenario(root, "conflict")?;
    let paused = invoke(
        root,
        &[
            "--mode",
            "auto",
            "--name",
            "report",
            "--turns",
            "1",
            "Edit note.txt",
        ],
        "",
        &[bash("edit", "printf after > note.txt")],
        false,
    )
    .await?;
    assert!(
        paused.stderr.contains("delivery: not ready"),
        "{}",
        paused.stderr
    );
    fs::write(&file, "editor")?;
    let checkpoint = root.join(".onetool/sessions/session-report/state.json");
    let resume = ["--resume", "report"];
    let conflict =
        "TASK     Answered | verification: unavailable | publication: conflict | delivery: pending";
    for replies in [vec![answer("done")], vec![]] {
        let failed = invoke(root, &resume, "", &replies, false).await?;
        assert!(failed.stderr.contains(conflict), "{}", failed.stderr);
        assert!(failed.stdout.is_empty());
        assert_eq!(fs::read_to_string(&file)?, "editor");
        let saved: Value = serde_json::from_slice(&fs::read(&checkpoint)?)?;
        assert_eq!(saved["sync_conflict"], true);
        assert_eq!(saved["usage"]["reported"], 2);
    }
    fs::write(&file, "before")?;
    let recovered = invoke(root, &resume, "", &[], true).await?;
    let delivered = "TASK     Answered | verification: unavailable | publication: sync complete | delivery: delivered";
    quality::outcomes::saved("conflict", &checkpoint, &recovered)?;
    assert!(recovered.requests.is_empty());
    assert!(recovered.stderr.contains(delivered), "{}", recovered.stderr);
    assert_eq!(recovered.stdout, "done\n");
    assert_eq!(fs::read_to_string(&file)?, "after");
    let before = fs::read(&checkpoint)?;
    let status = invoke(root, &resume, "/status\n/exit\n", &[], true).await?;
    assert!(status.stderr.contains(delivered), "{}", status.stderr);
    assert!(status.stdout.is_empty());
    assert_eq!(fs::read(&checkpoint)?, before);
    Ok(())
}

#[tokio::test]
async fn refactor_distinguishes_existing_failures_and_tracks_milestones() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(
        host.join("test_case.py"),
        "import unittest\nclass Case(unittest.TestCase):\n def test_valid(self): self.fail('existing')\n",
    )?;
    let run = invoke(
        root,
        &[
            "--name",
            "baseline",
            "--mode",
            "auto",
            "-i",
            "Refactor module\nConstraints: no downloads\nAcceptance: preserve the API",
        ],
        "/plan\n/exit\n",
        &[
            bash("a", "touch /tmp/primary && echo first > value.py"),
            bash("still", "test -e /tmp/primary && echo retained"),
            answer("done"),
        ],
        true,
    )
    .await?;
    assert!(
        run.stderr.contains("BASELINE")
            && run.stderr.contains("MILESTONE")
            && run.stderr.contains("preserve the API"),
        "{}",
        run.stderr
    );
    assert!(
        run.last()?["output"]
            .as_str()
            .is_some_and(|s| s.contains("retained"))
    );
    assert!(run.stdout.contains("pre-existing") && !run.stderr.contains("REPAIR   "));
    Ok(())
}

#[tokio::test]
async fn old_four_tool_edit_without_plan_still_runs_checks() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(
        host.join("test_value.py"),
        "import unittest\nclass Test(unittest.TestCase):\n def test_ok(self): self.assertTrue(True)\n",
    )?;
    invoke(
        root,
        &["--mode", "auto", "--name", "old", "--turns", "1", "Edit"],
        "",
        &[bash("create", "echo once >> edits.txt")],
        false,
    )
    .await?;
    let path = root.join(".onetool/sessions/session-old/state.json");
    let mut snapshot: Value = serde_json::from_slice(&fs::read(&path)?)?;
    snapshot
        .as_object_mut()
        .context("missing state")?
        .remove("plan");
    fs::write(path, serde_json::to_vec(&snapshot)?)?;
    let run = invoke(root, &["--resume", "old"], "", &[answer("Saved")], true).await?;
    assert!(run.stderr.contains("VERIFY   passed"), "{}", run.stderr);
    assert_eq!(fs::read_to_string(host.join("edits.txt"))?, "once\n");
    Ok(())
}

#[tokio::test]
async fn verification_reports_survive_reload_and_ignore_test_names() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(
        host.join("Cargo.toml"),
        "[package]\nname='reports'\nversion='0.1.0'\nedition='2021'\n[lib]\npath='lib.rs'\n",
    )?;
    fs::write(host.join("lib.rs"), "#[test] fn skipped_in_name() {}")?;
    fs::create_dir(host.join("tests"))?;
    fs::write(host.join("tests/extra.rs"), "#[test] fn another() {}")?;
    fs::write(
        host.join("test_main.py"),
        "import unittest\nclass Case(unittest.TestCase):\n def test_valid(self): print('skipped [truncated]')\n",
    )?;
    let run = invoke(
        root,
        &["--name", "reports", "Verify project"],
        "",
        &[answer("Checked")],
        true,
    )
    .await?;
    assert_eq!(run.stdout, "Checked\n", "{}", run.stderr);
    let path = root.join(".onetool/sessions/session-reports/state.json");
    let bytes = fs::read(&path)?;
    let state: Value = serde_json::from_slice(&bytes)?;
    let checks = state["plan"]["checks"]
        .as_array()
        .context("missing checks")?;
    assert_eq!(checks.len(), 2);
    for (check, scope, passed) in [(&checks[0], "Cargo", 2), (&checks[1], "Unittest", 1)] {
        let report = &check["report"];
        assert_eq!(report["scope"], scope);
        assert_eq!(report["exit_code"], 0);
        assert!(report["duration_ms"].as_u64().is_some());
        assert_eq!(report["complete"], true);
        assert_eq!(report["counts"]["passed"], passed);
        assert_eq!(check["outcome"], "passed");
        assert_eq!(check["diagnostic"], "");
        assert!(check["snapshot"].is_string());
    }
    assert_eq!(checks[0]["snapshot"], checks[1]["snapshot"]);
    let view = invoke(root, &["--resume", "reports"], "/plan\n/exit\n", &[], true).await?;
    assert!(
        view.stderr.contains("2 passed") && view.stderr.contains("1 passed"),
        "{}",
        view.stderr
    );
    assert_eq!(fs::read(path)?, bytes);
    Ok(())
}

#[tokio::test]
async fn blocked_skipped_and_exhausted_are_not_success() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    for (name, body, expected) in [
        (
            "missing",
            "import no_such_dependency_onetool",
            "blocked: dependency",
        ),
        ("empty", "# no tests", "skipped"),
        (
            "truncated",
            "import unittest, sys\nclass Case(unittest.TestCase):\n def test_noisy(self): print('x' * (1 << 20), file=sys.stderr)",
            "skipped",
        ),
        (
            "skip",
            "import unittest\nclass Case(unittest.TestCase):\n def test_a(self): self.skipTest('later')",
            "skipped",
        ),
    ] {
        fs::write(host.join("test_sample.py"), body)?;
        let check = invoke(
            root,
            &["--name", name, "Verify this project"],
            "",
            &[
                bash("write", "echo mutated > test_sample.py"),
                answer("All green"),
            ],
            true,
        )
        .await?;
        assert_eq!(fs::read_to_string(host.join("test_sample.py"))?, body);
        assert!(
            check.stdout.starts_with("Not verified:") && check.stdout.contains(expected),
            "{}",
            check.stdout
        );
        assert!(!check.stderr.contains("VERIFY   passed") && !check.stderr.contains("REPAIR   "));
        let path = root.join(format!(".onetool/sessions/session-{name}/state.json"));
        let state: Value = serde_json::from_slice(&fs::read(path)?)?;
        let report = &state["plan"]["checks"][0]["report"];
        assert_eq!(report["truncated"], name == "truncated");
        assert_eq!(report["complete"], name != "truncated");
        match name {
            "missing" => assert_eq!(report["exit_code"], 1),
            "truncated" => assert!(report["counts"].is_null()),
            "skip" => assert_eq!(report["counts"]["skipped"], 1),
            "empty" => assert_eq!(report["counts"]["passed"], 0),
            _ => unreachable!(),
        }
    }
    // A claim of success may only appear on screen, marked and on request.
    for (name, details) in [("unknown", "on"), ("private", "off")] {
        let unknown = invoke(
            root,
            &[
                "--name",
                name,
                "--isolated",
                "--tool-details",
                details,
                "Verify tests",
            ],
            "",
            &[answer("all tests passed")],
            true,
        )
        .await?;
        assert!(unknown.stdout.starts_with("Not verified:"));
        assert!(!unknown.stdout.contains("all tests passed"));
        let shown = unknown
            .stderr
            .replace("\r\n", "\n")
            .contains("MODEL SAID  not verified, not part of the answer\n  | all tests passed\n");
        assert_eq!(shown, details == "on", "{}", unknown.stderr);
        assert_eq!(unknown.stderr.contains("all tests passed"), shown);
    }
    fs::write(host.join("test_sample.py"), "def invalid(:")?;
    let fail = invoke(
        root,
        &["--name", "bounded", "Fix syntax"],
        "",
        &[
            bash("edit", "echo 'def invalid1(:' > test_sample.py"),
            answer("ready"),
            bash("retry", "echo 'def invalid2(:' > test_sample.py"),
            answer("ready"),
            bash("again", "echo 'def invalid3(:' > test_sample.py"),
            answer("ready"),
        ],
        true,
    )
    .await?;
    assert_eq!(fail.stderr.matches("REPAIR   ").count(), 2);
    let stalled = invoke(
        root,
        &["--name", "unchanged", "Fix syntax"],
        "",
        &[answer("done"), answer("done again")],
        true,
    )
    .await?;
    assert_eq!(stalled.stderr.matches("REPAIR   ").count(), 1);
    assert!(stalled.stdout.contains("No new snapshot"));
    assert!(fail.stdout.contains("Not verified: failed: compilation"));
    Ok(())
}

#[tokio::test]
async fn mixed_checks_rerun_regressions_and_never_promote_a_partial_pass() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::create_dir(host.join("tests"))?;
    fs::write(
        host.join("test_root.py"),
        "import unittest\nclass Case(unittest.TestCase):\n def test_valid(self): self.assertTrue(True)\n",
    )?;
    fs::write(
        host.join("tests/test_nested.py"),
        "import unittest, value\nclass Case(unittest.TestCase):\n def test_valid(self): self.assertEqual(value.number,2)\n",
    )?;
    let fixed = invoke(
        root,
        &["--mode", "auto", "--name", "mixed", "Edit value"],
        "",
        &[
            bash("start", "echo 'number = 1' > value.py"),
            answer("done"),
            bash("repair", "echo 'number = 2' > value.py"),
            answer("fixed"),
        ],
        true,
    )
    .await?;
    assert_eq!(
        fixed
            .stderr
            .matches("Check | root test*.py: Python unittest discovery: running")
            .count(),
        2
    );
    assert_eq!(
        fixed
            .stderr
            .matches("Check | tests/test*.py: Python unittest discovery in tests/: running")
            .count(),
        2
    );
    assert_eq!(fixed.stdout, "fixed\n");
    fs::write(
        host.join("tests/test_nested.py"),
        "import onetool_missing_module",
    )?;
    let blocked = invoke(
        root,
        &["--resume", "mixed", "Verify project"],
        "",
        &[answer("all good")],
        true,
    )
    .await?;
    assert!(
        blocked
            .stdout
            .starts_with("Not verified: blocked: dependency")
    );
    assert!(!blocked.stdout.contains("all good"));
    Ok(())
}

#[tokio::test]
async fn equivalent_reads_stop_after_three_with_no_progress() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    fs::write(root.join("project Ω/value.py"), "value = 1")?;
    let run = invoke(
        root,
        &["--name", "loop", "--turns", "3", "Edit value"],
        "",
        &[
            bash("a", "cat value.py"),
            bash("b", "cat   ./value.py"),
            bash("c", "cat -- value.py"),
        ],
        false,
    )
    .await?;
    let state = quality::outcomes::saved(
        "stall",
        &root.join(".onetool/sessions/session-loop/state.json"),
        &run,
    )?;
    assert_eq!(state["completed"], 0);
    assert_eq!(fs::read(root.join("project Ω/value.py"))?, b"value = 1");
    assert!(run.stderr.contains("Bash loop"), "{}", run.stderr);
    assert_eq!(run.stderr.matches("Checkpoint saved").count(), 3);
    Ok(())
}

fn replace(id: &str, old: &str, new: &str) -> Value {
    file_call(
        id,
        "apply_patch",
        json!({"path":"value.py", "old_text":old, "new_text":new}),
    )
}

#[tokio::test]
async fn inspection_rejects_writes_and_plan_survives_reload() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let file = root.join("project Ω/value.py");
    fs::write(&file, "value = 1")?;
    turns::scenario(root, "inspect")?;
    let run = invoke(
        root,
        &["--name", "inspect", "What is the value?"],
        "",
        &[
            bash("bad", "echo changed > value.py"),
            replace("worse", "1", "2"),
            file_call(
                "read",
                "read_file",
                json!({"path":"value.py", "start_line":1, "end_line":1}),
            ),
            answer("One"),
        ],
        true,
    )
    .await?;
    assert_eq!(fs::read_to_string(file)?, "value = 1");
    assert!(
        run.last()?["output"]
            .as_str()
            .is_some_and(|s| s.contains("value = 1"))
    );
    let view = invoke(root, &["--resume", "inspect"], "/plan\n/exit\n", &[], true).await?;
    assert!(view.stdout.is_empty() && view.requests.is_empty());
    for key in [
        "inspection",
        "What is the value?",
        "Constraints",
        "Acceptance",
        "1.",
    ] {
        assert!(view.stderr.contains(key), "{}", view.stderr);
    }
    Ok(())
}

#[tokio::test]
async fn bug_without_initial_suite_reproduces_before_fixing() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(host.join("value.py"), "value = 0")?;
    let run = invoke(
        root,
        &["--mode", "auto", "--name", "regression", "Fix value and add a regression test"],
        "",
        &[
            bash("case", "printf 'import unittest, value\\nclass Test(unittest.TestCase):\\n def test_value(self): self.assertEqual(value.value, 42)\\n' > test_value.py"),
            replace("fix", "0", "42"),
            answer("Fixed"),
        ],
        true,
    )
    .await?;
    let (_, after_red) = run
        .stderr
        .split_once("VERIFY   failed: assertion")
        .context("no failing reproduction before the fix")?;
    assert!(after_red.contains("VERIFY   passed"));
    assert!(
        run.requests[1]["instructions"]
            .as_str()
            .is_some_and(|s| s.contains("failed: assertion"))
    );
    assert_eq!(fs::read_to_string(host.join("value.py"))?, "value = 42");
    assert!(host.join("test_value.py").is_file());
    Ok(())
}

#[tokio::test]
async fn repair_survives_interruption_and_rechecks_snapshot() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(host.join("value.py"), "value = 0")?;
    fs::write(
        host.join("test_value.py"),
        "import unittest, value\nclass Test(unittest.TestCase):\n def test_value(self): self.assertEqual(value.value, 42)\n",
    )?;
    let paused = invoke(
        root,
        &[
            "--mode",
            "auto",
            "--name",
            "repair",
            "--turns",
            "3",
            "Fix value",
        ],
        "",
        &[
            replace("first", "0", "41"),
            answer("Done too early"),
            bash(
                "fix",
                "echo 'value = 42' > value.py && echo once >> edits.txt",
            ),
        ],
        false,
    )
    .await?;
    assert!(paused.stdout.is_empty() && paused.stderr.contains("assertion"));
    assert!(paused.requests[2].to_string().contains("AssertionError"));
    assert_eq!(fs::read_to_string(host.join("value.py"))?, "value = 0");
    let done = invoke(
        root,
        &["--resume", "repair", "-i"],
        "/plan\n/exit\n",
        &[answer("Fixed")],
        true,
    )
    .await?;
    let saved = quality::outcomes::saved(
        "repair",
        &root.join(".onetool/sessions/session-repair/state.json"),
        &done,
    )?;
    assert_eq!(saved["plan"]["repairs"], 1);
    assert_eq!(saved["plan"]["checks"][0]["outcome"], "passed");
    assert_eq!(done.last()?["call_id"], "fix");
    assert_eq!(done.stdout, "Fixed\n");
    assert!(
        done.stderr.contains("Turn 4 | model") && done.stderr.contains("VERIFY   passed"),
        "{}",
        done.stderr
    );
    assert_eq!(fs::read_to_string(host.join("edits.txt"))?, "once\n");
    assert_eq!(fs::read_to_string(host.join("value.py"))?, "value = 42\n");
    fs::write(host.join("value.py"), "host edit")?;
    let checks = invoke(
        root,
        &["--resume", "repair"],
        "/verify grep -q 42 value.py && echo changed > value.py\n/verify\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(checks.requests.is_empty() && checks.stdout.is_empty());
    assert_eq!(
        checks.stderr.matches("VERIFY   passed").count(),
        2,
        "{}",
        checks.stderr
    );
    assert_eq!(fs::read_to_string(host.join("value.py"))?, "host edit");
    Ok(())
}

#[tokio::test]
async fn repair_failing_rust_build() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    let manifest =
        "[package]\nname = 'sample'\nversion = '0.1.0'\nedition = '2021'\n[lib]\npath = 'lib.rs'\n";
    let broken =
        "pub fn value() -> u32 { missing }\n#[test] fn check() { assert_eq!(value(), 42); }\n";
    fs::write(host.join("Cargo.toml"), manifest)?;
    fs::write(host.join("lib.rs"), broken)?;
    turns::scenario(root, "build")?;
    let run = invoke(
        root,
        &[
            "--name",
            "build",
            "--mode",
            "auto",
            "--turns",
            "2",
            "Fix the Rust compilation error in value(). Keep the test intact.",
        ],
        "",
        &[
            file_call(
                "fix",
                "apply_patch",
                json!({"path":"lib.rs", "old_text":"missing", "new_text":"42"}),
            ),
            answer("Fixed"),
        ],
        true,
    )
    .await?;
    let (_, after_error) = run
        .stderr
        .split_once("VERIFY   failed: compilation")
        .context("expected a compiler error before the patch")?;
    assert!(after_error.contains("VERIFY   passed"));
    assert!(after_error.contains("verification: passed | publication: sync complete"));
    assert_eq!(run.stdout, "Fixed\n");
    assert_eq!(fs::read_to_string(host.join("Cargo.toml"))?, manifest);
    assert_eq!(
        fs::read_to_string(host.join("lib.rs"))?,
        broken.replace("missing", "42")
    );
    Ok(())
}

#[tokio::test]
async fn failure_comparison_survives_resume_and_requests_repair_for_a_regression() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(host.join("value.py"), "number = 1\n")?;
    fs::write(
        host.join("test_case.py"),
        "import unittest, value\nclass Case(unittest.TestCase):\n def test_existing(self): self.fail('existing')\n def test_resolved(self): self.assertEqual(value.number, 2)\n def test_new(self): self.assertEqual(value.number, 1)\n",
    )?;
    let run = invoke(
        root,
        &["--name", "compare", "Refactor value.py"],
        "",
        &[
            replace("edit", "number = 1", "number = 2"),
            answer("done"),
            answer("unchanged"),
        ],
        true,
    )
    .await?;
    assert_eq!(run.stderr.matches("REPAIR   ").count(), 1, "{}", run.stderr);
    assert!(run.stdout.contains("No new snapshot") && !run.stdout.contains("pre-existing"));
    let path = root.join(".onetool/sessions/session-compare/state.json");
    let saved = fs::read(&path)?;
    let view = invoke(root, &["--resume", "compare"], "/plan\n/exit\n", &[], true).await?;
    assert!(
        view.stderr
            .contains("Failures: 1 new, 1 existing, 1 resolved, 0 unknown"),
        "{}",
        view.stderr
    );
    assert_eq!(fs::read(path)?, saved);
    Ok(())
}

#[tokio::test]
async fn failure_comparison_recognizes_the_same_cargo_target_after_repair() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(
        host.join("Cargo.toml"),
        "[package]\nname='comparison'\nversion='0.1.0'\nedition='2021'\n[lib]\npath='lib.rs'\n",
    )?;
    fs::write(
        host.join("lib.rs"),
        "fn value() -> u8 { 1 }\n#[test] fn check() { assert_eq!(value(), 2); }\n",
    )?;
    let run = invoke(
        root,
        &[
            "--mode",
            "auto",
            "--name",
            "rust-compare",
            "-i",
            "Fix value()",
        ],
        "/plan\n/exit\n",
        &[
            file_call(
                "fix",
                "apply_patch",
                json!({"path":"lib.rs", "old_text":"{ 1 }", "new_text":"{ 2 }"}),
            ),
            answer("Fixed"),
        ],
        true,
    )
    .await?;
    assert_eq!(run.stdout, "Fixed\n");
    assert!(
        run.stderr
            .contains("Failures: 0 new, 0 existing, 1 resolved, 0 unknown"),
        "{}",
        run.stderr
    );
    Ok(())
}

mod automation;
mod budgets;
mod config;
mod derived;
mod diagnostics;
mod exits;
mod invalid;
mod manual_compact;
mod memory;
mod milestones;
mod modes;
mod only;
mod protect;
mod publication;
mod quality;
mod reads;
mod repairs;
mod restore;
mod results;
mod retention;
mod skips;
mod storage;
mod structured;
mod terminal;
