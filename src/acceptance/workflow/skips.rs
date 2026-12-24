//! A passing suite with skipped tests is verified only if the published
//! project already skipped all of them.
use super::*;

const OLD: &str = "import unittest\nclass Old(unittest.TestCase):\n def test_a(self): self.assertTrue(True)\n @unittest.skip('needs network')\n def test_b(self): pass\n";
const NEW_SKIP: &str = "printf 'import unittest\\nclass New(unittest.TestCase):\\n @unittest.skip(\"later\")\\n def test_c(self): pass\\n' > test_new.py";

async fn edit(root: &Path, args: &[&str], command: &str) -> Result<Run> {
    let mut all = args.to_vec();
    if args[0] == "--name" {
        all.extend(["--publish", "verified"]);
    }
    all.push("Edit the project");
    invoke(
        root,
        &all,
        "",
        &[
            bash(&format!("edit-{}", command.len()), command),
            answer("done"),
        ],
        true,
    )
    .await
}

#[tokio::test]
async fn long_standing_skips_do_not_block_but_new_ones_do_across_tasks() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(host.join("test_old.py"), OLD)?;
    let run = edit(root, &["--name", "known"], "echo 1 > note.txt").await?;
    assert!(run.stderr.contains("SKIPS    accepted"), "{}", run.stderr);
    assert_eq!(fs::read_to_string(host.join("note.txt"))?, "1\n");
    let state: Value = serde_json::from_slice(&fs::read(
        root.join(".onetool/sessions/session-known/state.json"),
    )?)?;
    let check = &state["plan"]["checks"][0];
    assert_eq!(check["outcome"], "passed");
    assert_eq!(check["report"]["known_skips"], true);
    assert_eq!(check["report"]["counts"]["skipped"], 1);
    // The reference stays out of the failure baseline.
    assert_eq!(state["plan"]["baseline"], json!([]));

    let held = edit(root, &["--resume", "known"], NEW_SKIP).await?;
    assert!(
        held.stderr.contains("SKIPS    not verified"),
        "{}",
        held.stderr
    );
    assert!(held.stderr.contains("publication: held"), "{}", held.stderr);
    // The next task starts with that skip saved, but it is still unpublished.
    let later = edit(root, &["--resume", "known"], "echo second > note.txt").await?;
    assert!(
        later.stderr.contains("publication: held"),
        "{}",
        later.stderr
    );
    assert!(!host.join("test_new.py").exists());
    assert_eq!(fs::read_to_string(host.join("note.txt"))?, "1\n");
    Ok(())
}

#[tokio::test]
async fn a_skip_caused_by_a_helper_or_an_unreadable_reference_blocks() -> Result<()> {
    for (name, helper, command) in [
        // The test file is unchanged; the edit switches the condition.
        (
            "helper",
            "READY = True\n",
            "echo 'READY = False' > ready.py",
        ),
        // The published project cannot name its skips: its tests don't load.
        ("broken", "READY = ", "echo 'READY = False' > ready.py"),
    ] {
        let tmp = fixture()?;
        let root = tmp.path();
        let host = root.join("project Ω");
        fs::write(host.join("ready.py"), helper)?;
        fs::write(
            host.join("test_case.py"),
            "import unittest, ready\nclass Case(unittest.TestCase):\n def test_a(self): pass\n @unittest.skipUnless(ready.READY, 'not ready')\n def test_b(self): pass\n",
        )?;
        let run = edit(root, &["--name", name], command).await?;
        assert!(
            run.stderr.contains("SKIPS    not verified"),
            "{name}: {}",
            run.stderr
        );
        assert!(
            run.stderr.contains("publication: held"),
            "{name}: {}",
            run.stderr
        );
        assert_eq!(fs::read_to_string(host.join("ready.py"))?, helper);
    }
    Ok(())
}

#[tokio::test]
async fn ignored_rust_tests_and_doctests_survive_moved_lines_and_an_early_failure() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::create_dir_all(host.join("src"))?;
    fs::create_dir_all(host.join("tests"))?;
    fs::write(
        host.join("Cargo.toml"),
        "[package]\nname='sample'\nversion='0.1.0'\nedition='2021'\n",
    )?;
    let library = "/// ```ignore\n/// remote()\n/// ```\npub fn value() -> u8 { 1 }\n#[test]\nfn fails_first() { assert_eq!(value(), 2) }\n";
    fs::write(host.join("src/lib.rs"), library)?;
    fs::write(
        host.join("tests/remote.rs"),
        "#[test]\n#[ignore = \"needs network\"]\nfn remote() {}\n",
    )?;
    // The first target fails before the edit, so the skips in later targets
    // are only visible with `--no-fail-fast`.
    let run = edit(
        root,
        &["--name", "rust"],
        "sed -i 's/u8 { 1 }/u8 { 2 }/; 1i //! Moved.\\n' src/lib.rs",
    )
    .await?;
    assert!(run.stderr.contains("SKIPS    accepted"), "{}", run.stderr);
    let saved = fs::read_to_string(host.join("src/lib.rs"))?;
    assert!(saved.starts_with("//! Moved.") && saved.contains("u8 { 2 }"));
    Ok(())
}

#[tokio::test]
async fn a_test_added_beside_an_old_skip_is_verified() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(host.join("test_old.py"), OLD)?;
    let run = edit(
        root,
        &["--name", "beside"],
        "printf ' def test_c(self): self.assertTrue(True)\\n' >> test_old.py",
    )
    .await?;
    assert!(run.stderr.contains("SKIPS    accepted"), "{}", run.stderr);
    assert!(!run.stderr.contains("publication: held"), "{}", run.stderr);
    assert!(fs::read_to_string(host.join("test_old.py"))?.contains("test_c"));
    Ok(())
}

#[tokio::test]
async fn a_rust_test_added_beside_an_old_ignore_is_verified_but_a_weakened_one_is_held()
-> Result<()> {
    for (name, body, held) in [("right", "value() == 1", false), ("wrong", "true", true)] {
        let tmp = fixture()?;
        let root = tmp.path();
        let host = root.join("project Ω");
        fs::create_dir_all(host.join("src"))?;
        fs::create_dir_all(host.join("tests"))?;
        fs::write(
            host.join("Cargo.toml"),
            "[package]\nname='sample'\nversion='0.1.0'\nedition='2021'\n",
        )?;
        fs::write(host.join("src/lib.rs"), "pub fn value() -> u8 { 1 }\n")?;
        fs::write(
            host.join("tests/value.rs"),
            "use sample::value;\n#[test]\n#[ignore = \"needs network\"]\nfn remote() {}\n#[test]\nfn one() { assert!(value() == 1); }\n",
        )?;
        let number = if held { 2 } else { 1 };
        let command = format!(
            "sed -i 's/value() == 1/{body}/' tests/value.rs; sed -i 's/{{ 1 }}/{{ {number} }}/' src/lib.rs; printf '#[test]\\nfn two() {{ assert!(value() > 0); }}\\n' >> tests/value.rs"
        );
        let run = edit(root, &["--name", name], &command).await?;
        assert!(
            run.stderr.contains("SKIPS    accepted"),
            "{name}: {}",
            run.stderr
        );
        assert_eq!(
            run.stderr.contains("PRESERVED unavailable"),
            held,
            "{name}: {}",
            run.stderr
        );
        assert_eq!(
            run.stderr.contains("publication: held"),
            held,
            "{name}: {}",
            run.stderr
        );
    }
    Ok(())
}

#[tokio::test]
async fn enabling_the_last_skipped_test_is_verified() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(host.join("test_old.py"), OLD)?;
    let run = edit(
        root,
        &["--name", "enable"],
        "sed -i '/unittest.skip/d' test_old.py",
    )
    .await?;
    assert!(run.stderr.contains("PRESERVED passed"), "{}", run.stderr);
    assert!(!run.stderr.contains("publication: held"), "{}", run.stderr);
    assert!(!fs::read_to_string(host.join("test_old.py"))?.contains("skip"));
    Ok(())
}

#[tokio::test]
async fn read_only_and_isolated_tasks_compare_with_their_own_start() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    fs::write(root.join("project Ω/test_old.py"), OLD)?;
    let check = invoke(
        root,
        &["--name", "verify", "Verify this project"],
        "",
        &[answer("Checked")],
        true,
    )
    .await?;
    assert_eq!(check.stdout, "Checked\n", "{}", check.stderr);
    // Nothing is published from an isolated session, so a skip added by one
    // task is long-standing for the next one.
    let write = OLD.replace('\n', "\\n").replace('\'', "\"");
    for (id, command, verdict) in [
        (
            "first",
            format!("printf '{write}' > test_old.py"),
            "SKIPS    not verified",
        ),
        ("second", "echo 1 > note.txt".into(), "SKIPS    accepted"),
    ] {
        let args = if id == "first" {
            vec!["--isolated", "--name", "alone", "Edit the project"]
        } else {
            vec!["--resume", "alone", "Edit the project"]
        };
        let run = invoke(root, &args, "", &[bash(id, &command), answer("done")], true).await?;
        assert!(run.stderr.contains(verdict), "{id}: {}", run.stderr);
    }
    Ok(())
}
