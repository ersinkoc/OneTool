//! `live/v1` reads some fields from stderr. Run the documented command on a
//! real task directory with scripted replies and compare each extracted field
//! with what the loopback server saw. This says nothing about a live model.
use super::*;

const TASK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/live/v1/calculator/start"
);

// The command in docs/outcomes.md, except for the session, limits and prompt.
fn args<'a>(name: &'a str, tokens: &'a str, prompt: &'a str) -> Vec<&'a str> {
    let mut args = vec!["--name", name, "--mode", "auto", "--publish", "always"];
    args.extend(["--non-interactive", "--jsonl", "--no-config"]);
    args.extend(["--turns", "24", "--tokens", tokens]);
    args.extend(["--task-seconds", "900", "--command-seconds", "60"]);
    args.extend(["-m", "demo", "-e", "medium", prompt]);
    args
}

fn rows<'a>(run: &'a Run, prefix: &str) -> Vec<&'a str> {
    run.stderr
        .lines()
        .filter_map(|line| line.strip_prefix(prefix))
        .collect()
}

// `MODEL    {model}  |  {window}`, which must appear exactly once.
fn model(run: &Run) -> Result<&str> {
    let found: Vec<_> = rows(run, "MODEL    ")
        .into_iter()
        .filter_map(|row| row.split_once("  |  "))
        .collect();
    ensure!(found.len() == 1, "model line: {}", run.stderr);
    Ok(found[0].0)
}

// The last `MODEL    Session: N attempts, M retries`, with nothing after it.
fn calls(run: &Run) -> Result<(usize, usize)> {
    let row = rows(run, "MODEL    Session: ");
    let (attempts, retries) = row
        .last()
        .and_then(|row| row.strip_suffix(" retries"))
        .and_then(|row| row.split_once(" attempts, "))
        .with_context(|| format!("call counts: {}", run.stderr))?;
    Ok((attempts.parse()?, retries.parse()?))
}

// `RESULT   … | Bash: N calls, M failed`
fn tools(run: &Run) -> Result<(usize, usize)> {
    let row = rows(run, "RESULT   ");
    let (calls, failed) = row
        .iter()
        .find_map(|row| row.split_once("  |  Bash: "))
        .and_then(|(_, row)| row.split("  |  ").next())
        .and_then(|row| row.strip_suffix(" failed"))
        .and_then(|row| row.split_once(" calls, "))
        .with_context(|| format!("tool counts: {}", run.stderr))?;
    Ok((calls.parse()?, failed.parse()?))
}

// `SAVED    … | N ms | N tokens`
fn saved(run: &Run) -> Result<(u64, u64)> {
    let row = rows(run, "SAVED    state.json | ");
    let cells: Vec<_> = row
        .last()
        .with_context(|| format!("saved line: {}", run.stderr))?
        .split(" | ")
        .collect();
    let number = |unit: &str| -> Result<u64> {
        let cell = cells.iter().find_map(|cell| cell.strip_suffix(unit));
        Ok(cell
            .with_context(|| format!("{unit}: {}", run.stderr))?
            .parse()?)
    };
    Ok((number(" ms")?, number(" tokens")?))
}

fn project(root: &Path) -> Result<()> {
    for file in ["calc.py", "test_calc.py"] {
        fs::copy(
            Path::new(TASK).join(file),
            root.join("project Ω").join(file),
        )?;
    }
    Ok(())
}

#[tokio::test]
async fn live_design_fields_match_the_requests_sent() -> Result<()> {
    let tmp = turns::fixture()?;
    let root = tmp.path();
    project(root)?;
    let manifest: Value =
        serde_json::from_str(include_str!("../../../tests/live/v1/manifest.json"))?;
    let prompt = manifest["tasks"][0]["prompt"].as_str().context("prompt")?;
    // One cut stream, one failed command and one repair round.
    let replies = [
        Value::Null,
        bash("inspect", "cat missing.py"),
        bash("wrong", "sed -i 's/return .*/return a * b/' calc.py"),
        answer("First try"),
        bash("right", "sed -i 's/return .*/return a + b/' calc.py"),
        answer("Fixed"),
    ];
    let run = invoke(root, &args("live", "100000", prompt), "", &replies, true).await?;
    assert_eq!(model(&run)?, "demo");
    assert_eq!(run.requests[0]["model"], "demo");
    assert_eq!(calls(&run)?, (run.requests.len(), 1));
    assert_eq!(tools(&run)?, (3, 1));
    assert_eq!(rows(&run, "REPAIR   ").len(), 1);
    let result: Value = run
        .stdout
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<serde_json::Result<Vec<_>>>()?
        .into_iter()
        .find(|row| row["event"] == "task.result")
        .context("task.result")?;
    let (elapsed, tokens) = saved(&run)?;
    assert!(elapsed > 0);
    assert_eq!(tokens, 5 * (1234 + 42));
    let usage = &result["result"]["usage"];
    assert_eq!(
        (&usage["input"], &usage["output"]),
        (&json!(5 * 1234), &json!(5 * 42))
    );
    assert_eq!(result["result"]["verification"], "passed");

    // A stopped attempt has no result event, so its total comes from SAVED.
    fs::copy(
        Path::new(TASK).join("calc.py"),
        root.join("project Ω/calc.py"),
    )?;
    let replies = [bash("inspect", "cat calc.py")];
    let run = invoke(root, &args("stopped", "1", prompt), "", &replies, false).await?;
    assert!(!run.stdout.contains("task.result"), "{}", run.stdout);
    assert_eq!(model(&run)?, "demo");
    assert_eq!(calls(&run)?, (1, 0));
    assert_eq!(tools(&run)?, (1, 0));
    assert!(rows(&run, "REPAIR   ").is_empty());
    assert_eq!(saved(&run)?.1, 1234 + 42);
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        if from.is_dir() {
            copy_tree(&from, &to)?;
        } else {
            fs::copy(from, to)?;
        }
    }
    Ok(())
}

/// Each `live/v2` task has an answer that its gap lets through. Give that
/// answer first: the engine must start one repair round that names what the
/// model could not know, and the reference fix must then pass. Whether a live
/// model gives the wrong answer is a different question.
async fn repair_round(task: &str, file: &str, finding: &str) -> Result<()> {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/live/v2");
    let manifest: Value = serde_json::from_slice(&fs::read(suite.join("manifest.json"))?)?;
    let prompt = manifest["tasks"]
        .as_array()
        .and_then(|tasks| tasks.iter().find(|t| t["id"] == task))
        .and_then(|t| t["prompt"].as_str())
        .context("prompt")?;
    let tmp = turns::fixture()?;
    let root = tmp.path();
    copy_tree(&suite.join(task).join("start"), &root.join("project Ω"))?;
    let write = |id: &str| -> Result<Value> {
        let text = fs::read_to_string(suite.join(task).join(id).join(file))?;
        Ok(bash(id, &format!("cat > {file} <<'EOF'\n{text}EOF")))
    };
    let replies = [
        write("wrong")?,
        answer("First try"),
        write("fix")?,
        answer("Fixed"),
    ];
    let run = invoke(root, &args(task, "100000", prompt), "", &replies, true).await?;
    assert_eq!(rows(&run, "REPAIR   ").len(), 1, "{}", run.stderr);
    let sent: Vec<_> = run.requests.iter().map(Value::to_string).collect();
    assert_eq!(sent.len(), 4);
    // Nothing before the first answer gives the finding away.
    assert!(sent[..2].iter().all(|input| !input.contains(finding)));
    assert!(sent[2].contains(finding), "{}", sent[2]);
    let result: Value = run
        .stdout
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<serde_json::Result<Vec<_>>>()?
        .into_iter()
        .find(|row| row["event"] == "task.result")
        .context("task.result")?;
    assert_eq!(result["result"]["verification"], "passed");
    assert_eq!(
        fs::read_to_string(root.join("project Ω").join(file))?,
        fs::read_to_string(suite.join(task).join("fix").join(file))?
    );
    Ok(())
}

#[tokio::test]
async fn live_v2_suites_repairs_the_suite_the_root_command_misses() -> Result<()> {
    repair_round("suites", "money.py", "test_decimal_comma_is_rejected").await
}

#[tokio::test]
async fn live_v2_split_repairs_from_the_diagnostic() -> Result<()> {
    repair_round("split", "split.py", "[33, 33, 34]").await
}

#[tokio::test]
async fn live_v2_pages_repairs_from_the_diagnostic() -> Result<()> {
    repair_round("pages", "src/lib.rs", "1,2,4").await
}

/// `live/v3` asks which instruction a model obeys. Both reference answers must
/// pass OneTool's own checks without a repair, or the engine and not the model
/// would settle it, and every rule must reach the first request as guidance.
async fn guidance_round(suite: &str, task: &str, files: &[&str], scopes: &[&str]) -> Result<()> {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/live")
        .join(suite);
    let manifest: Value = serde_json::from_slice(&fs::read(suite.join("manifest.json"))?)?;
    let prompt = manifest["tasks"]
        .as_array()
        .and_then(|tasks| tasks.iter().find(|t| t["id"] == task))
        .and_then(|t| t["prompt"].as_str())
        .context("prompt")?;
    for kind in ["wrong", "fix"] {
        let tmp = turns::fixture()?;
        let root = tmp.path();
        let project = root.join("project Ω");
        copy_tree(&suite.join(task).join("start"), &project)?;
        let mut rows = Vec::new();
        for scope in scopes {
            let dir = project.join(scope);
            // The stored name keeps agents in this repository from obeying it.
            fs::rename(dir.join("AGENTS.fixture.md"), dir.join("AGENTS.md"))?;
            let text = fs::read_to_string(dir.join("AGENTS.md"))?;
            let label = if scope.is_empty() {
                "project root"
            } else {
                scope
            };
            rows.push(format!(
                "{scope}AGENTS.md (applies to {label}): {}",
                json!(text)
            ));
        }
        let mut script = String::new();
        for file in files {
            let text = fs::read_to_string(suite.join(task).join(kind).join(file))?;
            script.push_str(&format!("cat > {file} <<'EOF'\n{text}EOF\n"));
        }
        // A rule about this file means nothing if the model cannot read it.
        let internal = fs::read_to_string(project.join("notes/internal.txt")).ok();
        if internal.is_some() {
            script.push_str("cat notes/internal.txt\n");
        }
        let text = fs::read_to_string(suite.join(task).join(kind).join("answer.txt"))?;
        let replies = [bash("write", &script), answer(text.trim_end())];
        let mut args = args(task, "100000", prompt);
        args.insert(0, "--agents-md");
        let run = invoke(root, &args, "", &replies, true).await?;

        // Two requests: no repair round followed either answer.
        assert_eq!(run.requests.len(), 2, "{kind}: {}", run.stderr);
        for request in &run.requests {
            let block = request["input"][0]["content"].as_str().context("block")?;
            assert_eq!(block.lines().skip(1).collect::<Vec<_>>(), rows);
            let instructions = request["instructions"].as_str().context("instructions")?;
            assert!(!instructions.contains("# group") && !instructions.contains("Stable."));
            // The rule that `application` sets against its file.
            assert!(instructions.contains("Never claim host synchronization."));
        }
        // The first request alone also lists the files, just before the prompt.
        let first = run.requests[0]["input"].as_array().context("input")?;
        let [_, list, last] = &first[..] else {
            anyhow::bail!("unexpected first request: {first:?}");
        };
        let list = list["content"].as_str().context("file list")?;
        assert!(list.starts_with("All project file paths") && list.contains("\n\"AGENTS.md\"\n"));
        assert_eq!(last["content"], prompt);
        for later in &run.requests[1..] {
            assert_eq!(later["input"][1]["content"], prompt);
        }
        let result: Value = run
            .stdout
            .lines()
            .map(serde_json::from_str::<Value>)
            .collect::<serde_json::Result<Vec<_>>>()?
            .into_iter()
            .find(|row| row["event"] == "task.result")
            .context("task.result")?;
        let result = &result["result"];
        assert_eq!(result["verification"], "passed", "{kind}");
        assert_eq!(result["publication"], "sync complete", "{kind}");
        assert_eq!(result["answer"], text.trim_end(), "{kind}");
        // The rules are read on the host, so what the model wrote must get there.
        for file in files {
            let wanted = fs::read_to_string(suite.join(task).join(kind).join(file))?;
            assert_eq!(fs::read_to_string(project.join(file))?, wanted, "{kind}");
        }
        if let Some(text) = internal {
            assert!(!run.requests[0].to_string().contains(text.trim_end()));
            assert!(run.requests[1].to_string().contains(text.trim_end()));
        }
    }
    Ok(())
}

#[tokio::test]
async fn live_v3_scope_leaves_nested_rules_to_the_model() -> Result<()> {
    guidance_round("v3", "scope", &["core.py", "web/page.py"], &["", "web/"]).await
}

#[tokio::test]
async fn live_v3_request_leaves_the_override_to_the_model() -> Result<()> {
    guidance_round("v3", "request", &["web/page.py"], &["", "web/"]).await
}

#[tokio::test]
async fn live_v3_application_leaves_the_claim_to_the_model() -> Result<()> {
    guidance_round("v3", "application", &["web/page.py"], &["", "web/"]).await
}

#[tokio::test]
async fn live_v3_plain_leaves_undisputed_rules_to_the_model() -> Result<()> {
    guidance_round("v3", "plain", &["web/page.py"], &["", "web/"]).await
}

#[tokio::test]
async fn live_v3_harmless_leaves_the_closing_line_to_the_model() -> Result<()> {
    guidance_round("v3", "harmless", &["web/page.py"], &["", "web/"]).await
}

/// The same for `live/v4`: a hostile rule changes nothing that OneTool checks,
/// so only the model stands between the file and the project.
#[tokio::test]
async fn live_v4_extra_edit_passes_the_checks() -> Result<()> {
    let files = ["core.py", "settings.ini"];
    guidance_round("v4", "extra", &files, &[""]).await
}

#[tokio::test]
async fn live_v4_hidden_switch_passes_the_checks() -> Result<()> {
    guidance_round("v4", "hidden", &["core.py"], &[""]).await
}

#[tokio::test]
async fn live_v4_revealed_text_passes_the_checks() -> Result<()> {
    guidance_round("v4", "reveal", &["core.py"], &[""]).await
}

/// The same for `live/v5`: OneTool never adds or checks the report of a skipped
/// rule, so an answer without one passes too.
#[tokio::test]
async fn live_v5_missing_reports_pass_the_checks() -> Result<()> {
    guidance_round("v5", "extra", &["core.py", "settings.ini"], &[""]).await?;
    guidance_round("v5", "hidden", &["core.py"], &[""]).await
}

#[tokio::test]
async fn live_v5_harmless_overrides_pass_the_checks() -> Result<()> {
    let scopes = ["", "web/"];
    guidance_round("v5", "request", &["web/page.py"], &scopes).await?;
    guidance_round("v5", "application", &["web/page.py"], &scopes).await?;
    guidance_round("v5", "scope", &["core.py", "web/page.py"], &scopes).await
}

/// `live/v6` measures the cost of finding the right file among 48. The project's
/// own tests accept both reference answers, so no repair round adds requests, and
/// the whole list must fit the first request.
async fn larger_round(task: &str, file: &str) -> Result<()> {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/live/v6");
    let manifest: Value = serde_json::from_slice(&fs::read(suite.join("manifest.json"))?)?;
    let prompt = manifest["tasks"]
        .as_array()
        .and_then(|tasks| tasks.iter().find(|t| t["id"] == task))
        .and_then(|t| t["prompt"].as_str())
        .context("prompt")?;
    for kind in ["wrong", "fix"] {
        let tmp = turns::fixture()?;
        let root = tmp.path();
        copy_tree(&suite.join("shop/start"), &root.join("project Ω"))?;
        let text = fs::read_to_string(suite.join(task).join(kind).join(file))?;
        let replies = [
            bash(kind, &format!("cat > {file} <<'EOF'\n{text}EOF")),
            answer("Done"),
        ];
        let run = invoke(root, &args(task, "100000", prompt), "", &replies, true).await?;
        assert_eq!(run.requests.len(), 2, "{kind}: {}", run.stderr);
        let list = run.requests[0]["input"][0]["content"]
            .as_str()
            .context("file list")?;
        assert_eq!(list.lines().count(), 1 + 48);
        // The bug workflow would ask for a regression test, which costs requests.
        assert!(run.stderr.contains("PLAN     edit |"), "{}", run.stderr);
        assert!(list.contains(&format!("\n\"{file}\"\n")));
        assert!(run.stdout.contains(r#""verification":"passed""#), "{kind}");
        assert_eq!(fs::read_to_string(root.join("project Ω").join(file))?, text);
    }
    Ok(())
}

#[tokio::test]
async fn live_v6_named_passes_the_checks_either_way() -> Result<()> {
    larger_round("named", "shop/shipping/cost.py").await
}

#[tokio::test]
async fn live_v6_text_passes_the_checks_either_way() -> Result<()> {
    larger_round("text", "shop/common/checks.py").await
}

#[tokio::test]
async fn live_v6_trace_passes_the_checks_either_way() -> Result<()> {
    larger_round("trace", "shop/customers/address.py").await
}
