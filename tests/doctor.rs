//! Exercise the shipped entry point with isolated storage, not a developer login.
use anyhow::{Result, ensure};
use std::{fs, time::Duration};
use tokio::{process::Command, time::timeout};

#[tokio::test]
async fn doctor_reports_all_checks_before_login_without_creating_an_account() -> Result<()> {
    let home = tempfile::tempdir()?;
    let cwd = home.path().join("project Ω");
    fs::create_dir(&cwd)?;
    fs::write(cwd.join("file.txt"), "sample")?;
    let output = timeout(
        Duration::from_secs(60),
        Command::new(env!("CARGO_BIN_EXE_onetool"))
            .arg("doctor")
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .current_dir(&cwd)
            .kill_on_drop(true)
            .output(),
    )
    .await??;
    let report = String::from_utf8(output.stdout)?;
    ensure!(!output.status.success(), "unsigned account should fail");
    for message in [
        "Docker:",
        "session image",
        "run image",
        "[FAIL] Account:",
        "onetool login",
        "[OK] Workspace:",
        "6 bytes",
    ] {
        assert!(report.contains(message), "{message}: {report}");
    }
    assert!(!home.path().join(".onetool").exists());
    assert_eq!(fs::read_dir(cwd)?.count(), 1);
    Ok(())
}
