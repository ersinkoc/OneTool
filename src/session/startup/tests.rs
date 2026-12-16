use super::*;
use clap::Parser;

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
