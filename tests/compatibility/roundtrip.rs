//! Compiled only by tests/compatibility.ps1, inside its two temporary crates.
use super::*;

const ROOT: &str = "../case";
const CASES: [(&str, u8, &[&str]); 3] = [
    ("auto", 1, &["--mode", "auto"]),
    ("guarded", 2, &["--mode", "auto", "--publish", "never"]),
    ("edit", 3, &["--mode", "edit"]),
];
// Seeded only by releases that know sessions with a selection.
const SELECTED: (&str, u8, &[&str]) = ("selected", 5, &["--mode", "edit", "--only", "note.txt"]);

/// Whether the crate under test knows checkpoint version 5, added in v0.8.1.
fn knows_selection() -> bool {
    let part = |text: &str| text.parse::<u32>().expect("package version");
    (
        part(env!("CARGO_PKG_VERSION_MAJOR")),
        part(env!("CARGO_PKG_VERSION_MINOR")),
        part(env!("CARGO_PKG_VERSION_PATCH")),
    ) >= (0, 8, 1)
}

fn state(name: &str) -> std::path::PathBuf {
    Path::new(ROOT).join(format!(".onetool/sessions/session-{name}/state.json"))
}

#[tokio::test]
async fn seed() -> Result<()> {
    let tmp = fixture()?;
    let root = Path::new(ROOT);
    fs::create_dir(root)?;
    fs::create_dir(root.join(".onetool"))?;
    fs::copy(
        tmp.path().join(".onetool/session.json"),
        root.join(".onetool/session.json"),
    )?;
    fs::create_dir(root.join("project Ω"))?;
    fs::write(root.join("project Ω/note.txt"), "original\n")?;
    let root = root.canonicalize()?;
    let selected = knows_selection().then_some(SELECTED);
    for (name, version, flags) in CASES.into_iter().chain(selected) {
        let mut args = vec!["--name", name, "--json"];
        args.extend_from_slice(flags);
        args.push("Describe note.txt");
        let first = invoke(&root, &args, "", &[answer("original answer")], true).await?;
        let saved: Value = serde_json::from_slice(&fs::read(state(name))?)?;
        assert_eq!(saved["version"], version);
        fs::write(root.join(format!("{name}.json")), first.stdout)?;
    }
    Ok(())
}

async fn original_result(root: &Path, name: &str) -> Result<()> {
    let args = ["--resume", name, "--export-result", "json"];
    let run = invoke(root, &args, "", &[], true).await?;
    let live: Value = serde_json::from_str(&run.stdout)?;
    let original: Value = serde_json::from_slice(&fs::read(root.join(format!("{name}.json")))?)?;
    for key in [
        "version",
        "session",
        "task",
        "answer",
        "snapshot",
        "publication",
    ] {
        assert_eq!(live.get(key).context("missing field")?, &original[key]);
    }
    assert_eq!(live["task"], 1);
    assert_eq!(live["answer"], "original answer");
    Ok(())
}

#[tokio::test]
async fn upgrade() -> Result<()> {
    let root = Path::new(ROOT).canonicalize()?;
    // The release decides whether this session exists, not the checkout.
    let selected = state(SELECTED.0).exists().then_some(SELECTED);
    for (name, _, _) in CASES.into_iter().chain(selected) {
        let file = state(name);
        let before = fs::read(&file)?;
        original_result(&root, name).await?;
        assert_eq!(fs::read(&file)?, before);
        let saved: Value = serde_json::from_slice(&before)?;
        let args = ["--resume", name, "--json", "Describe note.txt again"];
        let resumed = invoke(&root, &args, "", &[answer("next answer")], true).await?;
        let result: Value = serde_json::from_str(&resumed.stdout)?;
        assert_eq!(result["task"], 2);
        assert_eq!(result["answer"], "next answer");
        assert_eq!(result["session"], name);
        let request = resumed.requests.first().context("missing model request")?;
        assert_eq!(request["tools"], saved["agent"]["base"]["tools"]);
        let after: Value = serde_json::from_slice(&fs::read(&file)?)?;
        for key in ["version", "mode", "policy", "project"] {
            assert_eq!(after[key], saved[key], "{name}: {key}");
        }
        assert_eq!(after["workspace"]["only"], saved["workspace"]["only"]);
        assert_eq!(saved["workspace"]["only"].is_null(), name != SELECTED.0);
        let mut unknown = after;
        unknown["version"] = json!(255);
        let bytes = serde_json::to_vec(&unknown)?;
        fs::write(&file, &bytes)?;
        let rejected = invoke(&root, &args, "", &[], false).await?;
        assert_eq!(rejected.code, 1);
        assert!(rejected.stderr.contains("unsupported checkpoint version"));
        assert!(rejected.stdout.is_empty());
        assert_eq!(fs::read(&file)?, bytes);
        assert_eq!(fs::read(root.join("project Ω/note.txt"))?, b"original\n");
    }
    // For `rollback`: releases before v0.8.1 must refuse a session with a selection.
    let args = ["--name", "part", "--only", "note.txt", "--json", "Describe"];
    invoke(&root, &args, "", &[answer("part answer")], true).await?;
    let saved: Value = serde_json::from_slice(&fs::read(state("part"))?)?;
    assert_eq!(saved["version"], 5);
    Ok(())
}

#[tokio::test]
async fn rollback() -> Result<()> {
    let root = Path::new(ROOT).canonicalize()?;
    let selected = knows_selection().then_some(SELECTED);
    for (name, _, _) in CASES.into_iter().chain(selected) {
        let backup = fs::read(format!("../backup/session-{name}/state.json"))?;
        let upgraded = fs::read(format!("../upgraded/session-{name}/state.json"))?;
        assert_ne!(upgraded, backup);
        original_result(&root, name).await?;
        assert_eq!(fs::read(state(name))?, backup);
    }
    let part = fs::read("../upgraded/session-part/state.json")?;
    let file = state("part");
    fs::create_dir(file.parent().context("session directory")?)?;
    fs::write(&file, &part)?;
    let args = ["--resume", "part", "--json", "Describe again"];
    if knows_selection() {
        let resumed = invoke(&root, &args, "", &[answer("release answer")], true).await?;
        let result: Value = serde_json::from_str(&resumed.stdout)?;
        assert_eq!(result["task"], 2);
        assert_eq!(result["answer"], "release answer");
        let before: Value = serde_json::from_slice(&part)?;
        let after: Value = serde_json::from_slice(&fs::read(&file)?)?;
        for key in ["version", "mode", "policy", "project"] {
            assert_eq!(after[key], before[key], "part: {key}");
        }
        assert_eq!(after["workspace"]["only"], before["workspace"]["only"]);
        assert!(!after["workspace"]["only"].is_null());
        return Ok(());
    }
    let rejected = invoke(&root, &args, "", &[], false).await?;
    assert_eq!(rejected.code, 1);
    assert!(
        rejected.stderr.contains("unsupported checkpoint version"),
        "{}",
        rejected.stderr
    );
    assert_eq!(fs::read(&file)?, part);
    Ok(())
}
