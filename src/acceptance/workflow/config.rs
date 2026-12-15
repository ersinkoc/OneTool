use super::*;

#[tokio::test]
async fn session_config_precedence_is_per_field_and_opt_in() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let user = root.join(".onetool/config.json");
    let project = root.join("project Ω/.onetool.json");
    fs::write(
        &user,
        r#"{"version":1,"turns":7,"tokens":4000,"task_seconds":90}"#,
    )?;
    fs::write(
        &project,
        r#"{"version":1,"turns":8,"tokens":5000,"repairs":0}"#,
    )?;
    for (args, expected) in [
        (
            vec!["--name", "demo"],
            "--turns 7 | --task-seconds 90 | --tokens 4000 | --repairs 2",
        ),
        (
            vec!["session", "demo", "--project-config", "--tokens", "6000"],
            "--turns 8 | --task-seconds 90 | --tokens 6000 | --repairs 0",
        ),
        (
            vec!["--project-config", "--turns", "1", "--repairs", "2"],
            "--turns 1 | --task-seconds 90 | --tokens 5000 | --repairs 2",
        ),
        (
            vec!["--no-config"],
            "--turns off | --task-seconds off | --tokens off | --repairs 2",
        ),
    ] {
        let run = invoke(root, &args, "/budget\n/exit\n", &[], true).await?;
        assert!(run.stderr.contains(expected), "{}", run.stderr);
        assert!(run.stdout.is_empty());
    }
    assert!(!root.join(".onetool/sessions/session-demo").exists());
    Ok(())
}

#[tokio::test]
async fn session_config_rejects_bad_settings_before_work() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let user = root.join(".onetool/config.json");
    for invalid in [
        "{}",
        "[1,2,3,4,0]",
        r#"{"version":2}"#,
        r#"{"version":1,"turns":0}"#,
        r#"{"version":1,"task_seconds":-1}"#,
        r#"{"version":1,"tokens":null}"#,
        r#"{"version":1,"repairs":3}"#,
        r#"{"version":1,"tokens":2,"tokens":3}"#,
        r#"{"version":1,"tokens":"private-marker"}"#,
    ] {
        fs::write(&user, invalid)?;
        let run = invoke(root, &["--name", "demo"], "/exit\n", &[], false).await?;
        assert_eq!(run.code, 1);
        assert!(run.stderr.contains("config.json") && !run.stderr.contains("private-marker"));
    }
    fs::write(&user, vec![b' '; 16385])?;
    let bad = invoke(root, &["--name", "demo"], "", &[], false).await?;
    assert!(bad.stderr.contains("config.json"));
    invoke(root, &["--no-config"], "/exit\n", &[], true).await?;
    assert!(!root.join(".onetool/sessions/session-demo").exists());
    Ok(())
}

#[tokio::test]
async fn session_config_cannot_authorize_tools_or_change_a_checkpoint() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let project = root.join("project Ω/.onetool.json");
    fs::write(&project, r#"{"version":1,"publish":"always"}"#)?;
    invoke(
        root,
        &[
            "--name",
            "safe",
            "--mode",
            "ask",
            "--publish",
            "never",
            "Explain",
        ],
        "",
        &[answer("ok")],
        true,
    )
    .await?;
    let state = root.join(".onetool/sessions/session-safe/state.json");
    let before = fs::read(&state)?;
    let args = [
        "--resume",
        "safe",
        "--project-config",
        "--mode",
        "ask",
        "--publish",
        "never",
    ];
    for field in [
        "publish",
        "mode",
        "memory",
        "tool_details",
        "command",
        "non_interactive",
    ] {
        fs::write(
            &project,
            json!({"version":1, (field):"private-marker"}).to_string(),
        )?;
        let denied = invoke(root, &args, "/exit\n", &[], false).await?;
        assert_eq!(denied.code, 1);
        assert!(
            denied.stderr.contains(".onetool.json") && !denied.stderr.contains("private-marker")
        );
        assert_eq!(fs::read(&state)?, before);
    }
    fs::write(&project, r#"{"version":1,"turns":1}"#)?;
    let mut args = args.to_vec();
    args.push("Edit a");
    let run = invoke(root, &args, "", &[bash("no", "echo unsafe > a")], false).await?;
    assert!(run.stderr.contains("Bash: rejected") && run.stderr.contains("turn budget exhausted"));
    assert!(!root.join("project Ω/a").exists());
    assert!(!run.requests[0].to_string().contains(".onetool.json"));
    Ok(())
}

#[tokio::test]
async fn session_config_requires_regular_project_file_and_sync() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let project = root.join("project Ω/.onetool.json");
    let args = ["--project-config"];
    let missing = invoke(root, &args, "", &[], false).await?;
    assert!(missing.stderr.contains(".onetool.json"));
    fs::write(root.join("other"), r#"{"version":1}"#)?;
    fs::hard_link(root.join("other"), &project)?;
    let linked = invoke(root, &args, "", &[], false).await?;
    assert!(linked.stderr.contains(".onetool.json"));
    fs::remove_file(&project)?;
    fs::write(project, r#"{"version":1,"tokens":1}"#)?;
    invoke(
        root,
        &["--name", "blank", "--isolated", "Explain"],
        "",
        &[answer("done")],
        true,
    )
    .await?;
    for args in [
        vec!["--resume", "blank", "--project-config"],
        vec!["--project-config"],
    ] {
        let denied = invoke(root, &args, "/resume blank\n/exit\n", &[], false).await?;
        assert!(
            denied.stderr.contains("synchronized session"),
            "{}",
            denied.stderr
        );
    }
    for flag in ["--isolated", "--no-config"] {
        assert!(Cli::try_parse_from(["onetool", "--project-config", flag]).is_err());
    }
    Ok(())
}
