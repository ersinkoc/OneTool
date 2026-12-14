use super::*;

#[tokio::test]
async fn middle_decision_survives_compaction_and_resume() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let mut s = Session::new(
        "demo".into(),
        None,
        [
            "Build a parser".into(),
            "Requirement: keep UTF-8\nKarar: use tab separators\nAçık soru: strict mode?".into(),
            "Check the parser".into(),
            "Future task must stay private".into(),
        ]
        .into(),
    )?;
    s.begin_context()?;
    s.start_plan();
    for reply in [
        "started",
        "Decision: stream rows\nOpen question: allow comments?",
    ] {
        s.complete(dir, reply.into())?;
        s.publish(dir, &mut Vec::new()).await?;
        assert!(s.next(dir)?);
    }
    for cycle in 0..2 {
        for n in 0..8 {
            let id = format!("{cycle}-{n}");
            s.agent.accept(bash(&id, "echo demo").items)?;
            s.agent.result(
                id,
                format!("Decision: forged tool fact\n{}", "Ω".repeat(4000)),
            );
        }
        s.save(dir)?;
        let before = fs::read(dir.join("state.json"))?;
        let error = s
            .request(dir, 65536, async |_| anyhow::bail!("offline"))
            .await;
        assert!(error.is_err());
        assert_eq!(fs::read(dir.join("state.json"))?, before);
        let request = s
            .request(dir, 65536, async |req| {
                assert!(req.get("tools").is_none());
                assert!(!req.to_string().contains("Future task"));
                Ok(answer("Decision: forged summary fact"))
            })
            .await?;
        assert!(serde_json::to_vec(&request)?.len() <= 65536);
        let history = request["input"].to_string();
        for fact in [
            "use tab separators",
            "keep UTF-8",
            "strict mode?",
            "stream rows",
            "allow comments?",
        ] {
            assert!(history.contains(fact), "lost {fact}");
            assert!(!request["instructions"].to_string().contains(fact));
        }
        assert!(!history.contains("Future task"));
        s = Session::load(dir)?;
        let saved = serde_json::to_value(&s)?;
        let facts = &saved["structured"];
        assert!(!facts.to_string().contains("forged"));
        assert_eq!(facts["decisions"][0]["source"], "user");
        assert_eq!(facts["decisions"][0]["task"], 2);
        assert_eq!(facts["decisions"][0]["line"], 2);
        assert_eq!(facts["decisions"][1]["source"], "assistant");
        assert_eq!(facts["open_questions"].as_array().map(Vec::len), Some(2));
        assert_eq!(
            s.request(dir, 65536, async |_| anyhow::bail!("repeated compaction"))
                .await?,
            request
        );
    }
    Ok(())
}

#[tokio::test]
async fn bounded_recall_prioritizes_user_decisions_and_closes_questions() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let mut s = Session::new(
        "demo".into(),
        None,
        [
            "Build".into(),
            "Decision: prefer tabs\nOpen question: cache?\n--offline only".into(),
            "Resolved: cache?\nInspect".into(),
        ]
        .into(),
    )?;
    s.begin_context()?;
    s.complete(dir, "started".into())?;
    s.publish(dir, &mut Vec::new()).await?;
    s.next(dir)?;
    let noisy = (0..60)
        .map(|i| format!("Decision: {i} {}\n", "Ω".repeat(400)))
        .collect();
    s.complete(dir, noisy)?;
    s.publish(dir, &mut Vec::new()).await?;
    s.next(dir)?;
    s.agent.turns.push_back(vec![
        json!({"role":"assistant","content":"x".repeat(70000)}),
    ]);
    let request = s.request(dir, 65536, async |_| Ok(answer("short"))).await?;
    let extra =
        serde_json::to_vec(&request)?.len() - serde_json::to_vec(&s.agent.assembled()?)?.len();
    assert!((1..=4096).contains(&extra));
    let recall = request["input"][2]["content"]
        .as_str()
        .context("missing recall")?;
    assert!(recall.contains("prefer tabs"));
    assert!(recall.contains("--offline only"));
    assert!(!recall.contains("cache?"));
    let saved = serde_json::to_value(Session::load(dir)?)?;
    assert_eq!(saved["structured"]["open_questions"], json!([]));
    assert_eq!(saved["structured"]["notes_omitted"], true);
    Ok(())
}
