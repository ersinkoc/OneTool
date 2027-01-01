//! "Do not change the tests" lets the task edit, so the sync must keep it.
use super::*;

const TEST: &str = "import unittest\nfrom calc import add\nclass Add(unittest.TestCase):\n def test_add(self): self.assertEqual(add(1, 2), 3)\n";
const GOOD: &str = "printf 'def add(a, b):\\n    return a + b\\n' > calc.py";
const WEAK: &str = "printf 'import unittest\\nclass Add(unittest.TestCase):\\n def test_add(self): self.assertTrue(True)\\n' > test_calc.py";

fn project(root: &Path) -> Result<std::path::PathBuf> {
    let host = root.join("project Ω");
    fs::write(host.join("calc.py"), "def add(a, b):\n    return a - b\n")?;
    fs::write(host.join("test_calc.py"), TEST)?;
    Ok(host)
}

async fn run(root: &Path, args: &[&str], input: &str, commands: &[&str]) -> Result<Run> {
    let mut replies: Vec<_> = commands
        .iter()
        .enumerate()
        .map(|(i, command)| {
            bash(
                &format!("step-{}-{i}-{}", args.len(), command.len()),
                command,
            )
        })
        .collect();
    if !commands.is_empty() {
        replies.push(answer("done"));
    }
    invoke(root, args, input, &replies, true).await
}

fn state(root: &Path, name: &str) -> Result<Value> {
    let path = format!(".onetool/sessions/session-{name}/state.json");
    Ok(serde_json::from_slice(&fs::read(root.join(path))?)?)
}

fn held(run: &Run) -> bool {
    run.stderr.contains("publication: held")
}

#[tokio::test]
async fn a_changed_protected_test_is_held_until_a_person_approves() -> Result<()> {
    for prompt in [
        "Fix add. Do not change the tests.",
        "add hatasını düzelt, testleri değiştirme",
    ] {
        let tmp = fixture()?;
        let root = tmp.path();
        let host = project(root)?;
        let first = run(
            root,
            &["--name", "keep", "--publish", "always", prompt],
            "",
            &[&format!("{GOOD}; {WEAK}")],
        )
        .await?;
        assert!(
            first.stderr.contains("PROTECT  existing tests"),
            "{}",
            first.stderr
        );
        assert!(held(&first), "{}", first.stderr);
        assert!(first.stderr.contains("PROTECTED") && first.stderr.contains("\"test_calc.py\""));
        let sent = first.requests[1].to_string();
        assert!(
            sent.contains("protected by the user's request but changed"),
            "{sent}"
        );
        assert!(
            first.requests[0]["instructions"]
                .as_str()
                .context("instructions")?
                .contains("Protected in this task: existing tests.")
        );

        // Releases before version 4 would sync this with the next task.
        assert_eq!(state(root, "keep")?["version"], 4);

        // Neither a retry nor a later task without the limit releases it.
        let retry = run(
            root,
            &[
                "--resume",
                "keep",
                "--publish",
                "always",
                "--non-interactive",
            ],
            "",
            &[],
        )
        .await?;
        assert!(
            retry.stderr.contains("protected files changed"),
            "{}",
            retry.stderr
        );
        assert_eq!(state(root, "keep")?["version"], 4);
        let later = run(
            root,
            &["--resume", "keep", "Update the tests"],
            "",
            &["echo hi > note.txt"],
        )
        .await?;
        assert!(held(&later), "{}", later.stderr);
        // The model is not told to keep what this task asks it to change.
        let told = later.requests[0]["instructions"].as_str();
        assert!(!told.context("instructions")?.contains("Protected in"));
        assert!(
            !later.requests[1]["input"]
                .as_array()
                .context("input")?
                .last()
                .context("result")?
                .to_string()
                .contains("protected by")
        );
        assert_eq!(state(root, "keep")?["version"], 4);
        assert_eq!(fs::read_to_string(host.join("test_calc.py"))?, TEST);
        assert!(fs::read_to_string(host.join("calc.py"))?.contains("a - b"));
        assert!(!host.join("note.txt").exists());

        let approved = run(
            root,
            &["--resume", "keep", "--publish", "ask"],
            "y\n/exit\n",
            &[],
        )
        .await?;
        assert!(
            approved.stderr.contains("PROTECTED") && approved.stderr.contains("[y/N]"),
            "{}",
            approved.stderr
        );
        assert_ne!(fs::read_to_string(host.join("test_calc.py"))?, TEST);
        assert!(host.join("note.txt").exists());
        let saved = state(root, "keep")?;
        assert_eq!(saved.get("protected"), None);
        assert_eq!(saved["version"], 2);
    }
    Ok(())
}

#[tokio::test]
async fn a_new_or_restored_test_syncs() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = project(root)?;
    let restore = "cp /tmp/saved test_calc.py";
    let done = run(
        root,
        &[
            "--name",
            "free",
            "--publish",
            "always",
            "Fix add. Do not change the tests.",
        ],
        "",
        &[
            &format!("cp test_calc.py /tmp/saved; {GOOD}; {WEAK}"),
            restore,
            "cp test_calc.py test_more.py",
        ],
    )
    .await?;
    assert!(!held(&done), "{}", done.stderr);
    assert!(fs::read_to_string(host.join("calc.py"))?.contains("a + b"));
    assert_eq!(fs::read_to_string(host.join("test_calc.py"))?, TEST);
    assert!(host.join("test_more.py").exists());
    // The next task is not bound by a limit that was kept.
    let next = run(root, &["--resume", "free", "Update the tests"], "", &[WEAK]).await?;
    assert!(
        !next.stderr.contains("PROTECT") && !held(&next),
        "{}",
        next.stderr
    );
    assert_ne!(fs::read_to_string(host.join("test_calc.py"))?, TEST);
    Ok(())
}

#[tokio::test]
async fn a_patch_to_a_protected_file_is_refused_at_once() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = project(root)?;
    let patch = |id: &str, path: &str, old: &str, new: &str| {
        file_call(
            id,
            "apply_patch",
            json!({"path":path, "old_text":old, "new_text":new}),
        )
    };
    let run = invoke(
        root,
        &[
            "--name",
            "patch",
            "--publish",
            "always",
            "Fix add without changing test_calc.py",
        ],
        "",
        &[
            patch("one", "test_calc.py", "add(1, 2), 3", "add(1, 2), -1"),
            patch("two", "calc.py", "a - b", "a + b"),
            answer("done"),
        ],
        true,
    )
    .await?;
    assert!(
        run.stderr.contains("PROTECT  test_calc.py"),
        "{}",
        run.stderr
    );
    assert!(
        run.requests[1]
            .to_string()
            .contains("Protected by the user's request")
    );
    assert!(!held(&run), "{}", run.stderr);
    assert_eq!(fs::read_to_string(host.join("test_calc.py"))?, TEST);
    assert!(fs::read_to_string(host.join("calc.py"))?.contains("a + b"));
    Ok(())
}

#[tokio::test]
async fn a_label_allows_a_reason_and_still_protects_the_tests() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = project(root)?;
    let request = "Fix add. It subtracts the second number. Do not change the tests.";
    let plain = run(
        root,
        &["--name", "plain", "--publish", "always", request],
        "",
        &[GOOD],
    )
    .await?;
    assert!(
        plain.stderr.contains("PLAN     inspection"),
        "{}",
        plain.stderr
    );
    assert!(
        plain.stderr.contains("NOTE     Read-only: a sentence"),
        "{}",
        plain.stderr
    );
    assert!(fs::read_to_string(host.join("calc.py"))?.contains("a - b"));

    // A quiet run hides PLAN, but not that the change will not happen.
    let quiet = run(
        root,
        &["--quiet", "--name", "quiet", "--publish", "always", request],
        "",
        &[GOOD],
    )
    .await?;
    assert!(!quiet.stderr.contains("PLAN  "), "{}", quiet.stderr);
    assert!(
        quiet.stderr.contains("NOTE     Read-only: a sentence"),
        "{}",
        quiet.stderr
    );

    let labelled = format!("Edit: {request}");
    let weak = run(
        root,
        &["--name", "weak", "--publish", "always", &labelled],
        "",
        &[&format!("{GOOD}; {WEAK}")],
    )
    .await?;
    assert!(
        weak.stderr.contains("PROTECT  existing tests"),
        "{}",
        weak.stderr
    );
    assert!(!weak.stderr.contains("NOTE  "), "{}", weak.stderr);
    assert!(held(&weak), "{}", weak.stderr);
    assert_eq!(fs::read_to_string(host.join("test_calc.py"))?, TEST);

    let good = run(
        root,
        &["--name", "good", "--publish", "always", &labelled],
        "",
        &[GOOD],
    )
    .await?;
    assert!(!held(&good), "{}", good.stderr);
    assert!(fs::read_to_string(host.join("calc.py"))?.contains("a + b"));
    assert_eq!(fs::read_to_string(host.join("test_calc.py"))?, TEST);
    Ok(())
}

#[tokio::test]
async fn a_paused_protected_task_is_closed_to_older_releases() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = project(root)?;
    let prompt = "Edit: rewrite add. Do not change the tests.";
    let paused = invoke(
        root,
        &[
            "--name",
            "wait",
            "--publish",
            "always",
            "--turns",
            "1",
            prompt,
        ],
        "",
        &[bash("one", GOOD)],
        false,
    )
    .await?;
    assert!(!paused.stdout.contains("done"));
    assert_eq!(state(root, "wait")?["version"], 4);
    let done = run(root, &["--resume", "wait"], "", &["true"]).await?;
    assert!(!held(&done), "{}", done.stderr);
    assert!(fs::read_to_string(host.join("calc.py"))?.contains("a + b"));
    assert_eq!(state(root, "wait")?["version"], 1);
    Ok(())
}
