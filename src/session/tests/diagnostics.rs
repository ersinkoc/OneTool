use super::*;

fn log() -> String {
    let builds = "   Compiling library v1.2.3\n".repeat(80);
    let tests = "test_parse (pkg.Case.test_parse) ... ok\n".repeat(80);
    format!(
        "exit status: 1\nstdout:\n{builds}   Compiling root v1.0.0 (/work)\nwarning: deprecated\n  --> src/λ.rs:9:4\n\nstderr:\n{tests}Traceback (most recent call last):\n  File \"case.py\", line 8\nAssertionError: 1 != 2\nRan 81 tests in 0.1s\nFAILED (failures=1){}",
        crate::agent::REPEAT_NOTICE
    )
}

#[tokio::test]
async fn verbose_diagnostics_keep_pairs_across_compaction() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut session = Session::new("demo".into(), None, ["Edit parser".into()].into())?;
    let raw = log();
    for n in 0..12 {
        let id = format!("call{n}");
        session.agent.accept(bash(&id, "cargo check").items)?;
        session.agent.result(id, raw.clone());
    }
    let projected = session
        .request(tmp.path(), 65536, async |_| Ok(answer("summary")))
        .await?;
    assert_eq!(session.compactions, 1);
    let input = projected["input"].as_array().context("missing input")?;
    let groups = &session.agent.turns;
    assert!(groups.len() > 1 && groups.len() < 12);
    assert_eq!(input.len(), 2 + 2 * groups.len());
    let (pairs, remainder) = input.get(2..).context("missing groups")?.as_chunks::<2>();
    assert!(remainder.is_empty());
    for ([call, result], group) in pairs.iter().zip(groups) {
        assert_eq!(call, &group[0]);
        assert_eq!(result["type"], "function_call_output");
        assert_eq!(result["call_id"], call["call_id"]);
        assert_eq!(group[1]["output"], raw);
        let text = result["output"].as_str().context("missing output")?;
        assert!(text.len() < 800);
        assert!(text.contains("78 build progress lines omitted"));
        assert!(text.contains("78 passing test lines omitted"));
        for line in raw.lines() {
            assert!(text.lines().any(|kept| kept == line), "missing {line}");
        }
    }
    let mut loaded = Session::load(tmp.path())?;
    let replay = loaded
        .request(tmp.path(), 65536, async |_| anyhow::bail!("extra summary"))
        .await?;
    assert_eq!(projected, replay);
    Ok(())
}

#[tokio::test]
async fn verbose_diagnostics_leave_data_and_legacy_results_alone() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut s = Session::new("demo".into(), None, ["Inspect".into()].into())?;
    for (id, body) in [
        ("short", "test foo ... ok\n".repeat(10)),
        ("data", "important text\n".repeat(240)),
        (
            "failures",
            "test case ... FAILED\nerror: bad result\n".repeat(100),
        ),
    ] {
        s.agent.accept(bash(id, "cat report").items)?;
        s.agent.result(
            id.into(),
            format!("exit status: 0\nstdout:\n{body}\nstderr:\n"),
        );
    }
    let raw = s.agent.assembled()?;
    assert_eq!(
        s.request(tmp.path(), 65536, async |_| anyhow::bail!("extra summary"))
            .await?,
        raw
    );
    s.agent = crate::agent::Agent::new("demo".into(), None, "Inspect".into());
    s.agent.accept(bash("legacy", "cargo check").items)?;
    s.agent.result("legacy".into(), log());
    let raw = s.agent.assembled()?;
    assert_eq!(
        s.request(tmp.path(), 65536, async |_| anyhow::bail!("extra summary"))
            .await?,
        raw
    );
    Ok(())
}
