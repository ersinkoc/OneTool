//! Real CLI, isolated home, no Docker or account needed to stage offline inputs.
use anyhow::Result;
use std::{fs, path::Path, process::Output, time::Duration};
use tokio::{process::Command, time::timeout};

async fn prepare(home: &Path, args: &[&str]) -> Result<Output> {
    Ok(timeout(
        Duration::from_secs(30),
        Command::new(env!("CARGO_BIN_EXE_onetool"))
            .current_dir(home.join("project Ω"))
            .env("HOME", home)
            .env("USERPROFILE", home)
            .arg("prepare")
            .args(args)
            .kill_on_drop(true)
            .output(),
    )
    .await??)
}

#[tokio::test]
async fn reject_missing_lock_unusable_inputs_and_unsafe_destinations() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let project = home.join("project Ω");
    fs::create_dir(&project)?;
    fs::write(
        project.join("Cargo.toml"),
        "[package]\nname='app'\nversion='0.1.0'\n",
    )?;
    let missing = prepare(home, &["rust"]).await?;
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8(missing.stderr)?.contains("Cargo.lock"));
    fs::write(project.join("Cargo.lock"), "version = 4\n")?;
    let deps = home.join("sources");
    fs::create_dir(&deps)?;
    fs::write(deps.join("Cargo.toml"), "[package]\n")?;
    fs::write(deps.join("module.rs"), "pub fn value() {}")?;
    fs::write(deps.join(".onetoolignore"), "*.rs\n")?;
    for args in [
        vec!["rust", "--output", "../ready"],
        vec!["rust", "--deps", "../sources"],
        vec!["rust", "--deps", "../absent"],
        vec!["rust", "--deps", "../.onetool"],
        vec!["rust", "--deps", "../project Ω"],
        vec!["python"],
        vec!["unknown"],
    ] {
        let result = prepare(home, &args).await?;
        assert!(
            !result.status.success() && result.stdout.is_empty(),
            "{args:?}"
        );
    }
    let preview = prepare(home, &["rust"]).await?;
    assert!(preview.status.success());
    let hash = String::from_utf8(preview.stdout)?;
    for path in ["ready", "../.onetool", "../sources/out", "../project Ω"] {
        let result = prepare(home, &["rust", "--expect", hash.trim(), "--output", path]).await?;
        assert!(!result.status.success() && result.stdout.is_empty());
    }
    assert_eq!(fs::read_dir(home)?.count(), 2);
    assert_eq!(fs::read_dir(&project)?.count(), 2);
    assert_eq!(fs::read_dir(&deps)?.count(), 3);
    fs::write(deps.join(".onetoolignore"), "")?;
    let staged = prepare(home, &["rust", "--deps", "../sources"]).await?;
    assert!(staged.status.success());
    assert_ne!(staged.stdout, hash.as_bytes());
    let staged_hash = String::from_utf8(staged.stdout)?;
    let export = [
        "rust",
        "--deps",
        "../sources",
        "--expect",
        staged_hash.trim(),
        "--output",
        "../ready",
    ];
    fs::write(project.join("Cargo.lock"), "version = 3\n")?;
    assert!(!prepare(home, &export).await?.status.success());
    assert!(!home.join("ready").exists());
    fs::write(project.join("Cargo.lock"), "version = 4\n")?;
    assert!(prepare(home, &export).await?.status.success());
    assert_eq!(
        fs::read(home.join("ready/offline_deps/module.rs"))?,
        b"pub fn value() {}"
    );
    Ok(())
}

#[tokio::test]
async fn prepare_requires_reviewed_inputs_and_never_overwrites() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let project = home.join("project Ω");
    fs::create_dir(&project)?;
    fs::write(
        project.join("test_case.py"),
        "from offline_deps import calc\n",
    )?;
    fs::write(project.join(".env"), "excluded")?;
    fs::write(project.join("requirements.txt"), "calc==1.0\n")?;
    let deps = home.join("local deps");
    fs::create_dir(&deps)?;
    fs::write(deps.join("calc.py"), "number = 2\n")?;
    fs::write(deps.join(".env"), "excluded")?;
    let args = ["python", "--deps", "../local deps"];
    let preview = prepare(home, &args).await?;
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );
    let hash = String::from_utf8(preview.stdout)?;
    let hash = hash.trim();
    assert_eq!(hash.len(), 64);
    assert!(hash.bytes().all(|c| c.is_ascii_hexdigit()));
    let info = String::from_utf8(preview.stderr)?;
    assert!(
        info.contains("Python 3.11.2") && info.contains("@sha256:") && info.contains("unverified")
    );
    assert!(!info.contains("calc==") && !info.contains("number ="));
    let out = home.join("ready Ω");
    let export = [
        "python",
        "--deps",
        "../local deps",
        "--expect",
        hash,
        "--output",
        "../ready Ω",
    ];
    fs::write(deps.join("calc.py"), "number = 3\n")?;
    assert!(!prepare(home, &export).await?.status.success());
    assert!(!out.exists());
    fs::write(deps.join("calc.py"), "number = 2\n")?;
    fs::write(project.join("requirements.txt"), "calc==2.0\n")?;
    assert!(!prepare(home, &export).await?.status.success());
    assert!(!out.exists());
    fs::write(project.join("requirements.txt"), "calc==1.0\n")?;
    let result = prepare(home, &export).await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(String::from_utf8(result.stdout)?.trim(), hash);
    assert_eq!(fs::read(out.join("offline_deps/calc.py"))?, b"number = 2\n");
    assert!(!out.join(".env").exists() && !out.join("offline_deps/.env").exists());
    assert!(!project.join("offline_deps").exists());
    let checked = timeout(
        Duration::from_secs(30),
        Command::new(env!("CARGO_BIN_EXE_onetool"))
            .current_dir(&out)
            .env("HOME", home)
            .env("USERPROFILE", home)
            .args(["prepare", "python", "--expect", hash])
            .kill_on_drop(true)
            .output(),
    )
    .await??;
    assert!(checked.status.success());
    assert_eq!(String::from_utf8(checked.stdout)?.trim(), hash);
    fs::write(out.join("test_case.py"), "keep")?;
    assert!(!prepare(home, &export).await?.status.success());
    assert_eq!(fs::read(out.join("test_case.py"))?, b"keep");
    assert!(!home.join(".onetool").exists());
    Ok(())
}
