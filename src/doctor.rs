//! Local preflight: no login initialization, pulls, containers or workspace writes.
use crate::{
    auth,
    project::sync::{Only, TooLarge, Workspace},
    shell,
};
use anyhow::{Context, Result, ensure};
use std::{io::Write, path::Path, process::Stdio, time::Duration};

mod manifest;

async fn inspect(image: Option<&str>) -> Result<String> {
    let mut cmd = shell::docker();
    match image {
        None => cmd.args(["info", "--format", "{{.OSType}}"]),
        Some(id) => cmd.args(["image", "inspect", "--format", "{{.Os}}", id]),
    };
    // Do not echo daemon diagnostics (they may include local configuration).
    let output = tokio::time::timeout(Duration::from_secs(18), cmd.stderr(Stdio::null()).output())
        .await
        .context("Docker timed out; restart the engine")?
        .context("cannot run docker; install Docker Desktop or the Docker CLI and check PATH")?;
    ensure!(output.status.success(), "Docker inspection failed");
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

// Match the pinned development image, not whatever happens to be on host PATH.
// This is an inventory, never a build, package resolution or execution of project code.
fn readiness(
    out: &mut impl Write,
    project: &crate::project::Project,
    available: bool,
) -> Result<()> {
    writeln!(
        out,
        "[INFO] Toolchains: Rust/Cargo, Python 3, GCC (pinned coding image {}; not executed)",
        if available { "present" } else { "unavailable" }
    )?;
    crate::project::prepare::describe(out, project)?;
    for name in [
        "Cargo.toml",
        "requirements.txt",
        "pyproject.toml",
        "package.json",
        "go.mod",
        "Makefile",
    ] {
        let Some(text) = project.manifest(name)? else {
            continue;
        };
        writeln!(out, "[INFO] Manifest: {name}")?;
        let risk = match name {
            "Cargo.toml" => manifest::cargo_gap(&text),
            "requirements.txt" => text
                .lines()
                .map(str::trim)
                .any(|l| !l.is_empty() && !l.starts_with('#')),
            "pyproject.toml" => manifest::python_gap(&text),
            "package.json" | "go.mod" => true,
            _ => false,
        };
        if risk {
            writeln!(
                out,
                "[WARN] {name}: dependencies or toolchain likely unavailable offline; check vendored inputs before testing"
            )?;
        }
    }
    let suites = crate::session::verify::select(project);
    if suites.is_empty() {
        writeln!(
            out,
            "[INFO] No supported test suite detected; build and tests unverified. Use /verify COMMAND."
        )?;
    }
    for suite in suites {
        writeln!(out, "[INFO] Check unverified: {}", suite.reason())?;
    }
    Ok(())
}

async fn report(
    out: &mut impl Write,
    account: &Path,
    cwd: &Path,
    only: Only,
    probe: impl AsyncFn(Option<&str>) -> Result<String>,
) -> Result<()> {
    let mut failed = false;
    match probe(None).await {
        Ok(os) if os == "linux" => writeln!(out, "[OK] Docker: Linux engine")?,
        other => {
            failed = true;
            match other {
                Ok(_) => writeln!(out, "[FAIL] Docker: switch to Linux containers")?,
                Err(e) => writeln!(
                    out,
                    "[FAIL] Docker: {e}. Start Docker and verify `docker info`."
                )?,
            }
        }
    }
    let engine_ready = !failed;
    let mut coding_ready = false;
    for (mode, image) in [("session", shell::DEV_IMAGE), ("run", shell::IMAGE)] {
        if !engine_ready {
            writeln!(out, "[SKIP] {mode} image: check again after fixing Docker")?;
        } else if probe(Some(image)).await.is_ok_and(|os| os == "linux") {
            coding_ready |= image == shell::DEV_IMAGE;
            writeln!(out, "[OK] {mode} image: {image}")?;
        } else {
            failed = true;
            writeln!(
                out,
                "[FAIL] {mode} image unavailable; run docker pull {image}"
            )?;
        }
    }
    match auth::readiness(account) {
        Ok(state) => writeln!(out, "[OK] Account: {state}")?,
        Err(e) => {
            failed = true;
            writeln!(out, "[FAIL] Account: {e}. Check permissions in ~/.onetool.")?;
        }
    }
    match Workspace::preview_only(cwd, account, only.clone()) {
        Ok((project, bytes)) => {
            writeln!(
                out,
                "[OK] Workspace: {} eligible files ({bytes} bytes)",
                project.tool_paths().len()
            )?;
            readiness(out, &project, coding_ready)?;
            for path in only.missing_packages(cwd, &project) {
                writeln!(
                    out,
                    "[INFO] The selection leaves out {path:?}, which Python needs to find the tests. Add: --only {path:?}"
                )?;
            }
        }
        Err(e) => {
            failed = true;
            write!(out, "[FAIL] Workspace: {e:#}")?;
            // The size report and a refused --only already say what to do.
            if !e.is::<TooLarge>() && only.is_empty() {
                write!(
                    out,
                    ". Choose a small project, adjust .onetoolignore or use --isolated."
                )?;
            }
            writeln!(out)?;
        }
    }
    ensure!(!failed, "resolve failed checks and rerun onetool doctor");
    Ok(())
}

pub async fn run(only: &[String]) -> Result<()> {
    report(
        &mut std::io::stdout(),
        &auth::account_dir()?,
        &std::env::current_dir()?,
        Only::parse(only)?,
        inspect,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[tokio::test]
    async fn preview_identifies_offline_risk_without_opening_ignored_files() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let cwd = tmp.path().join("project");
        fs::create_dir(&cwd)?;
        fs::write(
            cwd.join("Cargo.toml"),
            "[dependencies]\nprivate_crate='1'\n",
        )?;
        fs::write(cwd.join(".onetoolignore"), "package.json\n")?;
        fs::write(cwd.join("package.json"), "{}")?;
        let account = tmp.path().join("account");
        let mut out = Vec::new();
        assert!(
            report(&mut out, &account, &cwd, Only::default(), async |_| Ok(
                "linux".into()
            ))
            .await
            .is_err()
        );
        let text = String::from_utf8(out)?;
        for required in [
            "Cargo.toml",
            "Rust",
            "likely unavailable offline",
            "Preparation profile: rust-v1",
            "onetool prepare --help",
            "unverified",
            "cargo test --offline",
        ] {
            assert!(text.contains(required), "{text}");
        }
        assert!(!text.contains("private_crate") && !text.contains("package.json"));
        assert!(!account.exists());
        assert_eq!(fs::read_dir(cwd)?.count(), 3);
        Ok(())
    }

    #[tokio::test]
    async fn a_selection_without_its_parent_package_is_reported() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let cwd = tmp.path().join("project");
        fs::create_dir_all(cwd.join("services/api"))?;
        for name in ["__init__.py", "api/__init__.py", "api/test_a.py"] {
            fs::write(cwd.join("services").join(name), "")?;
        }
        let account = tmp.path().join(".onetool");
        let hint = "Add: --only \"services/__init__.py\"";
        for (paths, shown) in [
            (&["services/api"][..], true),
            (&["services/api", "services/__init__.py"], false),
        ] {
            let only = Only::parse(&paths.iter().map(|p| (*p).into()).collect::<Vec<_>>())?;
            let mut out = Vec::new();
            // No account: the report itself fails.
            let linux = async |_: Option<&str>| Ok("linux".into());
            assert!(report(&mut out, &account, &cwd, only, linux).await.is_err());
            let text = String::from_utf8(out)?;
            assert_eq!(text.contains(hint), shown, "{text}");
        }
        Ok(())
    }

    #[tokio::test]
    async fn failures_are_independent_and_do_not_create_storage() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let account = tmp.path().join(".onetool");
        let mut out = Vec::new();
        let result = report(
            &mut out,
            &account,
            tmp.path(),
            Only::default(),
            async |image| {
                assert!(image.is_none());
                anyhow::bail!("unavailable")
            },
        )
        .await;
        assert!(result.is_err());
        let text = String::from_utf8(out)?;
        for expected in [
            "docker info",
            "[SKIP] session",
            "[SKIP] run",
            "onetool login",
            "--isolated",
        ] {
            assert!(text.contains(expected), "{text}");
        }
        assert!(!account.exists());
        Ok(())
    }

    #[tokio::test]
    async fn images_account_and_workspace_follow_real_constraints() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let account = tmp.path().join(".onetool");
        let cwd = tmp.path().join("project");
        fs::create_dir(&account)?;
        fs::create_dir(&cwd)?;
        let record = account.join("session.json");
        fs::write(&record, "malformed-private-value")?;
        fs::File::create(cwd.join("large"))?.set_len(8 * 1024 * 1024 + 1)?;
        let mut out = Vec::new();
        let result = report(&mut out, &account, &cwd, Only::default(), async |image| {
            ensure!(image != Some(shell::DEV_IMAGE), "missing");
            Ok("linux".into())
        })
        .await;
        let text = String::from_utf8(out)?;
        assert!(result.is_err());
        assert!(text.contains(&format!("docker pull {}", shell::DEV_IMAGE)));
        assert!(text.contains("[OK] run image") && text.contains("[FAIL] Workspace"));
        assert!(text.contains("The limit is 4,096 files and 8 MiB") && text.contains("\"large\""));
        assert!(text.contains("invalid account") && !text.contains("private-value"));
        fs::write(cwd.join(".onetoolignore"), "large\n")?;
        fs::write(cwd.join("visible"), "ok")?;
        let data = serde_json::json!({"host":"demo","client":"local","subject":"test","grant":{
            "scope":"chatgpt.tokens.use.direct","access":"fixture-private-value","refresh":"fixture-only","expires":u64::MAX}});
        fs::write(&record, data.to_string())?;
        let mut out = Vec::new();
        report(&mut out, &account, &cwd, Only::default(), async |_| {
            Ok("linux".into())
        })
        .await?;
        let text = String::from_utf8(out)?;
        assert!(text.contains("1 eligible files (2 bytes)") && text.matches("[OK]").count() == 5);
        assert!(!text.contains("private-value"));
        assert_eq!(fs::read_to_string(&record)?, data.to_string());
        assert!(!account.join("lock").exists());
        let mut expired = data;
        expired["grant"]["expires"] = 1.into();
        fs::write(&record, expired.to_string())?;
        assert!(auth::readiness(&account)?.contains("refresh required"));
        assert_eq!(fs::read_to_string(&record)?, expired.to_string());
        let lock = fs::File::create(account.join("lock"))?;
        lock.try_lock()?;
        assert!(
            auth::readiness(&account)
                .unwrap_err()
                .to_string()
                .contains("other OneTool")
        );
        Ok(())
    }
}
