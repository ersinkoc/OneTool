use super::*;
use crate::shell::Shell;
use std::fs;

#[tokio::test]
async fn pinned_tools_and_staged_sources_work_in_fresh_offline_checks() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let project = tmp.path().join("project");
    let deps = tmp.path().join("inputs");
    let account = tmp.path().join(".onetool");
    fs::create_dir_all(project.join("src"))?;
    fs::create_dir_all(deps.join("calc/src"))?;
    fs::write(
        project.join("Cargo.toml"),
        "[package]\nname='app'\nversion='0.1.0'\nedition='2024'\n[dependencies]\ncalc={path='offline_deps/calc'}\n",
    )?;
    fs::write(
        project.join("Cargo.lock"),
        "version = 4\n\n[[package]]\nname = \"app\"\nversion = \"0.1.0\"\ndependencies = [\n \"calc\",\n]\n\n[[package]]\nname = \"calc\"\nversion = \"0.1.0\"\n",
    )?;
    fs::write(
        project.join("src/lib.rs"),
        "#[test] fn check() { assert_eq!(calc::number(), 42); }",
    )?;
    fs::write(
        deps.join("calc/Cargo.toml"),
        "[package]\nname='calc'\nversion='0.1.0'\nedition='2024'\n",
    )?;
    fs::write(deps.join("calc/src/lib.rs"), "pub fn number() -> u8 { 42 }")?;
    fs::write(deps.join("maths.py"), "number = 42\n")?;
    fs::write(
        project.join("test_calc.py"),
        "import unittest\nfrom offline_deps import maths\nclass Case(unittest.TestCase):\n def test_number(self): self.assertEqual(maths.number, 42)\n",
    )?;
    let (source, _) = sync::Workspace::preview(&project, &account)?;
    let mut shell = Shell::default();
    // New sessions are told these names, so the model does not have to guess.
    for source in [
        include_str!("../../session.rs"),
        include_str!("../../session/startup.rs"),
    ] {
        assert!(source.contains("python3, or python in Bash; pytest is not installed"));
    }
    // Only Bash knows `python`: a project that starts it as a program must
    // still see that the image has none.
    let names = r#"set -e
        python -c 'import sys; assert sys.argv[1:] == ["a b", "*"]' 'a b' '*'
        test "$(VALUE=1 bash -c 'python -c "import os; print(os.environ[\"VALUE\"])"')" = 1
        code=0; python -c 'raise SystemExit(5)' || code=$?; test "$code" = 5
        test "$(echo 'print(2)' | python)" = 2
        ! sh -c 'python -V' 2>/dev/null
        ! command -v pytest && ! python -c 'import pytest' 2>/dev/null"#;
    let names = shell.check_output(names, &Project::default(), 30).await?;
    assert!(names.status.success(), "{}{}", names.stdout, names.stderr);
    let versions = shell.check_output("set -e\nrustc -V; cargo -V; gcc -dumpfullversion; python3 -V; test \"$CARGO_NET_OFFLINE\" = true; test $(id -u) != 0", &Project::default(), 30).await?;
    assert!(versions.status.success());
    let mut lines = versions.stdout.lines();
    assert!(lines.next().is_some_and(|s| s.starts_with("rustc 1.99.1 ")));
    assert!(lines.next().is_some_and(|s| s.starts_with("cargo 1.99.1 ")));
    assert_eq!(lines.next(), Some("12.2.0"));
    assert_eq!(lines.next(), Some("Python 3.11.2"));
    let mut hashes = Vec::new();
    for (profile, command, target) in [
        (
            Profile::Rust,
            "cargo test --locked --offline --workspace",
            "rust",
        ),
        (Profile::Python, "python3 -B -m unittest discover", "python"),
    ] {
        let missing = shell.check_output(command, &source, 30).await?;
        assert!(!missing.status.success() && !missing.truncated);
        assert!(missing.stderr.contains(DEPS), "{}", missing.stderr);
        let mut copy = source.clone();
        profile.validate(&copy)?;
        profile.add_dependencies(&mut copy, sync::Workspace::preview(&deps, &account)?.0)?;
        let hash = profile.fingerprint(&copy)?;
        let output = tmp.path().join(target);
        copy.export(&output)?;
        let (staged, _) = sync::Workspace::preview(&output, &account)?;
        assert_eq!(profile.fingerprint(&staged)?, hash);
        hashes.push(hash);
        let check = shell.check_output(command, &staged, 30).await?;
        assert!(
            check.status.success() && !check.truncated,
            "{}",
            check.stderr
        );
        assert!(match profile {
            Profile::Rust => check.stdout.contains("1 passed; 0 failed"),
            Profile::Python =>
                check.stderr.contains("Ran 1 test") && check.stderr.trim_end().ends_with("OK"),
        });
    }
    assert_ne!(hashes[0], hashes[1]);
    assert!(!project.join(DEPS).exists() && !account.exists());
    shell.close().await
}

#[test]
fn combined_snapshot_enforces_limits_and_detects_conflicts() -> Result<()> {
    let mut project = Project::default();
    for i in 0..4096 {
        project
            .0
            .insert(format!("module{i}.py"), (String::new(), false));
    }
    let mut deps = Project::default();
    deps.0.insert("calc.py".into(), (String::new(), false));
    assert!(
        Profile::Python
            .add_dependencies(&mut project, deps.clone())
            .is_err()
    );
    for collision in ["Offline_Deps/other.py", "offline_deps", "offline_deps.py"] {
        let mut project = Project::default();
        project.0.insert(collision.into(), (String::new(), false));
        assert!(
            Profile::Python
                .add_dependencies(&mut project, deps.clone())
                .is_err()
        );
    }
    Ok(())
}
