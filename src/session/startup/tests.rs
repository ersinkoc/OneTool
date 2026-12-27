use super::*;
use clap::Parser;
use std::path::PathBuf;

fn input(args: &[&str]) -> Result<Input> {
    Ok(
        crate::Cli::try_parse_from(std::iter::once("onetool").chain(args.iter().copied()))?
            .quick
            .input,
    )
}

#[test]
fn new_session_defaults_and_explicit_policies() -> Result<()> {
    use Policy::{Always, Ask, Never, Verified};
    use WorkingMode::{Auto, Edit};
    let cases: &[(&[&str], WorkingMode, Policy, bool)] = &[
        (&[], Edit, Ask, true),
        (&["--non-interactive"], Edit, Ask, true),
        (&["--mode", "auto"], Auto, Always, true),
        (&["--publish", "always"], Auto, Always, true),
        (&["--publish", "verified"], Auto, Verified, true),
        (&["--publish", "ask"], Auto, Ask, true),
        (&["--publish", "never"], Auto, Never, true),
        (&["--mode", "edit", "--publish", "never"], Edit, Never, true),
        (&["--isolated"], Auto, Always, false),
        (&["--isolated", "--mode", "edit"], Edit, Ask, false),
    ];
    for &(args, mode, policy, sync) in cases {
        let settings = validate(&input(args)?, None, 1, "demo")?;
        assert_eq!(settings.selected_mode, mode, "{args:?}");
        assert_eq!(settings.policy, policy, "{args:?}");
        assert_eq!(settings.sync, sync, "{args:?}");
    }
    assert!(input(&["--isolated", "--publish", "always"]).is_err());
    for policy in ["always", "verified"] {
        let invalid = input(&["--mode", "edit", "--publish", policy])?;
        assert!(validate(&invalid, None, 1, "demo").is_err());
    }
    Ok(())
}

/// One documented row: the command, its expected outcome and, for a resume, the saved state.
struct Row<'a> {
    saved: Option<&'a str>,
    command: &'a str,
    expected: &'a [&'a str],
}

fn table_rows<'a>(doc: &'a str, header: &str) -> Vec<Vec<&'a str>> {
    doc.lines()
        .skip_while(|line| !line.starts_with(header))
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .map(|line| {
            line.trim()
                .trim_matches('|')
                .split(" | ")
                .map(str::trim)
                .collect()
        })
        .collect()
}

fn words(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, part) in command.trim_matches('`').split('\'').enumerate() {
        if i % 2 == 1 {
            out.push(part.to_owned());
        } else {
            out.extend(part.split_whitespace().map(str::to_owned));
        }
    }
    out.remove(0);
    out
}

fn reach(mode: WorkingMode, policy: Policy, sync: bool) -> &'static str {
    if !sync {
        "Never, isolated"
    } else if mode.read_only() {
        "No edits"
    } else {
        match policy {
            Policy::Always => "Automatically, guarded",
            Policy::Verified => "Only when verified",
            Policy::Ask => "After approval",
            Policy::Never => "Held in the session",
        }
    }
}

fn saved(state: &str, root: &Path) -> Result<PathBuf> {
    use clap::ValueEnum;
    let parts: Vec<&str> = state.split_whitespace().collect();
    let [version, mode, policy, flags @ ..] = parts.as_slice() else {
        anyhow::bail!("unreadable saved state {state:?}")
    };
    let project = root.join("project");
    let account = root.join("account");
    let dir = account.join("session-demo");
    fs::create_dir_all(&project)?;
    fs::create_dir_all(&account)?;
    let mut state = Session::new("demo".into(), None, ["Edit note.txt".into()].into())?;
    state.version = version.trim_start_matches('v').parse()?;
    state.mode =
        WorkingMode::from_str(mode.trim_matches('`'), false).map_err(anyhow::Error::msg)?;
    state.policy = Policy::from_str(policy.trim_matches('`'), false).map_err(anyhow::Error::msg)?;
    state.active = None;
    for flag in flags {
        match *flag {
            "held" => state.held = true,
            "isolated" => {}
            other => anyhow::bail!("unknown saved flag {other}"),
        }
    }
    if !flags.contains(&"isolated") {
        let mut workspace = Workspace::bind(&project, &account)?;
        // A held checkpoint keeps the baseline its edits were made against.
        if state.held {
            workspace.begin(&mut state.project)?;
        }
        state.workspace = Some(workspace);
    }
    state.create(&dir)?;
    Ok(dir)
}

/// Run the startup stages a command reaches before any model call; return the
/// outcome cells the documentation should show, or the exit code it stops with.
async fn outcome(row: &Row<'_>) -> Result<Vec<String>> {
    let args = words(row.command);
    let parsed = crate::Cli::try_parse_from(
        std::iter::once("onetool").chain(args.iter().map(String::as_str)),
    );
    let cli = match parsed {
        Ok(cli) => cli,
        // Only a flag conflict counts: a mistyped documented command must fail the test.
        Err(error) if error.kind() == clap::error::ErrorKind::ArgumentConflict => {
            return Ok(vec!["2".into()]);
        }
        Err(error) => anyhow::bail!("{}: {error}", row.command),
    };
    let quick = cli.quick;
    let queued = usize::from(quick.prompt.is_some());
    let input = quick.input;
    let tmp = tempfile::tempdir()?;
    let code = |error: anyhow::Error| {
        let code = if error.is::<ApprovalRequired>() {
            "3"
        } else {
            "1"
        };
        vec![code.to_owned()]
    };
    let (settings, session) = match row.saved {
        None => match validate(&input, None, queued, "demo") {
            Ok(settings) => (settings, None),
            Err(error) => return Ok(code(error)),
        },
        Some(state) => {
            let dir = saved(state, tmp.path())?;
            let mut session = match open(&dir, "demo", true, input.mode, queued == 0, None) {
                Ok(Opening::Resume(session)) => session,
                Ok(_) => anyhow::bail!("expected a resumed checkpoint"),
                Err(error) => return Ok(code(error)),
            };
            let settings = match validate(&input, Some(&session), queued, "demo") {
                Ok(settings) => settings,
                Err(error) => return Ok(code(error)),
            };
            // Policy changes on an isolated checkpoint and changes of the selected
            // part stop here, before any prompt.
            let only = (!input.only.is_empty())
                .then(|| Only::parse(&input.only))
                .transpose()?;
            let project = tmp.path().join("project");
            let account = tmp.path().join("account");
            if let Some(only) = &only {
                fs::create_dir_all(project.join("libs"))?;
                if let Err(error) = session.resume_only(only, &dir, &project, &account) {
                    return Ok(code(error));
                }
            }
            if session.workspace.is_none()
                && input.publish.is_some()
                && let Err(error) = session
                    .resume_work(
                        VecDeque::new(),
                        input.publish,
                        &dir,
                        &project,
                        &account,
                        false,
                    )
                    .await
            {
                return Ok(code(error));
            }
            (settings, Some(session))
        }
    };
    drop(session);
    let Settings {
        selected_mode: mode,
        policy,
        sync,
        chat,
        ..
    } = settings;
    let approval = input.non_interactive && sync && policy == Policy::Ask && !mode.read_only();
    Ok(vec![
        format!("`{}`", format!("{mode:?}").to_lowercase()),
        format!("`{}`", format!("{policy:?}").to_lowercase()),
        reach(mode, policy, sync).into(),
        if chat { "Opens the prompt" } else { "Exits" }.into(),
        if approval { "0 or 3" } else { "0" }.into(),
    ])
}

#[tokio::test]
async fn documented_defaults_modes_and_exit_codes_match_startup() -> Result<()> {
    let doc = include_str!("../../../docs/compatibility.md");
    let new = table_rows(doc, "| Command | Mode |");
    let resumed = table_rows(doc, "| Saved state | Command |");
    assert!(new.len() >= 19 && resumed.len() >= 14, "tables not found");
    let rows = new
        .iter()
        .map(|cells| (None, cells.as_slice()))
        .chain(resumed.iter().map(|cells| (Some(cells[0]), &cells[1..])));
    let mut codes = std::collections::BTreeSet::new();
    for (state, cells) in rows {
        let [command, expected @ ..] = cells else {
            anyhow::bail!("empty row")
        };
        let row = Row {
            saved: state,
            command,
            expected,
        };
        let actual = outcome(&row).await?;
        let exit = row.expected.last().copied().unwrap_or_default();
        let documented: String = exit.chars().take_while(char::is_ascii_digit).collect();
        codes.insert(documented.clone());
        if let [code] = actual.as_slice() {
            assert_eq!(&documented, code, "{state:?} {command}: exit");
            assert!(
                row.expected[..4].iter().all(|cell| *cell == "—"),
                "{command}"
            );
        } else {
            assert_eq!(&row.expected[..4], &actual[..4], "{state:?} {command}");
            assert_eq!(documented, "0", "{state:?} {command}: exit");
            let three = exit.contains('3');
            assert_eq!(three, actual[4] == "0 or 3", "{state:?} {command}: exit 3");
        }
    }
    assert_eq!(codes.into_iter().collect::<Vec<_>>(), ["0", "1", "2", "3"]);
    Ok(())
}

#[tokio::test]
async fn startup_refusals_leave_checkpoints_unchanged() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = saved("v3 `edit` `ask` held", tmp.path())?;
    let bytes = fs::read(dir.join("state.json"))?;
    let refused = |result: Result<Opening>, reason: &str| match result {
        Err(error) => assert!(error.to_string().contains(reason), "{error:#}"),
        Ok(_) => panic!("expected refusal: {reason}"),
    };
    refused(
        open(&dir, "demo", false, None, false, None),
        "session exists; use --resume demo",
    );
    let fresh = tmp.path().join("account/session-other");
    refused(
        open(&fresh, "other", false, None, true, Some(tmp.path())),
        "start with a prompt or --file before exporting",
    );
    assert!(!fresh.try_exists()?);
    let Opening::Resume(mut session) = open(&dir, "demo", true, None, false, None)? else {
        anyhow::bail!("expected a resumed checkpoint")
    };
    let error = session
        .resume_work(
            ["Add tests".into()].into(),
            Some(Policy::Never),
            &dir,
            &tmp.path().join("project"),
            &tmp.path().join("account"),
            false,
        )
        .await
        .expect_err("a held checkpoint cannot take a new prompt with a policy change");
    assert!(
        error
            .to_string()
            .contains("resume without a new prompt before changing publication policy"),
        "{error:#}"
    );
    assert_eq!(fs::read(dir.join("state.json"))?, bytes);
    Ok(())
}

#[test]
fn reopen_keeps_saved_mode_and_rejects_conflicting_overrides() -> Result<()> {
    use WorkingMode::{Auto, Edit};
    for (version, mode, policy) in [
        (1, Auto, Policy::Always),
        (2, Auto, Policy::Verified),
        (3, Edit, Policy::Ask),
    ] {
        let tmp = tempfile::tempdir()?;
        let project = tmp.path().join("project");
        let account = tmp.path().join("account");
        let dir = account.join("session-demo");
        fs::create_dir(&project)?;
        fs::create_dir(&account)?;
        let mut state = Session::new("demo".into(), None, ["Edit note.txt".into()].into())?;
        state.workspace = Some(Workspace::bind(&project, &account)?);
        state.mode = mode;
        state.version = version;
        state.policy = policy;
        state.create(&dir)?;
        let bytes = fs::read(dir.join("state.json"))?;
        let Opening::Resume(saved) = open(&dir, "demo", true, None, true, None)? else {
            anyhow::bail!("expected a resumed checkpoint")
        };
        let settings = validate(&input(&["--resume", "demo"])?, Some(&saved), 0, "demo")?;
        assert_eq!((settings.selected_mode, settings.policy), (mode, policy));
        assert!(settings.sync && !settings.chat);
        let other = if mode == Auto { Edit } else { Auto };
        assert!(open(&dir, "demo", true, Some(other), true, None).is_err());
        if mode == Edit {
            let invalid = input(&["--resume", "demo", "--publish", "always"])?;
            assert!(validate(&invalid, Some(&saved), 0, "demo").is_err());
        }
        assert_eq!(fs::read(dir.join("state.json"))?, bytes);
    }
    Ok(())
}

#[test]
fn new_checkpoints_take_mode_policy_and_sandbox_from_startup() -> Result<()> {
    use WorkingMode::{Auto, Edit};
    let model = || crate::api::Model {
        slug: "demo".into(),
        window: None,
        budget: Some(200_000),
    };
    let tmp = tempfile::tempdir()?;
    let (project, account) = (tmp.path().join("project"), tmp.path().join("account"));
    fs::create_dir(&project)?;
    fs::create_dir(&account)?;
    let limits = input(&["Edit note.txt"])?.limits;
    let isolated = Session::new("demo".into(), None, ["x".into()].into())?
        .agent
        .base;
    for (mode, policy, sync, version) in [
        (Edit, Policy::Ask, true, 3),
        (Auto, Policy::Verified, true, 2),
        (Auto, Policy::Always, true, 1),
        (Edit, Policy::Ask, false, 3),
        (Auto, Policy::Always, false, 1),
    ] {
        let workspace = sync
            .then(|| Workspace::bind(&project, &account))
            .transpose()?;
        let queue = ["Edit note.txt".into()].into();
        let state = Session::start(model(), None, queue, &limits, workspace, mode, policy)?;
        let case = format!("{mode:?} {policy:?} sync={sync}");
        assert_eq!(state.version, version, "{case}");
        assert_eq!(state.mode, mode, "{case}");
        assert_eq!(
            state.agent.budget,
            Some(limits.budget(Some(200_000))),
            "{case}"
        );
        assert!(state.plan.is_some() && state.structured.is_some(), "{case}");
        // Providers may drop a namespace description, so the sandbox facts must
        // be in the instructions, once.
        let base = &state.agent.base;
        let instructions = base["instructions"].as_str().context("instructions")?;
        for fact in ["Offline Debian", "8 MiB", "No network or new packages"] {
            assert_eq!(base.to_string().matches(fact).count(), 1, "{case}: {fact}");
            assert!(instructions.contains(fact), "{case}: {fact}");
        }
        if sync {
            assert_eq!(state.policy, policy, "{case}");
            assert!(state.review.is_none(), "{case}");
            assert!(
                instructions.contains("/work is a filtered project copy")
                    && instructions.contains("No deletes, renames, dotfiles or secrets"),
                "{case}"
            );
        } else {
            // An isolated checkpoint keeps the default policy it never uses.
            assert_eq!(state.policy, Policy::Always, "{case}");
            assert_eq!(base["instructions"], isolated["instructions"], "{case}");
        }
    }
    Ok(())
}
