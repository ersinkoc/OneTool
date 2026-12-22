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
    // Only assistant decisions were dropped, so no user note is missing.
    assert!(!recall.contains(OMISSION), "{recall}");
    let saved = serde_json::to_value(Session::load(dir)?)?;
    assert_eq!(saved["structured"]["open_questions"], json!([]));
    assert_eq!(saved["structured"]["notes_omitted"], true);
    Ok(())
}

// A goal, then `prompts` as answered tasks, then one more task whose first
// request compacts. Returns the recalled context and the reloaded session.
async fn recalled(prompts: &[String]) -> Result<(String, Value)> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let mut queue: std::collections::VecDeque<String> = ["Build".into()].into();
    queue.extend(prompts.iter().cloned());
    queue.push_back("Inspect".into());
    let mut s = Session::new("demo".into(), None, queue)?;
    s.begin_context()?;
    for _ in 0..=prompts.len() {
        s.complete(dir, "ok".into())?;
        s.publish(dir, &mut Vec::new()).await?;
        assert!(s.next(dir)?);
    }
    s.agent.turns.push_back(vec![
        json!({"role":"assistant","content":"x".repeat(70000)}),
    ]);
    let request = s.request(dir, 65536, async |_| Ok(answer("short"))).await?;
    let text = request["input"][2]["content"].as_str().unwrap_or_default();
    let extra =
        serde_json::to_vec(&request)?.len() - serde_json::to_vec(&s.agent.assembled()?)?.len();
    assert!(extra <= 4096, "{extra}");
    let saved = serde_json::to_value(Session::load(dir)?)?;
    Ok((text.into(), saved["structured"].clone()))
}

fn lines(n: usize, line: impl Fn(usize) -> String) -> String {
    (0..n).map(|i| line(i) + "\n").collect()
}

const OMISSION: &str = "omitted \"Some earlier user notes are not listed";

#[tokio::test]
async fn plain_lines_and_repeats_never_evict_a_labelled_note() -> Result<()> {
    let marker = "Constraint: keep-ascii";
    let (text, saved) = recalled(&[
        marker.into(),
        lines(40, |i| format!("plain line {i}")),
        "keep-ascii".into(),
    ])
    .await?;
    assert!(text.contains("keep-ascii") && text.contains("plain line 39"));
    assert!(!text.contains("plain line 0\"") && text.contains(OMISSION));
    assert!(!text.contains("labelled"), "{text}");
    let notes = saved["requirements"].as_array().context("notes")?;
    assert_eq!(notes.len(), 32);
    let kept = notes.iter().find(|n| n["text"] == "keep-ascii");
    assert_eq!(kept.context("lost constraint")?["labelled"], true);

    // Once labelled notes fill the list, a plain line is the one dropped.
    let (text, _) = recalled(&[
        lines(32, |i| format!("Requirement: rule {i}")),
        "plain afterthought".into(),
    ])
    .await?;
    assert!(text.contains("\"rule 0\"") && text.contains("\"rule 31\""));
    assert!(!text.contains("plain afterthought") && text.contains(OMISSION));
    Ok(())
}

#[tokio::test]
async fn recall_puts_labelled_notes_first_and_reports_rows_that_do_not_fit() -> Result<()> {
    let long = lines(8, |i| format!("plain {i} {}", "x".repeat(900)));
    let (text, saved) = recalled(&["Constraint: keep-ascii".into(), long]).await?;
    assert_eq!(saved["notes_omitted"], false);
    assert!(
        text.contains("keep-ascii") && text.contains(OMISSION),
        "{text}"
    );
    let (text, _) = recalled(&["Constraint: keep-ascii".into(), "plain".into()]).await?;
    assert!(text.contains("keep-ascii") && !text.contains(OMISSION));
    // The later plain line is newer, but the label puts the constraint first.
    assert!(text.find("keep-ascii") < text.find("\"plain\""), "{text}");
    Ok(())
}

#[tokio::test]
async fn paths_that_do_not_fit_are_not_reported_as_missing_notes() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut s = Session::new("demo".into(), None, ["Build".into()].into())?;
    s.begin_context()?;
    s.agent.turns.push_back(vec![
        json!({"role":"assistant","content":"x".repeat(70000)}),
    ]);
    let mut saved = serde_json::to_value(&s)?;
    let path = |i| json!({"path": format!("{i}/{}", "p".repeat(200)), "change": "added"});
    saved["structured"]["changes_task"] = json!(1);
    saved["structured"]["changed_paths"] = (0..60).map(path).collect();
    let mut s = Session::decode(&serde_json::to_vec(&saved)?)?;
    let request = s
        .request(tmp.path(), 65536, async |_| Ok(answer("short")))
        .await?;
    let text = request["input"][2]["content"].as_str().context("recall")?;
    let rows = text.matches("sandbox ").count();
    assert!((1..60).contains(&rows), "{rows}");
    assert!(!text.contains(OMISSION), "{text}");
    Ok(())
}

#[test]
fn notes_from_older_checkpoints_load_as_plain_lines() -> Result<()> {
    let mut s = Session::new("demo".into(), None, ["Requirement: old".into()].into())?;
    s.begin_context()?;
    let mut saved = serde_json::to_value(&s)?;
    let note = &mut saved["structured"]["requirements"][0];
    assert_eq!(note["labelled"], true);
    note.as_object_mut().context("note")?.remove("labelled");
    let old = Session::decode(&serde_json::to_vec(&saved)?)?;
    assert_eq!(
        serde_json::to_value(&old)?["structured"],
        saved["structured"]
    );
    Ok(())
}
