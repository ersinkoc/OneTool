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
