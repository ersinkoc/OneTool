use super::*;

#[test]
fn storage_report_labels_partial_results_and_allows_direct_lookup() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    for i in 0..=MAX_ROWS {
        let dir = tmp.path().join(format!("session-s{i:03}"));
        fs::create_dir(&dir)?;
        fs::write(dir.join("state.json"), b"abc")?;
    }
    let mut list = Vec::new();
    report(tmp.path(), "", &mut list)?;
    let list = String::from_utf8(list)?;
    assert!(list.contains("Partial report") && !list.contains("s100  |"));
    assert!(list.contains("Shown: 300 B"));
    let mut detail = Vec::new();
    report(tmp.path(), "s100", &mut detail)?;
    let detail = String::from_utf8(detail)?;
    assert!(detail.contains("s100  |  3 B") && !detail.contains("Partial report"));
    Ok(())
}

#[test]
fn storage_report_rejects_noncanonical_artifacts_and_limits_counts() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("session-ok");
    fs::create_dir(&dir)?;
    fs::write(dir.join("state.json"), b"x")?;
    for name in [
        "history-01.json",
        "history-+3.json",
        "before-18446744073709551616.json",
    ] {
        fs::write(dir.join(name), b"ignored")?;
    }
    fs::create_dir(dir.join("before-4.json"))?;
    let mut budget = 1;
    let Some(usage) = measure(&dir, &mut budget)? else {
        anyhow::bail!("missing session")
    };
    assert!(usage.partial && budget == 0);
    let mut out = Vec::new();
    report(tmp.path(), "ok", &mut out)?;
    let text = String::from_utf8(out)?;
    assert!(text.contains("ok  |  1 B (partial)"));
    assert!(text.contains("Cleanup preview: 0 B"));
    for name in ["../ok", "ok/other", "ok\nother", "ok other", "Δ"] {
        assert!(report(tmp.path(), name, &mut Vec::new()).is_err());
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn storage_report_skips_symlinked_sessions_checkpoints_and_archives() -> Result<()> {
    use std::os::unix::fs::symlink;
    let outside = tempfile::tempdir()?;
    let state = outside.path().join("state.json");
    fs::write(&state, b"private")?;
    let tmp = tempfile::tempdir()?;
    symlink(outside.path(), tmp.path().join("session-linked"))?;
    let alias = tmp.path().join("session-alias");
    fs::create_dir(&alias)?;
    symlink(&state, alias.join("state.json"))?;
    let local = tmp.path().join("session-local");
    fs::create_dir(&local)?;
    fs::write(local.join("state.json"), b"x")?;
    symlink(&state, local.join("history-1.json"))?;
    for name in ["", "local", "linked", "alias"] {
        let mut out = Vec::new();
        report(tmp.path(), name, &mut out)?;
        let expected = if name.is_empty() || name == "local" {
            1
        } else {
            0
        };
        assert!(String::from_utf8(out)?.contains(&format!("Shown: {expected} B")));
    }
    Ok(())
}
