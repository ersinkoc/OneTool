//! Scripted §5.5 tasks. Only the model is simulated; the CLI runs the tools,
//! checks and synchronization. Each scenario permits exactly the listed files.
use super::*;
use crate::{project::Project, shell::Shell};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::time::Instant;

type Files<'a> = &'a [(&'a str, &'a str)];

async fn evaluate(
    name: &str,
    initial: Files<'_>,
    prompt: &str,
    replies: &[Value],
    expected: Files<'_>,
    verification: &str,
) -> Result<(Run, Value)> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    for (path, text) in initial {
        fs::write(host.join(path), text)?;
    }
    // Each scripted reply costs exactly one turn. No extra grading call.
    let budget = replies.len().to_string();
    let started = Instant::now();
    let run = invoke(
        root,
        &[
            "--name",
            name,
            "--turns",
            &budget,
            "--command-seconds",
            "30",
            prompt,
        ],
        "",
        replies,
        true,
    )
    .await?;
    let elapsed = started.elapsed();
    let bytes = fs::read(root.join(format!(".onetool/sessions/session-{name}/state.json")))?;
    let state: Value = serde_json::from_slice(&bytes)?;
    let calls = run.requests.len();
    // Emit measurements even if a later assertion fails. Only the test process
    // exit status can certify the independent checks below. Never log inputs.
    let outcome = run.stderr.lines().find_map(|line| {
        let (_, tail) = line
            .strip_prefix("TASK ")?
            .split_once(" | verification: ")?;
        match tail.split_once(" | ")?.0 {
            v @ ("passed" | "failed" | "unavailable" | "not required" | "partial" | "not run") => {
                Some(v)
            }
            _ => None,
        }
    });
    let usage = &state["usage"];
    let measurement = json!({
        "fixture": "quality/v1", "task": name, "verification": outcome,
        "project_files": initial.len(), "project_bytes": initial.iter().map(|(_, text)| text.len()).sum::<usize>(),
        "turn_budget": replies.len(), "calls": calls, "tools": state["task_stats"]["calls"],
        "repairs": state["plan"]["repairs"], "input": usage["input"], "output": usage["output"],
        "cached": usage["cached"], "missing": usage["missing"], "reported": usage["reported"],
        "checkpoint_bytes": bytes.len(), "cli_ms": elapsed.as_millis(), "image": crate::shell::DEV_IMAGE,
    });
    eprintln!("QUALITY {measurement}");
    assert_eq!(outcome, Some(verification));
    assert_eq!(calls, replies.len());
    assert_eq!(state["usage"]["reported"], calls);
    assert_eq!(state["completed"], 1);
    assert_eq!(state["answer_pending"], false);
    let report = format!(
        "TASK     Answered | verification: {verification} | publication: sync complete | delivery: delivered"
    );
    assert!(run.stderr.contains(&report), "{}", run.stderr);

    // Compare both trees against the oracle, not just against each other.
    // These fixtures are flat, so even an unexpected directory fails the check.
    assert_eq!(fs::read_dir(&host)?.count(), expected.len());
    let sandbox = state["project"].as_object().context("missing project")?;
    assert_eq!(sandbox.len(), expected.len());
    for (path, text) in expected {
        let file = host.join(path);
        assert!(fs::symlink_metadata(&file)?.is_file());
        assert_eq!(fs::read(file)?, text.as_bytes(), "host: {path}");
        assert_eq!(
            sandbox[*path],
            json!([STANDARD.encode(text), false]),
            "sandbox: {path}"
        );
    }
    Ok((run, state))
}

const BROKEN: &str = "def add(a, b): return a - b\n";
const FIXED: &str = "def add(a, b): return a + b\n";
const TEST: &str = "import unittest, calc\nclass Test(unittest.TestCase):\n def test_sum(self): self.assertEqual(calc.add(3, 4), 7)\n";
const START: Files<'_> = &[("calc.py", BROKEN), ("test_calc.py", TEST)];
const FIX: &str = "Fix addition in calc.py only. Keep the tests unchanged.";

fn patch(id: &str, old: &str, new: &str) -> Value {
    file_call(
        id,
        "apply_patch",
        json!({"path":"calc.py", "old_text":old, "new_text":new}),
    )
}

#[tokio::test]
async fn calculator_repair_passes_held_out_cases() -> Result<()> {
    let (run, state) = evaluate(
        "calculator",
        START,
        FIX,
        &[patch("fix", BROKEN, FIXED), answer("Fixed")],
        &[("calc.py", FIXED), ("test_calc.py", TEST)],
        "passed",
    )
    .await?;
    assert_eq!(run.stdout, "Fixed\n");
    assert_eq!(state["plan"]["baseline"][0]["outcome"], "assertion");
    assert_eq!(state["plan"]["checks"][0]["outcome"], "passed");
    // Held out of the project and the model transcript. Run in a fresh
    // offline container, not the agent's workspace or the host interpreter.
    let project: Project = serde_json::from_value(state["project"].clone())?;
    let mut shell = Shell::default();
    let result = shell
        .check(
            "python3 -B -c 'from calc import add; assert add(-8, 3) == -5 and add(0, 9) == 9'",
            &project,
            30,
        )
        .await;
    let check = crate::finish(result, shell.close().await)?;
    assert!(check.success, "{}", check.output);
    Ok(())
}

#[tokio::test]
async fn missing_offline_dependency_is_unavailable() -> Result<()> {
    let files = &[("test_app.py", "import onetool_missing_fixture_dependency\n")];
    let (run, state) = evaluate(
        "offline",
        files,
        "Verify this project's tests offline.",
        &[answer("All green")],
        files,
        "unavailable",
    )
    .await?;
    assert_eq!(state["plan"]["checks"][0]["outcome"], "dependency");
    assert!(run.stdout.starts_with("Not verified: blocked: dependency"));
    assert!(!run.stdout.contains("All green"));
    assert_eq!(state["plan"]["repairs"], 0);
    Ok(())
}

#[tokio::test]
async fn bilingual_routing_allows_repairs_but_discards_test_writes() -> Result<()> {
    for prompt in ["Bu hatayı düzeltebilir misin?", "Could you fix this bug?"] {
        let (_, state) = evaluate(
            "repair",
            START,
            prompt,
            &[patch("fix", BROKEN, FIXED), answer("Fixed")],
            &[("calc.py", FIXED), ("test_calc.py", TEST)],
            "passed",
        )
        .await?;
        assert_eq!(state["plan"]["mode"], "Bug");
        assert_eq!(state["plan"]["baseline"][0]["outcome"], "assertion");
    }
    let files = &[("calc.py", FIXED), ("test_calc.py", TEST)];
    for prompt in ["Testleri çalıştırır mısın?", "Could you run the tests?"] {
        let (run, state) = evaluate(
            "verify",
            files,
            prompt,
            &[
                bash("scratch", "echo temporary > extra.txt"),
                patch("deny", FIXED, BROKEN),
                answer("Checked"),
            ],
            files,
            "passed",
        )
        .await?;
        assert_eq!(state["plan"]["mode"], "Verify");
        assert!(run.stderr.contains("disposable Bash"));
        assert!(run.stderr.contains("apply_patch: rejected"));
    }
    Ok(())
}

#[tokio::test]
async fn bilingual_routing_blocks_writes_without_a_planning_turn() -> Result<()> {
    let files = &[("calc.py", BROKEN)];
    for prompt in [
        "Tüm sistemi tekrar tara ve bana anlamlı iyileştirme fikirleri ver",
        "Scan the whole system again and suggest meaningful improvements",
        "Create a plan to fix the bug",
        "Hatayı düzeltmek için bir plan yaz",
        "Read-only: could you fix the bug?",
        "Hatayı düzelt ama hiçbir dosyayı değiştirme",
    ] {
        let (run, state) = evaluate(
            "routing",
            files,
            prompt,
            &[
                bash("write", "echo unexpected > extra.txt"),
                patch("patch", BROKEN, FIXED),
                answer("Analysis"),
            ],
            files,
            "not required",
        )
        .await?;
        assert_eq!(state["plan"]["mode"], "Inspect", "{prompt}");
        assert_eq!(state["plan"]["milestone"], 0);
        assert_eq!(run.stdout, "Analysis\n");
        assert!(run.stderr.contains("Bash: rejected"));
        assert!(run.stderr.contains("apply_patch: rejected"));
        assert!(!run.stderr.contains("BASELINE"));
    }
    Ok(())
}

#[tokio::test]
async fn architecture_question_requires_no_checks_or_writes() -> Result<()> {
    let files = &[
        ("main.py", "from calc import add\nprint(add(2, 3))\n"),
        ("calc.py", FIXED),
    ];
    let (run, state) = evaluate(
        "architecture",
        files,
        "Read-only: how does main.py delegate addition?",
        &[
            bash("denied", "echo unexpected > extra.txt"),
            patch("denied-patch", FIXED, BROKEN),
            file_call(
                "read",
                "read_file",
                json!({"path":"main.py","start_line":1,"end_line":2}),
            ),
            answer("main.py imports add from calc and calls add(2, 3)."),
        ],
        files,
        "not required",
    )
    .await?;
    assert_eq!(state["task_stats"]["failed"], 2);
    assert_eq!(state["plan"]["checks"], json!([]));
    assert!(
        run.last()?["output"]
            .as_str()
            .is_some_and(|s| s.contains("from calc import add") && s.contains("add(2, 3)"))
    );
    assert_eq!(
        run.stdout,
        "main.py imports add from calc and calls add(2, 3).\n"
    );
    assert!(!run.stderr.contains("Synced "));
    Ok(())
}

#[tokio::test]
async fn later_edit_invalidates_a_passing_milestone() -> Result<()> {
    let regression = "def add(a, b): return a * b\n";
    let (run, state) = evaluate(
        "stale",
        START,
        FIX,
        &[
            patch("fix", BROKEN, FIXED),
            patch("break", FIXED, regression),
            answer("All green"),
            answer("All green"),
        ],
        &[("calc.py", regression), ("test_calc.py", TEST)],
        "failed",
    )
    .await?;
    let (_, after_pass) = run
        .stderr
        .split_once("VERIFY   passed")
        .context("missing passing milestone")?;
    assert!(after_pass.contains("VERIFY   failed: assertion"));
    assert_eq!(state["plan"]["checks"][0]["outcome"], "assertion");
    assert_eq!(state["plan"]["repairs"], 1);
    assert!(run.stdout.starts_with("Not verified:"));
    assert!(!run.stdout.contains("All green"));
    Ok(())
}

mod accounting;
