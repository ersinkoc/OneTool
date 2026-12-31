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
    for (args, input) in [
        (&args[..], ""),
        (&args[..2], "/only web\nUpdate the text\n"),
    ] {
        let refused = invoke(root, args, input, &[], false).await?;
        assert!(
            refused.stderr.contains("before changing --only"),
            "{}",
            refused.stderr
        );
        assert!(refused.requests.is_empty() && state(root)? == before);
    }
    assert_eq!(
        fs::read_to_string(host.join("api/main.py"))?,
        "API_TEXT = 1\n"
    );
    Ok(())
}

#[tokio::test]
async fn the_prompt_shows_and_changes_the_part_between_tasks() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    project(root)?;
    // Before the first task, like starting with --only; then between tasks.
    let run = invoke(
        root,
        &["--name", "part"],
        "/only\n/only api\nUpdate the API text\n/status\n/only + web\n/only\n/only - api\nUpdate the web text\n/exit\n",
        &[
            bash("one", "cat */*.py"),
            answer("done"),
            bash("two", "cat */*.py; ls | tr '\\n' '+'"),
            answer("done"),
        ],
        true,
    )
    .await?;
    for line in [
        "ONLY     whole project",
        "ONLY     \"api\"  |  1 files, 0.0 MiB  |  from the next task",
        "ONLY     \"api\", \"web\"  |  2 files",
        "ONLY     \"web\"  |  1 files",
    ] {
        assert!(run.stderr.contains(line), "{line}: {}", run.stderr);
    }
    let first = run.requests[1].to_string();
    assert!(first.contains("API_TEXT = 1") && !first.contains("WEB_TEXT"));
    let second = run.requests[3].to_string();
    assert!(second.contains("WEB_TEXT = 1") && second.contains("web+") && !second.contains("api+"));
    let saved: Value = serde_json::from_slice(&state(root)?)?;
    assert_eq!(saved["version"], 5);
    assert_eq!(saved["workspace"]["only"], json!(["web"]));

    // Showing it writes nothing. A piped script must not go on to run its
    // next line on files that a refused command meant to leave out.
    let before = state(root)?;
    let resume = ["--resume", "part"];
    let shown = invoke(root, &resume, "/only\n/exit\n", &[], true).await?;
    assert!(
        shown.stderr.contains("ONLY     \"web\"\n"),
        "{}",
        shown.stderr
    );
    assert!(state(root)? == before);
    let bad = invoke(root, &resume, "/only wbe\nUpdate the text\n", &[], false).await?;
    assert!(bad.stderr.contains("ONLY blocked"), "{}", bad.stderr);
    assert!(bad.requests.is_empty() && state(root)? == before);

    // --only keeps /resume away from sessions with another part; /only moves
    // that along with the selection.
    let second = ["--name", "second", "--only", "api"];
    let look = || [bash("look", "cat api/main.py"), answer("done")];
    let input = "Update the API text\n/resume part\n";
    let kept = invoke(root, &second, input, &look(), false).await?;
    assert!(
        kept.stderr.contains("different --only selection"),
        "{}",
        kept.stderr
    );
    // The same before the first task: the other session keeps its own part.
    let before = state(root)?;
    let fresh = "/only api\n/resume part\n/only\n";
    let kept = invoke(root, &["--name", "third"], fresh, &[], false).await?;
    assert!(
        kept.stderr.contains("different --only selection"),
        "{}",
        kept.stderr
    );
    assert!(state(root)? == before);
    let input = "/only web\n/resume part\n/only\n/exit\n";
    let moved = invoke(
        root,
        &["--resume", "second", "--only", "api"],
        input,
        &[],
        true,
    )
    .await?;
    assert!(
        moved.stderr.ends_with("ONLY     \"web\"\nonetool[part]> "),
        "{}",
        moved.stderr
    );
    Ok(())
}

#[tokio::test]
async fn a_part_over_the_limits_is_refused_before_it_is_saved() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = project(root)?;
    let start = ["--name", "part", "--only", "api", "Update the API text"];
    let look = [bash("look", "cat api/main.py"), answer("done")];
    invoke(root, &start, "", &look, true).await?;
    for i in 0..9 {
        fs::write(host.join(format!("web/{i}.txt")), "x".repeat(1_000_000))?;
    }
    let before = state(root)?;
    let args = ["--resume", "part", "--only", "."];
    for (args, input) in [(&args[..], ""), (&args[..2], "/only .\nUpdate the text\n")] {
        let refused = invoke(root, args, input, &[], false).await?;
        assert!(refused.stderr.contains("8 MiB"), "{}", refused.stderr);
        assert!(refused.requests.is_empty() && state(root)? == before);
    }
    Ok(())
}

#[tokio::test]
async fn an_isolated_prompt_has_no_part_to_select() -> Result<()> {
    let tmp = fixture()?;
    project(tmp.path())?;
    let input = "/only\n/only api\nUpdate the text\n";
    let run = invoke(tmp.path(), &["--isolated"], input, &[], false).await?;
    assert!(
        run.stderr.contains("synchronized session"),
        "{}",
        run.stderr
    );
    assert!(run.stderr.contains("Isolated session"), "{}", run.stderr);
    assert!(run.requests.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_test_that_needs_an_unselected_part_says_how_to_add_it() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    for (path, text) in [
        ("services/__init__.py", ""),
        ("services/api/__init__.py", ""),
        (
            "services/api/test_api.py",
            "import unittest\nfrom libs.money import ONE\n\n\nclass T(unittest.TestCase):\n    def test_one(self):\n        self.assertEqual(ONE, 1)\n",
        ),
        ("libs/money.py", "ONE = 1\n"),
    ] {
        let path = host.join(path);
        fs::create_dir_all(path.parent().context("parent")?)?;
        fs::write(path, text)?;
    }
    let done = [answer("done")];
    // Without the parent package no suite is found; the name is not sent.
    let start = ["--name", "bare", "--only", "services/api", "Verify project"];
    let bare = invoke(root, &start, "", &done, true).await?;
    let hint = "No test suite found without [\"services/__init__.py\"]";
    assert!(bare.stderr.contains(hint), "{}", bare.stderr);
    assert!(!bare.requests[0].to_string().contains("services/__init__"));

    let parent = "services/__init__.py";
    let start = [
        "--name",
        "part",
        "--only",
        "services/api",
        "--only",
        parent,
        "Verify project",
    ];
    let run = invoke(root, &start, "", &done, true).await?;
    assert!(!run.stderr.contains("No test suite"), "{}", run.stderr);
    assert!(
        run.stdout.starts_with("Not verified: blocked: dependency")
            && run.stdout.contains("/only + PATH"),
        "{}",
        run.stdout
    );
    assert!(
        run.stderr.contains("NEXT     Select the missing part too"),
        "{}",
        run.stderr
    );
    // The advice works.
    let input = "/checks\n/only + libs\nVerify project\n/exit\n";
    let fixed = invoke(root, &["--resume", "part"], input, &done, true).await?;
    assert!(
        fixed.stderr.contains("  Select the missing part too")
            && fixed.stderr.contains("verification: passed"),
        "{}",
        fixed.stderr
    );
    // After an edit the part can grow once the edit is synced, not before.
    for (name, policy, synced) in [("open", "always", true), ("held", "verified", false)] {
        let start = [
            "--name",
            name,
            "--publish",
            policy,
            "--only",
            "services/api",
            "--only",
            parent,
            "Update the API text",
        ];
        let edit = [
            bash("edit", &format!("echo {name} > services/api/note.txt")),
            answer("done"),
        ];
        let run = invoke(root, &start, "", &edit, true).await?;
        assert!(run.stdout.contains("/only + PATH"), "{}", run.stdout);
        let next = if synced {
            "NEXT     Select the missing part too"
        } else {
            "NEXT     Review /diff or use /export"
        };
        assert!(run.stderr.contains(next), "{}", run.stderr);
        let resume = ["--resume", name];
        let more = invoke(root, &resume, "/only + libs\n/exit\n", &[], synced).await?;
        let shown = if synced {
            "ONLY     \"libs\", \"services/__init__.py\", \"services/api\"  |"
        } else {
            "finish the current task and its sync before changing --only"
        };
        assert!(more.stderr.contains(shown), "{}", more.stderr);
    }
    Ok(())
}
