use super::*;

#[test]
fn publish_policy_cli() {
    for value in ["always", "verified", "ask", "never"] {
        assert!(
            Cli::try_parse_from(["onetool", "--publish", value, "Edit"]).is_ok(),
            "{value}"
        );
        assert!(
            Cli::try_parse_from(["onetool", "session", "test", "--resume", "--publish", value])
                .is_ok()
        );
    }
    assert!(Cli::try_parse_from(["onetool", "--publish", "sometimes"]).is_err());
    assert!(Cli::try_parse_from(["onetool", "run", "--publish", "always", "task"]).is_err());
    assert!(Cli::try_parse_from(["onetool", "--isolated", "--publish", "always"]).is_err());
}

#[tokio::test]
async fn publish_policy_verified_requires_passing_tests() -> Result<()> {
    for (body, applies) in [
        ("self.assertTrue(True)", true),
        ("self.skipTest('later')", false),
        ("self.fail('old')", false),
    ] {
        let tmp = fixture()?;
        let root = tmp.path();
        let host = root.join("project Ω");
        fs::write(
            host.join("test_case.py"),
            format!(
                "import unittest\nclass Case(unittest.TestCase):\n def test_valid(self): {body}\n"
            ),
        )?;
        let run = invoke(
            root,
            &[
                "session",
                "gate",
                "--publish",
                "verified",
                "Refactor note.txt",
            ],
            "",
            &[bash("edit", "echo new > note.txt"), answer("done")],
            true,
        )
        .await?;
        assert_eq!(host.join("note.txt").exists(), applies, "{}", run.stderr);
        assert_eq!(run.stderr.contains("publication: held"), !applies);
    }
    Ok(())
}

#[tokio::test]
async fn publish_policy_ask_rechecks_each_edit_and_preserves_conflicts() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let file = root.join("project Ω/note.txt");
    fs::write(&file, "one")?;
    let first = invoke(
        root,
        &["--name", "demo", "--publish", "ask", "-i", "Edit note.txt"],
        "yes\nEdit note.txt again\nno\n/exit\n",
        &[
            bash("first", "printf two > note.txt"),
            answer("first"),
            bash("second", "printf three > note.txt"),
            answer("second"),
        ],
        true,
    )
    .await?;
    assert_eq!(first.stderr.matches("[y/N]").count(), 2);
    assert_eq!(fs::read_to_string(&file)?, "two");
    fs::write(&file, "editor")?;
    let resume = ["--resume", "demo", "--publish", "ask"];
    let conflict = invoke(root, &resume, "yes\n", &[], false).await?;
    assert!(
        conflict.stderr.contains("sync paused"),
        "{}",
        conflict.stderr
    );
    assert_eq!(fs::read_to_string(&file)?, "editor");
    fs::write(&file, "two")?;
    let retry = invoke(root, &resume, "yes\n/exit\n", &[], true).await?;
    assert!(retry.stdout.is_empty() && retry.stderr.contains("[y/N]"));
    assert_eq!(fs::read_to_string(file)?, "three");
    Ok(())
}

#[tokio::test]
async fn publish_policy_never_survives_interruption_and_follow_up() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let file = root.join("project Ω/note.txt");
    fs::write(&file, "before")?;
    invoke(
        root,
        &[
            "--name",
            "hold",
            "--turns",
            "1",
            "--publish",
            "never",
            "Edit note.txt",
        ],
        "",
        &[bash("edit", "printf after > note.txt")],
        false,
    )
    .await?;
    let resumed = invoke(root, &["--resume", "hold"], "", &[answer("done")], true).await?;
    assert_eq!(resumed.stdout, "done\n");
    assert_eq!(fs::read_to_string(&file)?, "before");
    invoke(
        root,
        &["--resume", "hold", "Edit note.txt again"],
        "",
        &[
            bash("append", "printf more >> note.txt"),
            answer("done again"),
        ],
        true,
    )
    .await?;
    assert_eq!(fs::read_to_string(&file)?, "before");
    let release = invoke(
        root,
        &["--resume", "hold", "--publish", "always"],
        "/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(release.stdout.is_empty() && release.requests.is_empty());
    assert_eq!(fs::read_to_string(file)?, "aftermore");
    invoke(root, &["--resume", "hold"], "/exit\n", &[], true).await?;
    Ok(())
}

#[tokio::test]
async fn publish_policy_unverified_edits_and_recovery() -> Result<()> {
    for (policy, input, applies) in [
        (None, "", false),
        (None, "yes\n", true),
        (Some("always"), "", true),
        (Some("never"), "", false),
        (Some("verified"), "", false),
        (Some("ask"), "no\n", false),
        (Some("ask"), "", false),
        (Some("ask"), "yes\n", true),
    ] {
        let tmp = fixture()?;
        let root = tmp.path();
        let file = root.join("project Ω/note.txt");
        fs::write(&file, "before")?;
        let mut args = vec!["--name", "demo", "Edit note.txt"];
        if let Some(value) = policy {
            args.extend(["--publish", value]);
        }
        let run = invoke(
            root,
            &args,
            input,
            &[bash("edit", "printf after > note.txt"), answer("done")],
            true,
        )
        .await?;
        assert_eq!(run.stdout, "done\n");
        if policy == Some("ask") {
            assert!(run.stderr.contains("note.txt") && run.stderr.contains("[y/N]"));
        }
        assert_eq!(
            fs::read_to_string(&file)?,
            if applies { "after" } else { "before" },
            "{policy:?}"
        );
        let dir = root.join(".onetool/sessions/session-demo");
        assert_eq!(dir.join("before-1.json").exists(), applies);
        if !applies {
            let saved = fs::read(dir.join("state.json"))?;
            let view = invoke(
                root,
                &["--resume", "demo"],
                "/status\n/diff\n/export ../copy\n/exit\n",
                &[],
                true,
            )
            .await?;
            assert!(view.stdout.is_empty() && view.requests.is_empty());
            assert!(
                view.stderr.contains("publication: held") && view.stderr.contains("note.txt"),
                "{}",
                view.stderr
            );
            assert_eq!(fs::read_to_string(root.join("copy/note.txt"))?, "after");
            assert_eq!(fs::read_to_string(file)?, "before");
            assert_eq!(fs::read(dir.join("state.json"))?, saved);
        }
    }
    Ok(())
}
