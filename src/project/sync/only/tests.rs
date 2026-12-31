use super::*;
use crate::project::{
    Project,
    sync::{TooLarge, Workspace},
};

fn only(paths: &[&str]) -> Result<Only> {
    Only::parse(&paths.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>())
}

/// `services/api`, a similar name beside it, shared code and private files.
fn fixture() -> Result<(tempfile::TempDir, Workspace)> {
    let tmp = tempfile::tempdir()?;
    let (root, account) = (tmp.path().join("project"), tmp.path().join("account"));
    fs::create_dir(&account)?;
    for (path, text) in [
        ("services/api/main.py", "api"),
        ("services/api/private/a.txt", "private"),
        ("services/api/.env", "hidden"),
        ("services/api-old/main.py", "old"),
        ("services/README.md", "readme"),
        ("libs/core.py", "core"),
        ("pyproject.toml", "x"),
    ] {
        let path = root.join(path);
        fs::create_dir_all(path.parent().context("parent")?)?;
        fs::write(path, text)?;
    }
    fs::write(root.join(".onetoolignore"), "/services/api/private/\n")?;
    let workspace = Workspace::bind(&root, &account)?;
    Ok((tmp, workspace))
}

fn paths(project: &Project) -> Vec<&str> {
    project.tool_paths()
}

#[test]
fn arguments_are_normalized_or_refused() -> Result<()> {
    assert_eq!(only(&["libs/", "./libs", "a/b"])?.0, ["a/b", "libs"]);
    assert!(only(&["."])?.is_empty() && only(&["./"])?.is_empty());
    for bad in ["", "/", "/abs", "..", "../x", "a/../b", "a//b", "a/./b"] {
        assert!(only(&[bad]).is_err(), "{bad:?}");
    }
    assert!(only(&[".", "libs"]).is_err());
    assert!(only(&["x"; PATHS + 1]).is_err());
    let long = "x".repeat(1000);
    let long = long.as_str();
    assert!(only(&[long; 4]).is_ok() && only(&[long; 5]).is_err());
    #[cfg(windows)]
    {
        assert_eq!(only(&["services\\api\\"])?.0, ["services/api"]);
        assert!(only(&["C:\\project\\libs"]).is_err() && only(&["C:libs"]).is_err());
    }
    Ok(())
}

#[test]
fn a_command_edits_one_path_and_never_widens_by_accident() -> Result<()> {
    let both = only(&["libs", "my docs"])?;
    assert_eq!(both.edit("web app/")?.0, ["web app"]);
    assert_eq!(both.edit("+  web app")?.0, ["libs", "my docs", "web app"]);
    assert_eq!(both.edit("+ libs")?, both);
    assert_eq!(both.edit("- my docs")?.0, ["libs"]);
    assert_eq!(both.edit("./+ x")?.0, ["+ x"]);
    assert!(both.edit(".")?.is_empty());
    for bad in ["+ .", "- .", "- web", "- lib", "+ ../x", ".."] {
        assert!(both.edit(bad).is_err(), "{bad:?}");
    }
    // Empty means everything, so the last path cannot be removed.
    assert!(only(&["libs"])?.edit("- libs").is_err());
    let all = Only::default();
    assert!(all.edit("+ libs").is_err() && all.edit("- libs").is_err());
    assert_eq!(all.edit("libs")?.0, ["libs"]);
    Ok(())
}

#[test]
fn selection_narrows_the_import_and_keeps_the_root_rules() -> Result<()> {
    let (_tmp, mut workspace) = fixture()?;
    workspace.select(only(&["services/api", "pyproject.toml"])?)?;
    let mut project = Project::default();
    workspace.begin(&mut project)?;
    assert_eq!(paths(&project), ["pyproject.toml", "services/api/main.py"]);
    // New sandbox files follow the same selection and the same ignore rules.
    let new = |p: &str| p.to_owned();
    let selected = workspace.select_paths(vec![
        new("services/api/new.py"),
        new("services/api/private/b.txt"),
        new("services/api-old/new.py"),
        new("libs/core.py"),
        new("new.py"),
    ])?;
    assert_eq!(
        selected.into_iter().collect::<Vec<_>>(),
        ["services/api/new.py"]
    );
    // The last check before writing does not trust the snapshot either.
    let mut outside: serde_json::Value = serde_json::to_value(&project)?;
    outside["libs/new.py"] = serde_json::json!(["eA==", false]);
    let error = workspace
        .prepare(&serde_json::from_value(outside)?)
        .err()
        .context("wrote outside the selection")?;
    assert!(error.to_string().contains("outside --only"), "{error}");
    Ok(())
}

#[test]
fn unusable_paths_are_refused_with_a_reason() -> Result<()> {
    let (tmp, mut workspace) = fixture()?;
    for (path, reason) in [
        ("missing", "does not exist"),
        ("services/Api", "did you mean \"api\"?"),
        ("services/api/private", "excluded"),
        ("services/api/.env", "excluded"),
        ("pyproject.toml/x", "not a file or directory"),
    ] {
        let error = workspace.select(only(&[path])?).err().context(path)?;
        assert!(format!("{error:#}").contains(reason), "{error:#}");
        assert!(workspace.only().is_empty());
    }
    // A selected directory that goes away later must not read as empty.
    workspace.select(only(&["libs"])?)?;
    assert_eq!(paths(&workspace.current()?), ["libs/core.py"]);
    fs::remove_dir_all(tmp.path().join("project/libs"))?;
    assert!(workspace.current().is_err());
    Ok(())
}

#[test]
fn a_part_of_an_oversized_project_fits() -> Result<()> {
    let (tmp, mut workspace) = fixture()?;
    let root = tmp.path().join("project");
    for name in ["big", "libs/big"] {
        fs::File::create(root.join(name))?.set_len(9 << 20)?;
    }
    assert!(workspace.current().is_err_and(|e| e.is::<TooLarge>()));
    workspace.select(only(&["services/api"])?)?;
    assert_eq!(paths(&workspace.current()?), ["services/api/main.py"]);
    workspace.select(only(&["libs", "services"])?)?;
    let text = workspace.current().err().context("fits")?.to_string();
    assert!(text.contains("the selected part is too large"), "{text}");
    assert!(
        text.contains("\"libs/big\"") && !text.contains("\"big\""),
        "{text}"
    );
    Ok(())
}

#[test]
fn left_out_packages_are_named_only_if_they_complete_a_suite() -> Result<()> {
    let (tmp, mut workspace) = fixture()?;
    let root = tmp.path().join("project");
    let mut missing = |selection: &[&str]| -> Result<Vec<String>> {
        workspace.select(only(selection)?)?;
        let project = workspace.current()?;
        assert!(
            project
                .tool_paths()
                .iter()
                .all(|p| only(selection).unwrap().covers(p))
        );
        Ok(workspace.only().missing_packages(&root, &project))
    };
    fs::write(root.join("services/api/__init__.py"), "")?;
    fs::write(root.join("services/api/test_api.py"), "")?;
    // Not a package on the host: nothing to suggest.
    assert!(missing(&["services/api"])?.is_empty());
    fs::write(root.join("services/__init__.py"), "")?;
    let parent = "services/__init__.py";
    assert_eq!(missing(&["services/api"])?, [parent]);
    let file = ["services/api/test_api.py"];
    assert_eq!(missing(&file)?, [parent, "services/api/__init__.py"]);
    // Already selected, no tests, or another suite.
    assert!(missing(&["services/api", parent])?.is_empty());
    assert!(missing(&["services"])?.is_empty() && missing(&["."])?.is_empty());
    assert!(missing(&["services/api-old"])?.is_empty());
    fs::write(root.join("test_root.py"), "")?;
    assert!(missing(&["services/api", "test_root.py"])?.is_empty());
    // Private files are never named.
    fs::write(root.join(".onetoolignore"), "/services/__init__.py\n")?;
    assert!(missing(&["services/api"])?.is_empty());
    Ok(())
}
