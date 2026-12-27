use super::*;
use crate::project::sync::Workspace;
use anyhow::ensure;

fn many(dir: &Path, files: usize) -> Result<()> {
    fs::create_dir_all(dir)?;
    for i in 0..files {
        fs::write(dir.join(format!("f{i}.py")), "x")?;
    }
    Ok(())
}

fn workspace(tmp: &Path) -> Result<(std::path::PathBuf, std::path::PathBuf)> {
    let (root, account) = (tmp.join("project"), tmp.join("account"));
    fs::create_dir(&root)?;
    fs::create_dir(&account)?;
    Ok((root, account))
}

fn refusal(root: &Path, account: &Path) -> Result<String> {
    let error = Workspace::preview(root, account)
        .err()
        .context("oversized project accepted")?;
    ensure!(error.is::<TooLarge>(), "wrong error: {error}");
    Ok(error.to_string())
}

// The guide's recipe: name what the task needs, from the project root.
#[test]
fn large_project_names_its_directories_and_an_allowlist_fits() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (root, account) = workspace(tmp.path())?;
    many(&root.join("services/api"), 20)?;
    many(&root.join("services/web"), 2100)?;
    many(&root.join("services/jobs/queue"), 2050)?;
    many(&root.join("libs/core"), 3)?;
    many(&root.join("skipped"), 30)?;
    fs::write(root.join("pyproject.toml"), "x")?;
    fs::write(root.join(".gitignore"), "skipped/\n")?;
    let text = refusal(&root, &account)?;
    assert!(text.contains("4,174 eligible files"), "{text}");
    // Largest first, and each part of a directory below the whole.
    let at = |name: &str| {
        text.find(name)
            .with_context(|| format!("no {name}: {text}"))
    };
    assert!(at("\"services/\"")? < at("\"services/web/\"")?);
    assert!(at("\"services/web/\"")? < at("\"services/jobs/\"")?);
    // `queue/` holds all of `jobs/`, so it would only repeat that row.
    assert!(
        !text.contains("queue") && !text.contains("skipped"),
        "{text}"
    );

    fs::write(
        root.join(".onetoolignore"),
        "/*\n!/pyproject.toml\n!/libs/\n!/services/\n/services/*\n!/services/api/\n",
    )?;
    let (project, _) = Workspace::preview(&root, &account)?;
    let paths = project.tool_paths();
    assert_eq!(paths.len(), 24);
    assert!(paths.iter().all(|p| {
        *p == "pyproject.toml" || p.starts_with("libs/") || p.starts_with("services/api/")
    }));
    // New files outside the list are not eligible for sync either.
    let sync = Workspace::bind(&root, &account)?;
    let selected = sync.select_paths(vec!["services/web/new.py".into(), "libs/new.py".into()])?;
    assert_eq!(selected.into_iter().collect::<Vec<_>>(), ["libs/new.py"]);
    Ok(())
}

#[test]
fn large_file_is_named_without_being_read() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (root, account) = workspace(tmp.path())?;
    many(&root.join("src"), 2)?;
    fs::create_dir(root.join("data"))?;
    fs::File::create(root.join("data/dump.sql"))?.set_len(MAX_BYTES as u64 + 1)?;
    let text = refusal(&root, &account)?;
    // Rounded up: one byte over must not read as exactly the limit.
    assert!(text.contains("3 eligible files, 8.1 MiB"), "{text}");
    assert!(text.contains("\"data/dump.sql\""), "{text}");
    Ok(())
}

// Files excluded one by one still have to be looked at.
#[test]
fn skipped_entries_over_the_scan_limit_are_explained() {
    let size = |files, entries| Size {
        files,
        bytes: 10,
        entries,
    };
    let text = TooLarge {
        total: size(3, MAX_ENTRIES + 1),
        partial: true,
        part: false,
        rows: vec![("logs/\u{202e}\n*".into(), size(0, MAX_ENTRIES))],
    }
    .to_string();
    assert!(text.contains("At least 3 eligible files"), "{text}");
    assert!(text.contains("32,769 entries scanned"), "{text}");
    assert!(
        text.contains("32,768 entries  \"logs/\\u{202e}\\n*\""),
        "{text}"
    );
    // The link must lead to a heading in the guide.
    assert!(text.ends_with("docs/workspace.md#large-projects"), "{text}");
    let guide = include_str!("../../../../docs/workspace.md");
    assert!(guide.lines().any(|line| line == "## Large projects"));
    // Before the tree is counted, the limits alone still make sense.
    let plain = TooLarge::default().to_string();
    assert!(plain.contains("4,096 files and 8 MiB") && !plain.contains(" 0 "));
}
