use super::*;

fn saved(root: &Path) -> Result<Value> {
    let path = root.join(".onetool/sessions/session-steps/state.json");
    Ok(serde_json::from_slice::<Value>(&fs::read(path)?)?["plan"].clone())
}

#[tokio::test]
async fn dependent_milestones_persist_attempts_and_resume_at_the_first_unmet() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let host = root.join("project Ω");
    let goal = "Edit: create a and b\nMilestone: first check: test -f a\nMilestone: second after first check: grep -q done b";
    let paused = invoke(
        root,
        &["--mode", "auto", "--name", "steps", "--turns", "2", goal],
        "",
        &[bash("a", "echo x > a"), bash("b", "echo wip > b")],
        false,
    )
    .await?;
    assert!(
        paused
            .stderr
            .contains("MILESTONE next milestone 1: first (0/2 met)")
            && paused.stderr.contains("milestone 2: second"),
        "{}",
        paused.stderr
    );
    // Only counts and a line index reach the instruction prefix.
    let instructions = paused.requests[1]["instructions"]
        .as_str()
        .unwrap_or_default();
    assert!(
        instructions.contains("Dependent milestones: 1/2 met; work on Milestone line 2 next.")
            && !instructions.contains("grep -q"),
        "{instructions}"
    );
    let plan = saved(root)?;
    for (i, outcome) in [(0, "passed"), (1, "failed")] {
        assert_eq!(plan["milestones"][i]["attempts"], 1, "{plan}");
        assert_eq!(plan["milestones"][i]["last"]["outcome"], outcome, "{plan}");
    }
    assert_eq!(plan["milestones"][1]["after"], json!(["first"]));

    // b changed after the last check, so resume rechecks from the first
    // unmet milestone, then repairs the failing one within the global budget.
    let done = invoke(
        root,
        &["--resume", "steps", "-i"],
        "/plan\n/exit\n",
        &[
            answer("Done too early"),
            bash("fix", "echo done > b"),
            answer("Finished"),
        ],
        true,
    )
    .await?;
    assert_eq!(done.stdout, "Finished\n");
    // The resume banner follows the recheck, and the first request already
    // points at the first unmet milestone.
    let resumed = done.requests[0]["instructions"]
        .as_str()
        .unwrap_or_default();
    assert!(
        resumed.contains("Dependent milestones: 1/2 met; work on Milestone line 2 next."),
        "{resumed}"
    );
    assert!(
        done.stderr
            .contains("MILESTONE next milestone 2: second (1/2 met)")
            && !done.stderr.contains("MILESTONE next milestone 1")
            && done.stderr.contains("REPAIR   1/2")
            && done.stderr.contains("Milestones: 2/2 met on this snapshot")
            && done
                .stderr
                .contains("[x] milestone 2: second after first | met | attempts 3"),
        "{}",
        done.stderr
    );
    assert!(done.requests[1].to_string().contains("milestone 2: second"));
    let plan = saved(root)?;
    assert_eq!(plan["repairs"], 1);
    for i in 0..2 {
        assert_eq!(plan["milestones"][i]["attempts"], 3, "{plan}");
        assert_eq!(plan["milestones"][i]["last"]["outcome"], "passed");
    }
    assert_eq!(fs::read_to_string(host.join("b"))?, "done\n");
    Ok(())
}

#[tokio::test]
async fn simple_edits_and_bad_milestones_keep_the_direct_path() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let run = invoke(
        root,
        &[
            "--mode",
            "auto",
            "--name",
            "steps",
            "Edit: create a\nMilestone: only check: test -f a",
        ],
        "",
        &[bash("a", "echo x > a"), answer("Done")],
        true,
    )
    .await?;
    assert_eq!(run.stdout, "Done\n");
    assert!(
        run.stderr.contains(
            "MILESTONE ignored: no milestone names a prerequisite with `after`; direct path"
        ) && !run.stderr.contains("milestone 1"),
        "{}",
        run.stderr
    );
    let plan = saved(root)?;
    assert!(plan.get("milestones").is_none(), "{plan}");
    assert_eq!(run.requests.len(), 2);
    for request in &run.requests {
        assert!(
            !request["instructions"]
                .as_str()
                .unwrap_or_default()
                .contains("Dependent milestones")
        );
    }
    Ok(())
}

#[tokio::test]
async fn an_edit_without_changes_still_meets_its_milestones() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let goal = "Edit: create a and b\nMilestone: first check: test -f a\nMilestone: second after first check: test -f b";
    let run = invoke(
        root,
        &["--mode", "auto", "--name", "steps", goal],
        "",
        &[
            answer("Nothing to do"),
            bash("ab", "touch a b"),
            answer("Done"),
        ],
        true,
    )
    .await?;
    assert_eq!(run.stdout, "Done\n");
    assert!(run.stderr.contains("REPAIR   1/2"), "{}", run.stderr);
    assert_eq!(run.requests.len(), 3);
    let plan = saved(root)?;
    assert_eq!(plan["milestones"][0]["attempts"], 2, "{plan}");
    assert_eq!(plan["milestones"][1]["attempts"], 1, "{plan}");
    Ok(())
}
