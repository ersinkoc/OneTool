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
    let mut s = Session::new("demo".into(), None, ["Inspect".into()].into())?;
    let text = format!("1: {}", "A".repeat(6000));
    for i in 0..10 {
        read(&mut s, &format!("r{i}"), "a.txt", 1, &text)?;
    }
    let req = s
        .request(dir, 65536, async |_| {
            Ok(answer("summary without file contents"))
        })
        .await?;
    assert_eq!(s.compactions, 1);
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
    assert!(
        loaded
            .agent
            .turns
            .iter()
            .all(|group| group[1]["output"] == text)
    );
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
    let raw = s.agent.assembled()?;
    let request = s
        .request(tmp.path(), 65536, async |_| anyhow::bail!("extra summary"))
        .await?;
    assert_eq!(request, raw);
    Ok(())
}
