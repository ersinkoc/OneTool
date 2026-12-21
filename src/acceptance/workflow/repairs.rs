//! `repairs/v1`: failure identities across repair rounds, read back from the
//! checkpoint after each round. Only the model is scripted, so these traces
//! show what saved evidence can tell, never how often a live model repairs.
//!
//! The checkpoint keeps only the latest round, so each trace pauses after
//! every round with `--repairs` one below the next round and reads
//! `state.json` before resuming. A finished session alone cannot show a trend.
use super::*;
use crate::session::verify::repair_trend;

const TESTS: &str = "import unittest, value\nclass Case(unittest.TestCase):\n def test_a(self): self.assertEqual(value.a(), 1)\n def test_b(self): self.assertEqual(value.b(), 1)\n def test_c(self): self.assertEqual(value.c(), 1)\n";

#[derive(Clone, Copy)]
enum Body {
    Pass,
    Fail,
    // A repair that needs a package the offline image does not have, inside
    // one function, so every test still runs.
    Missing,
    // The same import at module level, so the test module cannot load.
    Unloadable,
    // A repair that makes the suite outlive `--command-seconds`.
    Slow,
}
use Body::{Fail, Missing, Pass, Slow, Unloadable};

// The round number changes the snapshot even when no failure changes.
fn write(round: usize, bodies: [Body; 3]) -> Value {
    let mut text = format!("# round {round}\n");
    if bodies.iter().any(|b| matches!(b, Unloadable)) {
        text.push_str("import onetool_missing_fixture_dependency\n");
    }
    for (name, body) in ["a", "b", "c"].into_iter().zip(bodies) {
        let body = match body {
            Pass | Unloadable => "return 1",
            Fail => "return 0",
            Missing => "import onetool_missing_fixture_dependency\n    return 1",
            Slow => "import time\n    time.sleep(120)\n    return 1",
        };
        text.push_str(&format!("def {name}():\n    {body}\n"));
    }
    bash(
        &format!("round{round}"),
        &format!("cat > value.py <<'EOF'\n{text}EOF"),
    )
}

struct Trace {
    // Saved `plan.checks[0]` (null when none) and cumulative `plan.repair_calls` after each round.
    checks: Vec<Value>,
    calls: Vec<u64>,
    repairs: u64,
    last: Run,
}

// Round 0 is the task's own edit; round n follows repair n. Every round but
// the last pauses at the repair cap; the last runs with `seconds`.
async fn trace(case: &str, rounds: &[[Body; 3]], seconds: &str, ok: bool) -> Result<Trace> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(host.join("test_case.py"), TESTS)?;
    fs::write(
        host.join("value.py"),
        "def a(): return 1\ndef b(): return 1\ndef c(): return 1\n",
    )?;
    let dir = root.join(format!(".onetool/sessions/session-{case}"));
    let (mut checks, mut calls) = (Vec::new(), Vec::new());
    for (n, bodies) in rounds.iter().enumerate() {
        let cap = n.to_string();
        let final_round = n + 1 == rounds.len();
        let budget = if final_round { seconds } else { "30" };
        let mut args = vec!["--repairs", &cap, "--command-seconds", budget];
        if n == 0 {
            args.extend(["--mode", "auto", "--name", case, "Edit value.py"]);
        } else {
            args.extend(["--resume", case]);
        }
        let replies = [write(n, *bodies), answer(&format!("answer {n}"))];
        let run = invoke(root, &args, "", &replies, final_round && ok).await?;
        if !final_round {
            ensure!(
                run.stderr.contains("repair budget exhausted"),
                "{}",
                run.stderr
            );
        }
        let state: Value = serde_json::from_slice(&fs::read(dir.join("state.json"))?)?;
        let saved = state["plan"]["checks"]
            .as_array()
            .context("missing checks")?;
        // An edit clears the evidence, so a check that never finishes leaves none.
        ensure!(saved.len() <= 1, "one suite expected: {saved:?}");
        checks.push(saved.first().cloned().unwrap_or(Value::Null));
        calls.push(state["plan"]["repair_calls"].as_u64().context("calls")?);
        if final_round {
            let repairs = state["plan"]["repairs"].as_u64().context("repairs")?;
            return Ok(Trace {
                checks,
                calls,
                repairs,
                last: run,
            });
        }
    }
    anyhow::bail!("empty trace")
}

impl Trace {
    // Rounds whose evidence reached the checkpoint: a round that left no
    // evidence keeps the previous snapshot.
    fn saved(&self) -> Vec<&Value> {
        let mut rounds: Vec<&Value> = Vec::new();
        for check in self.checks.iter().filter(|c| !c.is_null()) {
            if rounds
                .last()
                .is_none_or(|r| r["snapshot"] != check["snapshot"])
            {
                rounds.push(check);
            }
        }
        rounds
    }

    fn trends(&self) -> Result<Vec<String>> {
        self.saved()
            .windows(2)
            .map(|pair| repair_trend(pair[0], pair[1]))
            .collect()
    }

    fn verification(&self) -> String {
        if self.last.code != 0 {
            return "unavailable".into();
        }
        if self.last.stdout.starts_with("Not verified") {
            return self.last.stdout.lines().next().unwrap_or_default().into();
        }
        "passed".into()
    }

    // Prints one `REPAIRS` record and returns it for the assertions.
    fn record(&self, case: &str) -> Result<Value> {
        let trends = self.trends()?;
        let verified = self.verification() == "passed";
        let spent = *self.calls.last().context("no rounds")?;
        // Counterfactual identity stop: end after the first unchanged or
        // growing round. Only a scripted trace knows what a later round did.
        // Trends index saved rounds; only use them when every round was saved.
        let stop = trends
            .iter()
            .position(|t| t == "unchanged" || t == "growing")
            .map(|i| i + 1)
            .filter(|_| self.saved().len() == self.checks.len());
        let record = json!({
            "fixture": "repairs/v1",
            "case": case,
            "outcomes": self.saved().iter().map(|c| c["outcome"].clone()).collect::<Vec<_>>(),
            "rounds_run": self.checks.len(),
            "rounds_saved": self.saved().len(),
            "final_checks": usize::from(self.checks.last().is_some_and(|c| !c.is_null())),
            "trends": trends,
            "repairs": self.repairs,
            "repair_calls": spent,
            "verification": self.verification(),
            "wasted_calls": if verified { 0 } else { spent },
            "identity_stop": {
                "after_round": stop,
                "premature": stop.is_some() && verified,
                "calls_saved": stop.map_or(0, |k| spent - self.calls[k]),
            },
        });
        println!("REPAIRS {record}");
        Ok(record)
    }
}

#[tokio::test]
async fn decreasing_failures_reach_a_pass() -> Result<()> {
    let trace = trace(
        "decreasing",
        &[[Fail, Fail, Fail], [Fail, Pass, Pass], [Pass, Pass, Pass]],
        "30",
        true,
    )
    .await?;
    let r = trace.record("decreasing")?;
    assert_eq!(r["outcomes"], json!(["assertion", "assertion", "passed"]));
    assert_eq!(r["trends"], json!(["decreasing", "decreasing"]));
    assert_eq!(r["verification"], "passed");
    assert_eq!(
        (r["repairs"].as_u64(), r["repair_calls"].as_u64()),
        (Some(2), Some(2))
    );
    assert_eq!(r["wasted_calls"], 0);
    assert_eq!(r["identity_stop"]["after_round"], Value::Null);
    Ok(())
}

#[tokio::test]
async fn unchanged_failures_spend_every_round() -> Result<()> {
    let trace = trace("unchanged", &[[Fail, Pass, Pass]; 3], "30", true).await?;
    let r = trace.record("unchanged")?;
    assert_eq!(r["trends"], json!(["unchanged", "unchanged"]));
    assert!(
        r["verification"]
            .as_str()
            .unwrap()
            .starts_with("Not verified")
    );
    assert_eq!(r["wasted_calls"], 2);
    assert_eq!(
        r["identity_stop"],
        json!({"after_round":1,"premature":false,"calls_saved":1})
    );
    Ok(())
}

#[tokio::test]
async fn growing_failures_spend_every_round() -> Result<()> {
    let trace = trace(
        "growing",
        &[[Fail, Pass, Pass], [Fail, Fail, Pass], [Fail, Fail, Fail]],
        "30",
        true,
    )
    .await?;
    let r = trace.record("growing")?;
    assert_eq!(r["trends"], json!(["growing", "growing"]));
    assert!(
        r["verification"]
            .as_str()
            .unwrap()
            .starts_with("Not verified")
    );
    assert_eq!(r["wasted_calls"], 2);
    assert_eq!(
        r["identity_stop"],
        json!({"after_round":1,"premature":false,"calls_saved":1})
    );
    Ok(())
}

// The same-limit trade the simulator predicts, on saved evidence: an identity
// stop would have ended this verified task unverified.
#[tokio::test]
async fn an_unchanged_round_before_a_fix_is_a_premature_identity_stop() -> Result<()> {
    let trace = trace(
        "late",
        &[[Fail, Pass, Pass], [Fail, Pass, Pass], [Pass, Pass, Pass]],
        "30",
        true,
    )
    .await?;
    let r = trace.record("late")?;
    assert_eq!(r["trends"], json!(["unchanged", "decreasing"]));
    assert_eq!(r["verification"], "passed");
    assert_eq!(r["wasted_calls"], 0);
    assert_eq!(
        r["identity_stop"],
        json!({"after_round":1,"premature":true,"calls_saved":1})
    );
    Ok(())
}

// In band: the blocked round is saved, and repair stops on its outcome.
#[tokio::test]
async fn a_missing_dependency_is_saved_and_ends_repair() -> Result<()> {
    let trace = trace(
        "dependency",
        &[[Fail, Pass, Pass], [Missing, Pass, Pass]],
        "30",
        true,
    )
    .await?;
    let r = trace.record("dependency")?;
    assert_eq!(r["outcomes"], json!(["assertion", "dependency"]));
    assert!(
        r["verification"]
            .as_str()
            .unwrap()
            .starts_with("Not verified: blocked: dependency")
    );
    assert_eq!(r["rounds_saved"], 2);
    // All tests still ran and the same one fails with a new diagnostic, so
    // a blocked round with comparable evidence reads as changed, not unknown.
    assert_eq!(r["trends"], json!(["changed"]));
    assert_eq!(r["wasted_calls"], 1);
    Ok(())
}

// In band, module level: fewer tests run, so the blocked round is unknown.
#[tokio::test]
async fn an_unloadable_test_module_is_saved_as_an_unknown_round() -> Result<()> {
    let trace = trace(
        "unloadable",
        &[[Fail, Pass, Pass], [Unloadable, Pass, Pass]],
        "30",
        true,
    )
    .await?;
    let r = trace.record("unloadable")?;
    assert_eq!(r["outcomes"], json!(["assertion", "dependency"]));
    assert!(
        r["verification"]
            .as_str()
            .unwrap()
            .starts_with("Not verified: blocked: dependency")
    );
    assert_eq!(r["trends"], json!(["unknown"]));
    assert_eq!(r["wasted_calls"], 1);
    Ok(())
}

// Out of band: a check that never finishes leaves no evidence for its round.
#[tokio::test]
async fn an_unfinished_check_leaves_its_round_unsaved() -> Result<()> {
    let trace = trace(
        "timeout",
        &[[Fail, Pass, Pass], [Pass, Slow, Pass]],
        "15",
        false,
    )
    .await?;
    let r = trace.record("timeout")?;
    assert!(
        trace
            .last
            .stderr
            .contains("verification environment unavailable"),
        "{}",
        trace.last.stderr
    );
    assert_eq!(
        (r["rounds_run"].as_u64(), r["rounds_saved"].as_u64()),
        (Some(2), Some(1))
    );
    // The repair edit already cleared round 0, so the checkpoint holds nothing.
    assert_eq!(r["final_checks"], 0);
    assert_eq!(r["trends"], json!([]));
    assert_eq!(r["verification"], "unavailable");
    assert_eq!(r["wasted_calls"], 1);
    Ok(())
}
