use super::*;

#[tokio::test]
async fn project_map_ranks_only_saved_eligible_paths_after_resume() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::create_dir(host.join("src"))?;
    fs::write(host.join(".gitignore"), "src/ignored.rs\n")?;
    fs::write(host.join("src/ignored.rs"), "")?;
    fs::write(host.join("src/main.rs"), "mod parser;\nmod ignored;\n")?;
    fs::write(host.join("src/parser.rs"), "// NEVER_SHOW_SOURCE")?;
    fs::write(host.join("src/other.rs"), "")?;
    fs::write(host.join("Cargo.toml"), "")?;
    invoke(
        root,
        &["--name", "atlas", "Read-only: explain the parser"],
        "",
        &[answer("done")],
        true,
    )
    .await?;
    let path = root.join(".onetool/sessions/session-atlas/state.json");
    let before = fs::read(&path)?;
    fs::write(host.join("src/main.rs"), "mod later;")?;
    fs::write(host.join("src/later.rs"), "")?;
    let view = invoke(
        root,
        &["--resume", "atlas"],
        "/map\n/map other\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(view.stdout.is_empty() && view.requests.is_empty());
    let maps: Vec<_> = view.stderr.split("PROJECT MAP").skip(1).collect();
    assert_eq!(maps.len(), 2, "{}", view.stderr);
    for (map, first) in maps.iter().zip(["src/parser.rs", "src/other.rs"]) {
        assert!(
            map.lines().nth(1).is_some_and(|row| row.ends_with(first)),
            "{map}"
        );
        assert!(
            map.contains("entry     src/main.rs -> src/parser.rs"),
            "{map}"
        );
        assert!(map.contains("manifest  Cargo.toml"));
        for hidden in ["later.rs", "ignored.rs", "NEVER_SHOW_SOURCE"] {
            assert!(!map.contains(hidden));
        }
    }
    assert_eq!(fs::read(path)?, before);
    Ok(())
}

#[tokio::test]
async fn task_card_and_context_are_local_after_reload() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(
        host.join("test_case.py"),
        "import unittest\nclass Case(unittest.TestCase):\n def test_valid(self): pass\n",
    )?;
    let run = invoke(
        root,
        &["--name", "card", "Edit note.txt"],
        "",
        &[bash("create", "echo sample > note.txt"), answer("done")],
        true,
    )
    .await?;
    assert_eq!(run.stdout, "done\n");
    let path = root.join(".onetool/sessions/session-card/state.json");
    let before = fs::read(&path)?;
    let state: Value = serde_json::from_slice(&before)?;
    let view = invoke(
        root,
        &["--resume", "card", "--context-kib", "64"],
        "/status\n/checks\n/context\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(view.stdout.is_empty() && view.requests.is_empty());
    assert!(
        !view.stderr.contains("unknown or incomplete"),
        "{}",
        view.stderr
    );
    let card = run
        .stderr
        .lines()
        .find(|line| line.starts_with("SAVED    "))
        .context("missing task card")?;
    assert!(
        card.contains("+1 ~0 -0") && card.contains("2552 tokens") && card.contains("state.json"),
        "{card}"
    );
    assert!(card.contains(&format!("{} ms", state["metrics"]["task_ms"])));
    assert_eq!(view.stderr.matches(card).count(), 2);
    assert!(
        view.stderr.contains("python3 -B -m unittest discover") && view.stderr.contains("1 passed")
    );
    assert!(
        view.stderr.contains("bytes / 65536 bytes")
            && view.stderr.contains("2 attempts, 0 retries"),
        "{}",
        view.stderr
    );
    assert_eq!(fs::read(path)?, before);
    Ok(())
}

#[tokio::test]
async fn task_card_separates_blocked_manual_checks_from_required_suites() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    fs::write(
        root.join("project Ω/test_missing.py"),
        "import missing_package_onetool",
    )?;
    let run = invoke(
        root,
        &["--name", "blocked", "-i", "Verify project"],
        "/verify absent_compiler_123 --version\n/exit\n",
        &[answer("done")],
        true,
    )
    .await?;
    assert!(
        run.stderr.contains("blocked: dependency") && run.stderr.contains("onetool doctor"),
        "{}",
        run.stderr
    );
    assert!(!run.stderr.contains("absent_compiler_123 --version"));
    let view = invoke(
        root,
        &["--resume", "blocked"],
        "/checks\n/exit\n",
        &[],
        true,
    )
    .await?;
    for term in [
        "verification: unavailable",
        "blocked: dependency",
        "blocked: environment",
        "absent_compiler_123 --version",
        "exit 127",
        "onetool doctor",
    ] {
        assert!(view.stderr.contains(term), "{term}: {}", view.stderr);
    }
    assert!(view.stdout.is_empty() && view.requests.is_empty());
    Ok(())
}
