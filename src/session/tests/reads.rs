use super::*;

fn read(s: &mut Session, id: &str, path: &str, end: u32, text: &str) -> Result<()> {
    let args = json!({"path":path,"start_line":1,"end_line":end});
    s.agent.accept(vec![
        json!({"type":"function_call", "name":"read_file", "call_id":id,
        "namespace":"shell", "arguments":args.to_string()}),
    ])?;
    s.agent.result(id.into(), text.into());
    Ok(())
}

#[tokio::test]
async fn read_references_rebase_after_compaction_and_resume() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let mut s = Session::new(
        "demo".into(),
        None,
        [
            "Inspect".into(),
            "Requirement: keep UTF-8".into(),
            "Review a.txt".into(),
        ]
        .into(),
    )?;
    s.begin_context()?;
    for reply in ["started", "noted"] {
        s.complete(dir, reply.into())?;
        s.publish(dir, &mut Vec::new()).await?;
        assert!(s.next(dir)?);
    }
    let text = format!("1: {}", "A".repeat(6000));
    for i in 0..10 {
        read(&mut s, &format!("r{i}"), "a.txt", 1, &text)?;
    }
    let compare = |stage: &str, request: &serde_json::Value| -> Result<usize> {
        let input = &request["input"];
        assert!(input.to_string().contains("keep UTF-8"), "{stage}");
        let reads: Vec<_> = input
            .as_array()
            .context("input")?
            .iter()
            .filter(|item| item["type"] == "function_call_output")
            .collect();
        assert_eq!(reads.iter().filter(|r| r["output"] == text).count(), 1);
        let bytes = serde_json::to_vec(request)?.len();
        eprintln!(
            "{stage}: {} read results, one full copy, {bytes} bytes",
            reads.len()
        );
        Ok(bytes)
    };
    let before = s
        .request(dir, 131072, async |_| anyhow::bail!("unexpected summary"))
        .await?;
    let before_bytes = compare("original", &before)?;
    let req = s
        .request(dir, 65536, async |_| {
            Ok(answer("summary without file contents"))
        })
        .await?;
    assert_eq!(s.compactions, 1);
    let after_bytes = compare("compacted", &req)?;
    assert!(after_bytes < before_bytes);
    let outputs: Vec<_> = req["input"]
        .as_array()
        .context("input")?
        .iter()
        .filter(|item| item["type"] == "function_call_output")
        .collect();
    assert!(outputs.len() >= 2 && outputs.len() < 10);
    let anchor = outputs[0]["call_id"].as_str().context("anchor")?;
    assert_ne!(anchor, "r0");
    assert_eq!(outputs[0]["output"], text);
    for item in outputs.iter().skip(1) {
        let reference = item["output"].as_str().context("reference")?;
        assert!(reference.contains(anchor) && reference.len() < 100);
    }
    let mut loaded = Session::load(dir)?;
    assert_eq!(
        loaded
            .request(dir, 65536, async |_| anyhow::bail!("extra summary"))
            .await?,
        req
    );
    let stored: Vec<_> = loaded
        .agent
        .turns
        .iter()
        .filter_map(|group| group.get(1))
        .filter(|item| item["type"] == "function_call_output")
        .collect();
    assert!(!stored.is_empty() && stored.iter().all(|item| item["output"] == text));
    read(&mut loaded, "resumed", "a.txt", 1, &text)?;
    let resumed = loaded
        .request(dir, 65536, async |_| anyhow::bail!("extra summary"))
        .await?;
    compare("resumed", &resumed)?;
    let input = resumed["input"].as_array().context("resumed input")?;
    let last = input.last().context("resumed result")?;
    assert_eq!(last["call_id"], "resumed");
    let reference = last["output"].as_str().context("resumed reference")?;
    assert!(reference.contains(anchor) && reference.len() < 100);
    Ok(())
}

#[tokio::test]
async fn read_references_require_matching_complete_results_and_save_space() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut s = Session::new("demo".into(), None, ["Inspect".into()].into())?;
    let text = format!("1: {}", "x".repeat(300));
    read(&mut s, "a", "a.txt", 1, &text)?;
    read(&mut s, "b", "b.txt", 1, &text)?;
    read(&mut s, "range", "a.txt", 2, &text)?;
    read(&mut s, "changed", "a.txt", 1, &format!("{text}!"))?;
    for (i, body) in [
        "1: x",
        "End of file",
        "Cannot access regular UTF-8 file; check path, links and permissions",
        &format!("{text}\n[truncated]"),
    ]
    .iter()
    .enumerate()
    {
        read(&mut s, &format!("f{i}"), "test.txt", 1, body)?;
        read(&mut s, &format!("g{i}"), "test.txt", 1, body)?;
    }
    // Multiple ranges never match a single range, an outline or a partial read.
    let more = json!([{"start_line":5,"end_line":6}]);
    let rows = format!("1: {0}\n2: {0}\n5: {0}\n6: {0}", "x".repeat(300));
    for (id, args, body) in [
        ("m1", json!({"more_ranges":more}), rows.clone()),
        ("m2", json!({}), rows[..607].to_owned()),
        (
            "m3",
            json!({"more_ranges":more,"outline":true}),
            rows.clone(),
        ),
        (
            "m4",
            json!({"more_ranges":more,"outline":true}),
            rows.clone(),
        ),
        (
            "m5",
            json!({"more_ranges":more}),
            format!("{rows}\n[end of file at line 6]"),
        ),
        (
            "m6",
            json!({"more_ranges":more}),
            format!("{rows}\n[end of file at line 6]"),
        ),
    ] {
        let mut all = json!({"path":"m.txt","start_line":1,"end_line":2});
        for (key, value) in args.as_object().context("args")? {
            all[key] = value.clone();
        }
        s.agent.accept(vec![
            json!({"type":"function_call", "name":"read_file", "call_id":id,
            "namespace":"shell", "arguments":all.to_string()}),
        ])?;
        s.agent.result(id.into(), body);
    }
    let raw = s.agent.assembled()?;
    let request = s
        .request(tmp.path(), 65536, async |_| anyhow::bail!("extra summary"))
        .await?;
    assert_eq!(request, raw);
    Ok(())
}

#[tokio::test]
async fn reads_of_several_files_are_referenced_only_when_every_file_matches() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut s = Session::new("demo".into(), None, ["Inspect".into()].into())?;
    let row = format!("1: {}", "x".repeat(300));
    let end = "[end of file at line 1]";
    let missing = "[File missing or excluded from the project]";
    // The same text under one header must not stand for another file.
    let both = |second: &str| format!("== a ==\n{row}\n{end}\n== {second} ==\n{row}\n{end}");
    for (id, second, body) in [
        ("m1", "b", both("b")),
        ("m2", "c", both("c")),
        ("m3", "b", both("b")),
        (
            "m4",
            "gone",
            format!("== a ==\n{row}\n{end}\n== gone ==\n{missing}"),
        ),
        (
            "m5",
            "gone",
            format!("== a ==\n{row}\n{end}\n== gone ==\n{missing}"),
        ),
        (
            "m6",
            "c",
            format!("== a ==\n{row}\n[truncated] stopped in a after line 1; request the rest"),
        ),
        ("m7", "c", both("c")),
    ] {
        let args = json!({"path":"a","start_line":1,"end_line":9,
            "more_ranges":[{"path":second,"start_line":1,"end_line":9}]});
        s.agent.accept(vec![
            json!({"type":"function_call", "name":"read_file", "call_id":id,
            "namespace":"shell", "arguments":args.to_string()}),
        ])?;
        s.agent.result(id.into(), body);
    }
    let request = s
        .request(tmp.path(), 65536, async |_| anyhow::bail!("extra summary"))
        .await?;
    let short: Vec<_> = request["input"]
        .as_array()
        .context("input")?
        .iter()
        .filter(|item| item["type"] == "function_call_output")
        .filter_map(|item| Some((item["call_id"].as_str()?, item["output"].as_str()?)))
        .filter(|(_, output)| output.starts_with("[OneTool: same lines"))
        .collect();
    assert_eq!(
        short,
        [
            ("m3", "[OneTool: same lines as read_file call m1]"),
            ("m7", "[OneTool: same lines as read_file call m2]"),
        ]
    );
    Ok(())
}
