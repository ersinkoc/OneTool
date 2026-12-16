use super::*;

fn output<'a>(request: &'a Value, id: &str) -> Result<&'a str> {
    request["input"]
        .as_array()
        .context("missing input")?
        .iter()
        .find(|v| v["type"] == "function_call_output" && v["call_id"] == id)
        .and_then(|v| v["output"].as_str())
        .context("missing read result")
}

#[tokio::test]
async fn read_references_refresh_after_resume_patch_bash_and_import() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let name = "not Ω.txt";
    let host = root.join("project Ω").join(name);
    let line = "ö".repeat(2000);
    fs::write(&host, format!("{line}\nold\n"))?;
    let read = |id| {
        file_call(
            id,
            "read_file",
            json!({"path":name,"start_line":1,"end_line":1}),
        )
    };
    let start = invoke(
        root,
        &[
            "--name",
            "reads",
            "--mode",
            "auto",
            "--turns",
            "2",
            "Edit the second line",
        ],
        "",
        &[read("first"), read("again")],
        false,
    )
    .await?;
    assert_eq!(start.requests.len(), 2);
    let path = root.join(".onetool/sessions/session-reads/state.json");
    let saved = fs::read(&path)?;
    let state: Value = serde_json::from_slice(&saved)?;
    let original = format!("1: {line}");
    assert_eq!(state["agent"]["turns"][0][1]["output"], original);
    let repeated = state["agent"]["turns"][1][1]["output"]
        .as_str()
        .context("second read")?;
    assert!(repeated.starts_with(&original) && repeated.contains("repeated results"));
    let next = invoke(
        root,
        &["--resume", "reads"],
        "",
        &[
            file_call(
                "patch",
                "apply_patch",
                json!({"path":name,"old_text":"old","new_text":"patched"}),
            ),
            read("patched"),
            bash("write", "echo extra >> 'not Ω.txt'"),
            read("appended"),
            answer("done"),
        ],
        true,
    )
    .await?;
    assert_eq!(next.requests.len(), 5);
    let wire = &next.requests[0];
    let mut baseline = wire.clone();
    let last = baseline["input"]
        .as_array_mut()
        .and_then(|a| a.last_mut())
        .context("last result")?;
    assert_eq!(last["call_id"], "again");
    last["output"] = json!(repeated);
    let before = serde_json::to_vec(&baseline)?.len();
    let after = serde_json::to_vec(wire)?.len();
    eprintln!("READ_WIRE before={before} after={after}");
    assert!(after + 3900 < before);
    assert_eq!(output(wire, "first")?, original);
    let reference = output(wire, "again")?;
    assert!(reference.contains("first") && reference.contains("repeated results"));
    assert_eq!(output(&next.requests[2], "patched")?, original);
    assert_eq!(output(&next.requests[4], "appended")?, original);
    assert_eq!(
        fs::read_to_string(&host)?,
        format!("{line}\npatched\nextra\n")
    );
    fs::write(&host, format!("{line}\nimported\n"))?;
    let imported = invoke(
        root,
        &["--resume", "reads", "Read-only: inspect note"],
        "",
        &[read("imported"), answer("seen")],
        true,
    )
    .await?;
    assert_eq!(output(&imported.requests[1], "imported")?, original);
    Ok(())
}
