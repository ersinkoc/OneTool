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
