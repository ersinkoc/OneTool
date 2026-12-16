use super::*;

#[tokio::test]
async fn structured_evidence_expires_on_edit_and_host_import_after_resume() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    fs::write(
        host.join("test_case.py"),
        "import unittest\nclass Case(unittest.TestCase):\n def test_valid(self): pass\n",
    )?;
    let path = root.join(".onetool/sessions/session-facts/state.json");
    let saved = || -> Result<Value> { Ok(serde_json::from_slice(&fs::read(&path)?)?) };
    let run = invoke(
        root,
        &[
            "--name",
            "facts",
            "--mode",
            "auto",
            "-i",
            "Edit note\nDecision: keep Unicode",
        ],
        "/verify echo private-check\n/exit\n",
        &[bash("create", "printf one > 'not Ω.txt'"), answer("ok")],
        true,
    )
    .await?;
    assert_eq!(run.stdout, "ok\n");
    let first = saved()?;
    let facts = &first["structured"];
    assert_eq!(facts["changed_paths"][0]["path"], "not Ω.txt");
    assert_eq!(facts["changed_paths"][0]["change"], "added");
    assert_eq!(
        facts["checks"][0]["snapshot"],
        first["plan"]["checks"][0]["snapshot"]
    );
    assert_eq!(facts["checks"][0]["source"], "required");
    assert_eq!(facts["checks"][0]["outcome"], "passed");
    assert_eq!(facts["checks"][1]["source"], "manual");
    assert!(!facts.to_string().contains("private-check"));
    let patch = file_call(
        "replace",
        "apply_patch",
        json!({"path":"not Ω.txt","old_text":"one","new_text":"two"}),
    );
    invoke(
        root,
        &["--resume", "facts", "--turns", "1", "Edit note again"],
        "",
        &[patch],
        false,
    )
    .await?;
    let paused = saved()?;
    assert_eq!(paused["structured"]["checks"], json!([]));
    assert_eq!(
        paused["structured"]["changed_paths"][0]["change"],
        "modified"
    );
    assert_ne!(paused["structured"]["snapshot"], facts["snapshot"]);
    invoke(root, &["--resume", "facts"], "", &[answer("done")], true).await?;
    let second = saved()?;
    assert_eq!(second["structured"]["checks"][0]["task"], 2);
    assert_eq!(
        second["structured"]["checks"][0]["snapshot"],
        second["structured"]["snapshot"]
    );
    let before = fs::read(&path)?;
    let local = invoke(root, &["--resume", "facts"], "/context\n/exit\n", &[], true).await?;
    assert!(local.stderr.contains("not Ω.txt") && local.stderr.contains("keep Unicode"));
    assert!(local.stderr.contains("required") && !local.stderr.contains("private-check"));
    assert!(local.requests.is_empty() && local.stdout.is_empty());
    assert_eq!(fs::read(&path)?, before);
    fs::write(host.join("not Ω.txt"), "editor")?;
    invoke(
        root,
        &["--resume", "facts", "Read-only: describe"],
        "",
        &[answer("ok")],
        true,
    )
    .await?;
    let imported = saved()?;
    assert_eq!(imported["structured"]["checks"], json!([]));
    assert_eq!(imported["structured"]["changed_paths"], json!([]));
    assert_eq!(imported["structured"]["decisions"], facts["decisions"]);
    Ok(())
}
