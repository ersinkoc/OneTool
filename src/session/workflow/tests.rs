use super::*;
use crate::session::activity;

#[test]
fn bilingual_routing_respects_the_request_not_its_punctuation() -> Result<()> {
    for (mode, english, turkish) in [
        (
            Mode::Bug,
            "Could you please fix this bug?",
            "Bu hatayı düzeltebilir misin?",
        ),
        (
            Mode::Feature,
            "Can you add CSV export?",
            "CSV desteği ekler misin?",
        ),
        (
            Mode::Verify,
            "Would you run the tests?",
            "Testleri çalıştırır mısın?",
        ),
        (Mode::Inspect, "Analyze the project", "Projeyi analiz et"),
        (Mode::Inspect, "Check a file", "Bir dosyayı incele"),
        (
            Mode::Inspect,
            "Create a plan to fix it",
            "Plan: hatayı düzelt",
        ),
        (
            Mode::Inspect,
            "Write an implementation plan",
            "Bir uygulama planı yaz",
        ),
        (
            Mode::Inspect,
            "Add a feature\nConstraints: no file changes",
            "Özellik ekle\nKısıt: dosyalara yazma",
        ),
        (Mode::Feature, "Add a test", "Test ekle"),
        (
            Mode::Inspect,
            "Proposed plan: fix this",
            "Plan taslağı: hatayı düzelt",
        ),
        (
            Mode::Inspect,
            "Fix this\nDon't make any changes",
            "Hatayı düzelt\nDosyalara yazma",
        ),
        (
            Mode::Inspect,
            "Check the project\nAdd tests",
            "Projeyi tara\nTest ekle",
        ),
        (Mode::Feature, "Implement the plan", "Planı uygula"),
        (
            Mode::Inspect,
            "Can you fix it without making changes?",
            "Dosyalara dokunmadan düzeltir misin?",
        ),
        (
            Mode::Inspect,
            "How can I fix this bug?",
            "Bu hatayı nasıl düzeltebilirim?",
        ),
        (
            Mode::Inspect,
            "Suggest a plan to add CSV export",
            "CSV eklemek için plan öner",
        ),
        (
            Mode::Inspect,
            "Review this proposed plan: fix the bug",
            "Önerilen plan: hatayı düzelt",
        ),
        (
            Mode::Inspect,
            "Edit: fix it, but don't change any files",
            "Edit: düzelt ama dosyalara dokunma",
        ),
        (
            Mode::Inspect,
            "Read-only: fix this bug",
            "SALT OKUNUR: hatayı düzelt",
        ),
        (
            Mode::Inspect,
            "Can you explain how to add a feature?",
            "Özellik eklemeyi açıklar mısın?",
        ),
        (Mode::Inspect, "Don't fix this yet", "Bu hatayı düzeltme"),
        (Mode::Inspect, "???", "..."),
        (
            Mode::Edit,
            "Edit: update the title",
            "Edit: başlığı güncelle",
        ),
    ] {
        for goal in [english, turkish] {
            let plan = Plan::new(goal, &Project::default());
            assert_eq!(plan.mode, mode, "{goal}");
            let saved = serde_json::to_vec(&plan)?;
            let restored: Plan = serde_json::from_slice(&saved)?;
            assert_eq!(restored.mode, mode);
            let bash = Step::Bash {
                id: "id".into(),
                command: "true".into(),
            };
            assert_eq!(restored.rejected(&bash).is_some(), mode == Mode::Inspect);
            assert_eq!(restored.disposable_bash(), mode == Mode::Verify);
            assert_eq!(
                restored.phase == Phase::Baseline,
                matches!(mode, Mode::Bug | Mode::Feature)
            );
        }
    }
    Ok(())
}

#[test]
fn verification_requires_each_suite_on_the_final_snapshot() {
    let mut plan = Plan::new("Run tests", &Project::default());
    plan.suites = vec![Suite::Cargo, Suite::Unittest];
    let pass = |name: &str| Evidence {
        snapshot: "current".into(),
        check: name.into(),
        outcome: Outcome::Passed,
        report: None,
        diagnostic: String::new(),
    };
    plan.manual = Some(pass("cargo build"));
    assert_eq!(plan.status("current"), "not run");
    plan.checks = vec![pass(Suite::Cargo.reason()), pass(Suite::Cargo.reason())];
    assert_eq!(plan.status("current"), "partial");
    plan.checks[1] = pass("cargo build");
    assert_eq!(plan.status("current"), "partial");
    plan.checks[1] = pass(Suite::Unittest.reason());
    assert_eq!(plan.status("current"), "passed");
    plan.checks[1].snapshot = "older".into();
    assert_eq!(plan.status("current"), "stale");
    plan.checks[1].snapshot = "current".into();
    plan.checks[1].outcome = Outcome::Assertion;
    assert_eq!(plan.status("current"), "failed");
    plan.checks[1].outcome = Outcome::Dependency;
    assert_eq!(plan.status("current"), "partial");
    plan.checks[0].outcome = Outcome::Skipped;
    assert_eq!(plan.status("current"), "unavailable");
    plan.checks[0].snapshot = "older".into();
    assert_eq!(plan.status("current"), "stale");
    plan.mode = Mode::Inspect;
    assert_eq!(plan.status("current"), "not required");
}

#[test]
fn publish_policy_demands_complete_current_suite_evidence() -> Result<()> {
    let project: Project =
        serde_json::from_value(json!({"Cargo.toml":["",false], "test_case.py":["",false]}))?;
    let mut plan = Plan::new("Edit project", &project);
    let pass = |suite: Suite| -> Result<Evidence> {
        Ok(serde_json::from_value(json!({
            "snapshot": "current", "check": suite.reason(), "outcome":"passed", "diagnostic":"",
            "report": {"scope":suite, "exit_code":0, "duration_ms":1,"complete":true, "truncated":false,
                "counts":{"passed":1,"failed":0,"skipped":0}}
        }))?)
    };
    let allowed = |p: &Plan| p.verified_for_publication(&project, "current");
    plan.manual = Some(pass(Suite::Unittest)?);
    assert!(!allowed(&plan));
    plan.checks.push(pass(Suite::Cargo)?);
    assert!(!allowed(&plan));
    plan.checks.push(pass(Suite::Cargo)?);
    assert!(!allowed(&plan));
    plan.checks[1] = pass(Suite::Unittest)?;
    assert!(allowed(&plan));
    assert!(!plan.verified_for_publication(&project, "different"));
    for (field, value) in [
        ("complete", json!(false)),
        ("truncated", json!(true)),
        ("counts", json!(null)),
        ("scope", json!(Suite::Cargo)),
        ("exit_code", json!(1)),
    ] {
        let mut check = serde_json::to_value(pass(Suite::Unittest)?)?;
        check["report"][field] = value;
        plan.checks[1] = serde_json::from_value(check)?;
        assert!(!allowed(&plan), "{field}");
    }
    plan.checks[1] = pass(Suite::Unittest)?;
    plan.checks[1].report = None;
    assert!(!allowed(&plan));
    Ok(())
}

#[test]
fn stale_pass_does_not_survive_content_or_mode_change() -> Result<()> {
    let before: Project = serde_json::from_value(json!({"x":["YQ==",false]}))?;
    let mut plan = Plan::new("Edit x", &before);
    for (data, mode) in [("Yg==", false), ("YQ==", true)] {
        let after: Project = serde_json::from_value(json!({"x":[data,mode]}))?;
        let pass = || -> Result<Evidence> {
            Ok(Evidence {
                snapshot: verify::digest(&before)?,
                check: "test".into(),
                outcome: Outcome::Passed,
                report: None,
                diagnostic: String::new(),
            })
        };
        plan.checks.push(pass()?);
        plan.manual = Some(pass()?);
        assert_ne!(verify::digest(&after)?, verify::digest(&before)?);
        plan.invalidate(&after);
        assert!(plan.checks.is_empty() && plan.manual.is_none());
    }
    Ok(())
}

#[tokio::test]
async fn cancelled_after_compaction_keeps_only_durable_task_state() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let goal = "Fix parser\nConstraints: no downloads\nAcceptance: parse UTF-8";
    let mut s = Session::new("demo".into(), None, [goal.into()].into())?;
    s.start_plan();
    let plan = s.plan.as_mut().context("missing plan")?;
    plan.invalidate(&s.project);
    plan.repairs = 1;
    plan.phase = Phase::Repair;
    s.agent.turns.push_back(vec![
        json!({"role":"assistant", "content":"x".repeat(80000)}),
    ]);
    s.save(dir)?;
    let limits = Limits {
        turns: None,
        command_seconds: 10,
        context_kib: Some(64),
        tool_details: activity::Details::Off,
        memory: false,
        agents_md: false,
        caps: Default::default(),
    };
    let mut shell = Shell::default();
    let mut out = Vec::new();
    let (ready, wait) = tokio::sync::oneshot::channel();
    let mut signal = Some(ready);
    let meter = s.metrics.clone();
    {
        let work = s.drain("demo", &mut out, dir, &mut shell, &limits, async |req| {
            if req.get("tools").is_none() {
                return Ok(crate::api::Completion { items:vec![json!({"role":"assistant","type":"message","content":[{"type":"output_text","text":"short"}]})], usage:serde_json::Value::Null });
            }
            meter.attempt(false);
            signal.take().context("duplicate model turn")?.send(()).map_err(|_|anyhow::anyhow!("no receiver"))?;
            std::future::pending().await
        });
        tokio::select! {
            done = work => anyhow::bail!("unexpected completion {done:?}"),
            ready = wait => ready?,
        }
    }
    let reloaded = Session::load(dir)?;
    assert_eq!(reloaded.compactions, 1);
    assert_eq!(serde_json::to_value(&reloaded)?["metrics"]["attempts"], 1);
    let plan = reloaded.plan.context("missing plan")?;
    assert_eq!(plan.goal, goal);
    assert_eq!(plan.phase, Phase::Repair);
    assert_eq!(plan.milestone, 1);
    assert!(
        plan.pause
            .as_deref()
            .is_some_and(|s| s.contains("cancelled"))
    );
    assert_eq!(plan.repairs, 1);
    Ok(())
}

#[test]
fn repair_budgets_survive_reload() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut s = Session::new("demo".into(), None, ["Fix parser".into()].into())?;
    s.start_plan();
    for (started, calls) in [(0, 0), (now(), REPAIR_CALLS), (u64::MAX, 0)] {
        let p = s.plan.as_mut().context("missing plan")?;
        p.repair_started = Some(started);
        p.repair_calls = calls;
        s.save(dir.path())?;
        assert!(Session::load(dir.path())?.repair_stop().is_some());
    }
    Ok(())
}

#[test]
fn repair_rounds_are_bounded_carry_no_log_text_and_load_when_absent() -> Result<()> {
    let mut plan = Plan::new("Fix parser", &Project::default());
    let saved = serde_json::to_value(&plan)?;
    assert!(saved.get("rounds").is_none());
    assert!(serde_json::from_value::<Plan>(saved)?.rounds.is_empty());

    Round::record(&mut plan.rounds, 0, 0, &[]);
    assert!(plan.rounds.is_empty());
    for repair in 0..=MAX_REPAIRS {
        // Verified twice, as after a pause: the later evidence stands.
        for snapshot in ["first", "again"] {
            let mut check = evidence(snapshot, Outcome::Assertion);
            check.diagnostic = "private log".into();
            Round::record(&mut plan.rounds, repair, repair, &[check]);
        }
    }
    let text = serde_json::to_string(&plan)?;
    assert!(!text.contains("private log") && !text.contains("first"));
    let restored: Plan = serde_json::from_str(&text)?;
    let seen: Vec<_> = restored
        .rounds
        .iter()
        .map(|r| (r.repair, r.calls, r.checks[0].outcome))
        .collect();
    assert_eq!(
        seen,
        [0, 1, 2].map(|n| (n, n, Outcome::Assertion)),
        "one entry per round"
    );
    Ok(())
}

fn evidence(snapshot: &str, outcome: Outcome) -> Evidence {
    Evidence {
        snapshot: snapshot.into(),
        check: "milestone".into(),
        outcome,
        report: None,
        diagnostic: String::new(),
    }
}

#[test]
fn milestone_lines_are_bounded_ordered_and_never_widen_access() {
    let ok = "Add CSV export\nMilestone: parser check: cargo test parser\nmilestone: writer after parser check: test -f out.csv\nMILESTONE: docs after parser, writer, parser check: grep -q CSV README.md";
    let plan = Plan::new(ok, &Project::default());
    assert_eq!(plan.mode, Mode::Feature);
    assert!(plan.milestone_note.is_none());
    let names: Vec<_> = plan.milestones.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["parser", "writer", "docs"]);
    assert_eq!(plan.milestones[2].after, ["parser", "writer"]);
    assert_eq!(plan.milestones[1].check, "test -f out.csv");

    let many = (1..=milestones::MAX)
        .map(|i| format!("Milestone: m{i} after m0 check: true"))
        .collect::<Vec<_>>()
        .join("\n");
    let long = "n".repeat(milestones::NAME_BYTES + 1);
    for (body, reason) in [
        (
            "Milestone: a check: true\nMilestone: b check: true",
            "no milestone names a prerequisite",
        ),
        (
            "Milestone: a check: true\nMilestone: b after c check: true",
            "earlier milestone, not `c`",
        ),
        (
            "Milestone: a after a check: true",
            "earlier milestone, not `a`",
        ),
        (
            "Milestone: a after b check: true\nMilestone: b check: true",
            "earlier milestone, not `b`",
        ),
        (
            "Milestone: a check: true\nMilestone: a after a check: true",
            "duplicate",
        ),
        (
            "Milestone: a\nMilestone: b after a check: true",
            "no `check:`",
        ),
        (
            "Milestone: a check:  \nMilestone: b after a check: true",
            "empty or oversized",
        ),
        ("Milestone:  after a check: true", "needs a name"),
        (&format!("Milestone: {long} check: true"), "needs a name"),
        (&format!("Milestone: m0 check: true\n{many}"), "more than"),
    ] {
        let plan = Plan::new(&format!("Add a feature\n{body}"), &Project::default());
        assert!(plan.milestones.is_empty(), "{body}");
        assert!(
            plan.milestone_note
                .as_deref()
                .is_some_and(|n| n.contains(reason)),
            "{body}: {:?}",
            plan.milestone_note
        );
    }

    // Read-only and disposable tasks never carry milestones, and a write-like
    // milestone line cannot turn an inspection into an edit.
    for goal in [
        format!("Analyze the project\n{}", ok.split_once('\n').unwrap_or_default().1),
        format!("Run the tests\n{}", ok.split_once('\n').unwrap_or_default().1),
        "Add CSV export\nDon't modify files\nMilestone: a check: true\nMilestone: b after a check: true".into(),
    ] {
        let plan = Plan::new(&goal, &Project::default());
        assert!(plan.mode.access() != Access::Workspace, "{goal}");
        assert!(plan.milestones.is_empty() && plan.milestone_note.is_none());
    }
    let plain = Plan::new("Add CSV export", &Project::default());
    assert!(plain.milestones.is_empty() && plain.milestone_note.is_none());
}

#[test]
fn milestones_resume_at_the_first_unmet_and_gate_verification() -> Result<()> {
    let project: Project = serde_json::from_value(json!({"Cargo.toml":["",false]}))?;
    let goal = "Edit: split it\nMilestone: a check: true\nMilestone: b after a check: true\nMilestone: c check: true";
    let mut plan = Plan::new(goal, &project);
    assert_eq!(plan.mode, Mode::Edit);
    plan.invalidate(&project);
    assert_eq!(
        plan.phase,
        Phase::Milestone,
        "an edit with milestones is checked"
    );
    let list = |p: &Plan| milestones::due(&p.milestones, "one");
    // b waits for a; a failing a is not rerun on the same snapshot, but c,
    // which depends on nothing, is still due.
    assert_eq!(list(&plan), Some(0));
    plan.milestones[0].last = Some(evidence("one", Outcome::Failed));
    assert_eq!(list(&plan), Some(2));
    plan.milestones[2].last = Some(evidence("one", Outcome::Passed));
    assert_eq!(list(&plan), None);
    assert_eq!(milestones::first_unmet(&plan.milestones, "one"), Some(0));
    assert!(
        plan.instructions(&project)
            .contains("Dependent milestones:")
    );

    plan.suites = vec![Suite::Cargo];
    let pass: Evidence = serde_json::from_value(json!({
        "snapshot": "one", "check": Suite::Cargo.reason(), "outcome":"passed", "diagnostic":"",
        "report": {"scope":Suite::Cargo, "exit_code":0, "duration_ms":1,"complete":true,
            "truncated":false, "counts":{"passed":1,"failed":0,"skipped":0}}
    }))?;
    plan.checks = vec![pass];
    assert_eq!(plan.status("one"), "failed");
    plan.milestones[0].last = Some(evidence("one", Outcome::Dependency));
    assert_eq!(plan.status("one"), "partial");
    assert!(!plan.verified_for_publication(&project, "one"));
    plan.milestones[0].last = Some(evidence("one", Outcome::Passed));
    assert_eq!(list(&plan), Some(1));
    plan.milestones[1].last = Some(evidence("one", Outcome::Passed));
    assert_eq!(plan.status("one"), "passed");
    assert!(plan.verified_for_publication(&project, "one"));

    // A save keeps attempts and evidence; a new snapshot makes all of it stale
    // and work resumes at the first milestone again.
    plan.milestones[1].attempts = 2;
    let restored: Plan = serde_json::from_slice(&serde_json::to_vec(&plan)?)?;
    assert_eq!(restored.milestones[1].attempts, 2);
    assert_eq!(milestones::met(&restored.milestones, "one"), 3);
    assert_eq!(
        milestones::first_unmet(&restored.milestones, "two"),
        Some(0)
    );
    assert_eq!(milestones::due(&restored.milestones, "two"), Some(0));
    assert_eq!(restored.status("two"), "stale");
    Ok(())
}

#[test]
fn direct_tasks_keep_the_checkpoint_and_instruction_shape() -> Result<()> {
    let project = Project::default();
    let plan = Plan::new("Add CSV export", &project);
    let saved = serde_json::to_value(&plan)?;
    assert!(saved.get("milestones").is_none() && saved.get("milestone_note").is_none());
    let mut old = saved.clone();
    old.as_object_mut()
        .context("plan object")?
        .remove("preserved");
    let restored: Plan = serde_json::from_value(old)?;
    assert!(restored.milestones.is_empty());
    assert_eq!(restored.instructions(&project), plan.instructions(&project));
    assert!(!plan.instructions(&project).contains("Dependent milestones"));
    let mut edit = Plan::new("Edit: rename", &project);
    edit.invalidate(&project);
    assert_eq!(edit.phase, Phase::Verify);
    Ok(())
}

#[test]
fn documented_milestone_limits_match_enforcement() {
    let docs = include_str!("../../../docs/cli.md");
    assert!(docs.contains(&format!(
        "Up to {} milestones are read. Names have 1 to {} bytes",
        milestones::MAX,
        milestones::NAME_BYTES
    )));
    assert!(docs.contains("MILESTONE ignored: REASON; direct path"));
}

#[test]
fn failure_selection_puts_blockers_then_repairs_first_and_breaks_ties_in_order() {
    use Outcome::*;
    let check = |name: &str, outcome| Evidence {
        check: name.into(),
        ..evidence("h", outcome)
    };
    let milestone = |last: Option<Evidence>| Milestone {
        name: "m".into(),
        after: Vec::new(),
        check: "true".into(),
        attempts: 0,
        last,
    };
    let pick = |preserved: &[Evidence], checks: &[Evidence], milestones: &[Milestone]| {
        select_failure(preserved, checks, milestones, &[], "h").map(|(s, e)| (s, e.check.clone()))
    };
    let regression = || ("preserved regression ", "kept".to_owned());
    let current = |name: &str| ("", name.to_owned());
    // Nothing failing, a regression that is not an assertion, a met or stale
    // milestone, or a later milestone behind an unchecked one.
    assert_eq!(pick(&[], &[check("ok", Passed)], &[]), None);
    assert_eq!(pick(&[check("kept", Compilation)], &[], &[]), None);
    for list in [
        vec![milestone(Some(check("done", Passed)))],
        vec![milestone(Some(Evidence {
            check: "stale".into(),
            ..evidence("old", Assertion)
        }))],
        vec![milestone(None), milestone(Some(check("later", Assertion)))],
    ] {
        assert_eq!(pick(&[], &[], &list), None);
    }
    // Blockers come ahead of a regression; a skipped suite does not hide one.
    assert_eq!(
        pick(
            &[check("kept", Assertion)],
            &[check("env", Environment)],
            &[]
        ),
        Some(current("env"))
    );
    assert_eq!(
        pick(&[check("kept", Assertion)], &[check("gone", Skipped)], &[]),
        Some(regression())
    );
    assert_eq!(
        pick(
            &[],
            &[check("gone", Skipped)],
            &[milestone(Some(check("m", Assertion)))]
        ),
        Some(current("m"))
    );
    // Ties go to the earliest source: regression, current suite, milestone.
    assert_eq!(
        pick(
            &[check("kept", Assertion)],
            &[check("now", Compilation)],
            &[]
        ),
        Some(regression())
    );
    assert_eq!(
        pick(
            &[],
            &[check("now", Compilation)],
            &[milestone(Some(check("m", Assertion)))]
        ),
        Some(current("now"))
    );
    // Among current suites the non-repairable one is chosen, so a skipped
    // suite reports ahead of an assertion in another suite. Recorded as is.
    assert_eq!(
        pick(&[], &[check("now", Assertion), check("gone", Skipped)], &[]),
        Some(current("gone"))
    );
    // A new failure goes ahead of one the baseline already had, even when the
    // pre-existing one comes earlier in a suite list or the source order.
    let identified = |suite: Suite, id: &str| -> Evidence {
        let mut failures = serde_json::Map::new();
        failures.insert(id.into(), json!("digest"));
        serde_json::from_value(json!({
            "snapshot": "h", "check": suite.reason(), "outcome": "assertion", "diagnostic": "",
            "report": {"scope": suite, "exit_code": 1, "duration_ms": 0, "complete": true,
                "truncated": false, "counts": {"passed": 0, "failed": 1, "skipped": 0},
                "failures": failures}
        }))
        .expect("evidence")
    };
    let baseline = [identified(Suite::Cargo, "old")];
    let old = || identified(Suite::Cargo, "old");
    let new = || identified(Suite::Unittest, "new");
    assert!(old().compare(&baseline).all_existing() && !new().compare(&baseline).all_existing());
    let chosen = |preserved: &[Evidence], checks: &[Evidence]| {
        select_failure(preserved, checks, &[], &baseline, "h").map(|(s, e)| (s, e.check.clone()))
    };
    let unittest = current(Suite::Unittest.reason());
    assert_eq!(chosen(&[], &[old(), new()]), Some(unittest.clone()));
    assert_eq!(chosen(&[old()], &[new()]), Some(unittest));
}

#[test]
fn unrepaired_answers_name_the_failure_and_the_next_step() {
    let failed = |outcome| evidence("one", outcome);
    for (outcome, source, prior, fresh, expected) in [
        (
            Outcome::Dependency,
            "",
            false,
            true,
            "Not verified: blocked: dependency (milestone). Run onetool doctor and supply missing offline inputs before retrying.",
        ),
        (
            Outcome::Environment,
            "",
            false,
            false,
            "Not verified: blocked: environment (milestone). Run onetool doctor and supply missing offline inputs before retrying.",
        ),
        (
            Outcome::Skipped,
            "",
            false,
            false,
            "Not verified: skipped (not verified) (milestone). Check test discovery or use /verify COMMAND.",
        ),
        (
            Outcome::Assertion,
            "preserved regression ",
            true,
            false,
            "Not verified: pre-existing preserved regression failed: assertion (milestone). No new snapshot. Inspect /diff before retrying.",
        ),
        (
            Outcome::Compilation,
            "",
            false,
            true,
            "Not verified: failed: compilation (milestone). Review /plan and /diff; use /verify to rerun.",
        ),
    ] {
        assert_eq!(
            not_verified(&failed(outcome), source, prior, fresh, false),
            expected
        );
        // With --only the missing file may be in the project itself.
        let partial = not_verified(&failed(outcome), source, prior, fresh, true);
        if matches!(outcome, Outcome::Dependency) {
            assert!(
                partial.starts_with("Not verified: blocked: dependency (milestone). Only part")
            );
            assert!(partial.contains("/only + PATH") && partial.contains("every --only path"));
            assert!(partial.contains("onetool doctor"));
        } else {
            assert_eq!(partial, expected);
        }
    }
}

#[test]
fn nested_suite_joins_a_resumed_plan_and_is_never_dropped() -> Result<()> {
    let nested = json!({"tests/unit/__init__.py":["",false], "tests/unit/test_a.py":["",false]});
    let project: Project = serde_json::from_value(nested)?;
    // A task saved before nested discovery has no suite until its next edit.
    let mut plan = Plan::new("Edit project", &Project::default());
    assert_eq!(plan.status("current"), "unavailable");
    assert!(!plan.verified_for_publication(&project, "current"));
    plan.invalidate(&project);
    assert_eq!(plan.suites, [Suite::TestsDir]);

    // A package suite stays required after a direct test file takes over, so
    // `verified` holds the changes for review instead of forgetting it.
    let mut files = json!({"pkg/__init__.py":["",false], "pkg/test_a.py":["",false]});
    let mut plan = Plan::new("Edit project", &serde_json::from_value(files.clone())?);
    assert_eq!(plan.suites, [Suite::Unittest]);
    files["tests/test_b.py"] = json!(["", false]);
    let project: Project = serde_json::from_value(files)?;
    plan.invalidate(&project);
    assert_eq!(plan.suites, [Suite::Unittest, Suite::TestsDir]);
    for suite in plan.suites.clone() {
        plan.checks.push(serde_json::from_value(json!({
            "snapshot": "current", "check": suite.reason(), "outcome":"passed", "diagnostic":"",
            "report": {"scope":suite, "exit_code":0, "duration_ms":1,"complete":true, "truncated":false,
                "counts":{"passed":1,"failed":0,"skipped":0}}
        }))?);
    }
    assert_eq!(plan.status("current"), "passed");
    assert!(!plan.verified_for_publication(&project, "current"));
    Ok(())
}

#[test]
fn nested_crate_stays_required_when_a_direct_suite_appears() -> Result<()> {
    // Moving a root manifest keeps the suite and follows it.
    let root: Project = serde_json::from_value(json!({"Cargo.toml":["",false]}))?;
    let mut files = json!({"backend/Cargo.toml":["",false]});
    let mut plan = Plan::new("Edit project", &root);
    plan.invalidate(&serde_json::from_value(files.clone())?);
    assert_eq!(plan.suites, [Suite::Cargo]);

    let mut plan = Plan::new("Edit project", &serde_json::from_value(files.clone())?);
    assert_eq!(plan.suites, [Suite::Cargo]);
    files["tests/test_b.py"] = json!(["", false]);
    let project: Project = serde_json::from_value(files)?;
    plan.invalidate(&project);
    assert_eq!(plan.suites, [Suite::Cargo, Suite::TestsDir]);
    assert!(
        Suite::Cargo
            .command_for(&project)
            .starts_with("cd backend && ")
    );
    for suite in plan.suites.clone() {
        plan.checks.push(serde_json::from_value(json!({
            "snapshot": "current", "check": suite.reason(), "outcome":"passed", "diagnostic":"",
            "report": {"scope":suite, "exit_code":0, "duration_ms":1,"complete":true, "truncated":false,
                "counts":{"passed":1,"failed":0,"skipped":0}}
        }))?);
    }
    assert_eq!(plan.status("current"), "passed");
    assert!(!plan.verified_for_publication(&project, "current"));
    Ok(())
}
