use super::*;

#[tokio::test]
async fn project_memory_caps_and_quotes_recall_without_sending_provenance() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let text = "Ω\\\"".repeat(125);
    let mut commands = String::new();
    for i in 0..33 {
        commands.push_str(&format!("/memory set k{i:02} {text}\n"));
    }
    commands.push_str(&format!(
        "/memory set k00 {}\n/memory set ../bad no\n/memory verify k00\n/exit\n",
        "x".repeat(513)
    ));
    let saved = invoke(
        root,
        &["--name", "private_source", "-i", "Explain"],
        &commands,
        &[answer("one")],
        true,
    )
    .await?;
    for message in [
        "memory full",
        "1-512 bytes",
        "Usage: /memory",
        "notes cannot be executed",
    ] {
        assert!(
            saved.stderr.contains(message),
            "{message}: {}",
            saved.stderr
        );
    }
    let seen = invoke(
        root,
        &[
            "--name",
            "second",
            "--context-kib",
            "64",
            "--memory",
            "Explain",
        ],
        "",
        &[answer("two")],
        true,
    )
    .await?;
    let request = &seen.requests[0];
    let row = &request["input"][0];
    assert_eq!(row["role"], "assistant");
    assert!(
        row["content"]
            .as_str()
            .context("missing notes")?
            .contains(&format!("k00: {}\n", json!(text)))
    );
    assert!(serde_json::to_vec(row)?.len() < 4096);
    assert!(serde_json::to_vec(request)?.len() <= 65536);
    assert!(!request.to_string().contains("private_source"));
    Ok(())
}

#[tokio::test]
async fn project_memory_protects_locked_linked_and_invalid_records() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    invoke(
        root,
        &["--name", "one", "-i", "Explain"],
        "/memory set guide keep\n/exit\n",
        &[answer("ok")],
        true,
    )
    .await?;
    let dir = root.join(".onetool/sessions");
    let file = fs::read_dir(&dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|s| s.starts_with("memory-") && s.ends_with(".json"))
        })
        .context("missing project memory")?;
    let bytes = fs::read(&file)?;
    let owner = crate::locking::open(&file.with_extension("lock"))?;
    owner.try_lock()?;
    let args = ["--resume", "one"];
    let busy = invoke(root, &args, "/memory clear\n/exit\n", &[], true).await?;
    assert!(!busy.stderr.contains("Updated local project memory"));
    assert_eq!(fs::read(&file)?, bytes);
    drop(owner);
    for (field, invalid) in [
        ("version", json!(2)),
        ("project", json!("other")),
        (
            "entries",
            json!({"guide":{"session":"one","task":1,"snapshot":"!".repeat(44),"value":{"Note":"keep"}}}),
        ),
    ] {
        let mut bad: Value = serde_json::from_slice(&bytes)?;
        bad[field] = invalid;
        let data = serde_json::to_vec(&bad)?;
        fs::write(&file, &data)?;
        let view = invoke(
            root,
            &args,
            "/memory show\n/memory clear\n/exit\n",
            &[],
            true,
        )
        .await?;
        assert!(!view.stderr.contains("note: keep"), "{field}");
        assert_eq!(fs::read(&file)?, data);
    }
    fs::write(&file, &bytes)?;
    fs::hard_link(&file, root.join("copy"))?;
    let linked = invoke(
        root,
        &args,
        "/memory show\n/memory clear\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(!linked.stderr.contains("note: keep"));
    assert_eq!(fs::read(file)?, bytes);
    Ok(())
}

#[tokio::test]
async fn project_memory_is_explicit_local_and_shared_only_when_fresh() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let file = root.join("project Ω/code.txt");
    fs::write(&file, "first")?;
    let first = invoke(
        root,
        &["--name", "one", "-i", "Explain"],
        "/memory set style Private Ω note\n/memory show\n/exit\n",
        &[answer("one")],
        true,
    )
    .await?;
    assert!(
        first.stderr.contains("style [current]") && first.stderr.contains("user one#1"),
        "{}",
        first.stderr
    );
    assert_eq!(first.stdout, "one\n");
    let state = root.join(".onetool/sessions/session-one/state.json");
    let before = fs::read(&state)?;
    assert!(!String::from_utf8_lossy(&before).contains("Private Ω note"));
    let off = invoke(
        root,
        &["--name", "two", "Explain"],
        "",
        &[answer("two")],
        true,
    )
    .await?;
    assert!(!off.requests[0].to_string().contains("Private Ω note"));
    let on = invoke(
        root,
        &["--resume", "two", "--memory", "Explain"],
        "",
        &[answer("three")],
        true,
    )
    .await?;
    assert!(
        on.requests[0]["input"]
            .to_string()
            .contains("Private Ω note")
    );
    assert!(
        !on.requests[0]["instructions"]
            .to_string()
            .contains("Private Ω note")
    );
    assert!(
        !fs::read_to_string(root.join(".onetool/sessions/session-two/state.json"))?
            .contains("Private Ω note")
    );
    fs::write(file, "second")?;
    let stale = invoke(
        root,
        &["--resume", "one"],
        "/memory show\n/memory refresh style\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(
        stale.stderr.contains("style [stale]") && stale.stderr.contains("project differs"),
        "{}",
        stale.stderr
    );
    assert_eq!(fs::read(state)?, before);
    let update = invoke(root, &["--name", "three", "--memory", "-i", "Explain"],
        "/memory refresh style\n/memory show\n/memory set style New note\nExplain again\n/memory forget style\n/memory show\n/exit\n",
        &[answer("four"),answer("five")], true).await?;
    assert!(!update.requests[0].to_string().contains("Private Ω note"));
    assert!(
        update.stderr.contains("style [current]") && update.stderr.contains("No project memories")
    );
    assert!(update.requests[1].to_string().contains("New note"));
    let forgotten = invoke(
        root,
        &["--resume", "three", "--memory", "Explain"],
        "",
        &[answer("six")],
        true,
    )
    .await?;
    assert!(!forgotten.requests[0].to_string().contains("New note"));
    Ok(())
}

#[tokio::test]
async fn project_memory_isolates_identical_trees_and_isolated_sessions() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    invoke(
        root,
        &["--name", "first", "-i", "Explain"],
        "/memory set name private-value\n/exit\n",
        &[answer("ok")],
        true,
    )
    .await?;
    let isolated = invoke(
        root,
        &["--name", "blank", "--isolated", "-i", "Explain"],
        "/memory show\n/exit\n",
        &[answer("ok")],
        true,
    )
    .await?;
    assert!(
        isolated.stderr.contains("synchronized session")
            && !isolated.stderr.contains("private-value")
    );
    // Same local account, same project contents, distinct canonical roots.
    let original = root.join("project Ω");
    let child = root.join("other");
    fs::create_dir(&child)?;
    fs::create_dir(child.join("project Ω"))?;
    fs::rename(root.join(".onetool"), child.join(".onetool"))?;
    let other = invoke(
        &child,
        &["--name", "other", "--memory", "-i", "Explain"],
        "/memory show\n/memory clear\n/exit\n",
        &[answer("ok")],
        true,
    )
    .await?;
    assert!(
        other.stderr.contains("No project memories") && !other.stderr.contains("private-value")
    );
    assert!(!other.requests[0].to_string().contains("private-value"));
    fs::rename(child.join(".onetool"), root.join(".onetool"))?;
    let original_view = invoke(
        root,
        &["--resume", "first"],
        "/memory show\n/memory clear\n/memory show\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(
        original_view.stderr.contains("private-value")
            && original_view.stderr.contains("No project memories")
    );
    assert!(fs::read_dir(original)?.next().is_none());
    Ok(())
}

#[tokio::test]
async fn project_memory_revalidates_commands_before_manual_verification() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let test = root.join("project Ω/test_case.py");
    fs::write(
        &test,
        "import unittest\nclass Case(unittest.TestCase):\n def test_valid(self): pass\n",
    )?;
    let first = invoke(root, &["--name", "checks", "-i", "Explain"],
        "/memory command bad unittest; echo no\n/memory command unit unittest\n/memory show\n/exit\n", &[answer("ok")], true).await?;
    assert!(
        first.stderr.contains("unknown suite") && first.stderr.contains("unit [current]"),
        "{}",
        first.stderr
    );
    let path = root.join(".onetool/sessions/session-checks/state.json");
    let saved = fs::read(&path)?;
    assert!(serde_json::from_slice::<Value>(&saved)?["plan"]["manual"].is_null());
    let check = invoke(
        root,
        &["--resume", "checks"],
        "/memory verify unit\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(check.stderr.contains("VERIFY") && check.stdout.is_empty());
    let after = fs::read(&path)?;
    let plan = &serde_json::from_slice::<Value>(&after)?["plan"];
    assert_eq!(
        plan["manual"]["report"]["command"],
        "python3 -B -m unittest discover"
    );
    assert_eq!(plan["manual"]["outcome"], "passed");
    fs::rename(test, root.join("project Ω/other.py"))?;
    let stale = invoke(
        root,
        &["--resume", "checks"],
        "/memory verify unit\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(stale.stderr.contains("project differs"));
    assert_eq!(fs::read(&path)?, after);
    let next = invoke(
        root,
        &["--resume", "checks", "--memory", "-i", "Explain again"],
        "/memory refresh unit\n/memory verify unit\n/exit\n",
        &[answer("ok")],
        true,
    )
    .await?;
    assert!(
        next.stderr.contains("suite not selected") && next.stderr.contains("stale memory"),
        "{}",
        next.stderr
    );
    assert!(
        !next.requests[0]
            .to_string()
            .contains("python3 -B -m unittest discover")
    );
    Ok(())
}
