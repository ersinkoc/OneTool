//! `--only`: a part of a large project, with nothing else sent or written.
use super::*;

fn project(root: &Path) -> Result<std::path::PathBuf> {
    let host = root.join("project Ω");
    for (path, text) in [
        ("api/main.py", "API_TEXT = 1\n"),
        ("web/main.py", "WEB_TEXT = 1\n"),
        ("rootfile.txt", "ROOT_TEXT\n"),
    ] {
        let path = host.join(path);
        fs::create_dir_all(path.parent().context("parent")?)?;
        fs::write(path, text)?;
    }
    Ok(host)
}

fn state(root: &Path) -> Result<Vec<u8>> {
    Ok(fs::read(
        root.join(".onetool/sessions/session-part/state.json"),
    )?)
}

const LOOK: &str = "find . -type f | sort; cat */*.py; echo 'API_TEXT = 2' > api/main.py; mkdir -p web; echo new > web/new.py";

#[tokio::test]
async fn only_the_selected_part_is_sent_and_written_until_it_changes() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = project(root)?;
    let start = [
        "--name",
        "part",
        "--publish",
        "always",
        "--only",
        "api",
        "Update the API text",
    ];
    let first = invoke(
        root,
        &start,
        "",
        &[bash("look", LOOK), answer("done")],
        true,
    )
    .await?;
    assert!(
        first.stderr.contains("ONLY     \"api\""),
        "{}",
        first.stderr
    );
    for request in &first.requests {
        let sent = request.to_string();
        assert!(!sent.contains("WEB_TEXT") && !sent.contains("ROOT_TEXT"));
        assert!(!sent.contains("rootfile") && !sent.contains("web/main.py"));
        let text = request["instructions"].as_str().context("instructions")?;
        assert!(text.contains("only these parts of a larger project: [\"api\"]"));
    }
    assert!(first.requests[1].to_string().contains("API_TEXT = 1"));
    assert_eq!(
        fs::read_to_string(host.join("api/main.py"))?,
        "API_TEXT = 2\n"
    );
    assert!(!host.join("web/new.py").exists());
    // Releases before version 5 would import, and send, the whole project.
    let saved: Value = serde_json::from_slice(&state(root)?)?;
    assert_eq!(saved["version"], 5);
    assert_eq!(saved["workspace"]["only"], json!(["api"]));

    // A bad path changes nothing; a good one applies to the next task.
    let before = state(root)?;
    let resume = |only: &'static str| ["--resume", "part", "--only", only, "Update the text"];
    let bad = invoke(root, &resume("wbe"), "", &[], false).await?;
    assert!(bad.stderr.contains("does not exist"), "{}", bad.stderr);
    assert!(bad.requests.is_empty() && state(root)? == before);
    let web = invoke(
        root,
        &resume("web"),
        "",
        &[
            bash("look2", "cat */*.py; ls | tr '\\n' '+'"),
            answer("done"),
        ],
        true,
    )
    .await?;
    let sent = web.requests[1].to_string();
    assert!(sent.contains("WEB_TEXT = 1") && sent.contains("web+") && !sent.contains("api+"));
    assert!(sent.contains("[\\\"web\\\"]"), "{sent}");

    // The whole project again: an ordinary checkpoint that older builds read.
    let all = invoke(
        root,
        &resume("."),
        "",
        &[bash("look3", "cat rootfile.txt"), answer("done")],
        true,
    )
    .await?;
    assert!(all.requests[1].to_string().contains("ROOT_TEXT"));
    assert!(!all.requests[0].to_string().contains("larger project"));
    let saved: Value = serde_json::from_slice(&state(root)?)?;
    assert_eq!(saved["version"], 1);
    assert!(saved["workspace"].get("only").is_none());
    Ok(())
}

#[tokio::test]
async fn a_selection_cannot_change_under_unsynced_work() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = project(root)?;
    let start = [
        "--name",
        "part",
        "--publish",
        "never",
        "--only",
        "api",
        "Update the API text",
    ];
    invoke(
        root,
        &start,
        "",
        &[bash("look", LOOK), answer("done")],
        true,
    )
    .await?;
    let before = state(root)?;
    let args = ["--resume", "part", "--only", "web", "Update the text"];
    let refused = invoke(root, &args, "", &[], false).await?;
    assert!(
        refused.stderr.contains("before changing --only"),
        "{}",
        refused.stderr
    );
    assert!(refused.requests.is_empty() && state(root)? == before);
    assert_eq!(
        fs::read_to_string(host.join("api/main.py"))?,
        "API_TEXT = 1\n"
    );
    Ok(())
}
