use super::*;
use anyhow::Result;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;
use std::time::Duration;

const PY: &str = "import unittest, value\nclass Case(unittest.TestCase):\n def test_value(self): self.assertEqual(value.number, 2)\n";
const RS: &str = "#[test]\nfn value() { assert_eq!(sample::value(), 2); }\n";

fn project(files: &[(&str, &str)]) -> Result<Project> {
    let mut data = json!({});
    for (path, text) in files {
        data[path] = json!([STANDARD.encode(text), false]);
    }
    Ok(serde_json::from_value(data)?)
}

async fn replay(shell: &mut Shell, before: &Project, after: &Project, seconds: u64) -> Preserved {
    Preserved::run(
        shell,
        Some(before),
        after,
        seconds,
        &super::super::select(before),
        (&[], &[]),
        super::super::digest(after).unwrap(),
    )
    .await
}

#[test]
fn inline_target_is_not_changed_by_appending_api_but_ignore_is_a_change() -> Result<()> {
    let code = "pub fn value() {} #[test] fn check() { value(); }\n";
    let old = project(&[("src/lib.rs", code)])?;
    let append = project(&[("src/lib.rs", &format!("{code}pub fn more() {{}}\n"))])?;
    assert!(changed_tests(&old, &append)?.is_empty());
    let trailing_import = project(&[("src/lib.rs", &format!("{code}use support::assert_eq;\n"))])?;
    assert_eq!(changed_tests(&old, &trailing_import)?, ["src/lib.rs"]);
    let large = project(&[("src/lib.rs", &"// production\n".repeat(21000))])?;
    assert!(changed_tests(&large, &append)?.is_empty());
    let ignore = project(&[("src/lib.rs", &code.replace("#[test]", "#[ignore] #[test]"))])?;
    assert_eq!(changed_tests(&old, &ignore)?, ["src/lib.rs"]);
    Ok(())
}

#[tokio::test]
async fn unchanged_added_and_mixed_do_not_launch_checks() -> Result<()> {
    let old = project(&[
        ("test_case.py", PY),
        ("lib.rs", "fn value() {}\n#[test] fn check() {}"),
    ])?;
    for (text, expected) in [
        ("fn value() { }\n#[test] fn check() {}", "not applicable"),
        ("fn value() {}\n#[test] fn renamed() {}", "unavailable"),
    ] {
        let new = project(&[("test_case.py", PY), ("test_new.py", PY), ("lib.rs", text)])?;
        let replay = replay(&mut Shell::default(), &old, &new, 1).await;
        assert_eq!(replay.summary(), expected);
        assert!(replay.checks.is_empty());
    }
    let old = project(&[("test_case.py", &format!("def value(): return 42\n{PY}"))])?;
    assert_eq!(
        replay(&mut Shell::default(), &old, &Project::default(), 1)
            .await
            .summary(),
        "unavailable"
    );
    Ok(())
}

#[tokio::test]
async fn rust_integration_uses_final_library_and_rejects_incompatible_api() -> Result<()> {
    let manifest = (
        "Cargo.toml",
        "[package]\nname='sample'\nversion='0.1.0'\nedition='2021'\n",
    );
    let lib = "src/lib.rs";
    let path = "tests/regression.rs";
    let old = project(&[manifest, (lib, "pub fn value() -> u8 { 2 }"), (path, RS)])?;
    let mut shell = Shell::default();
    for (code, expected) in [
        ("pub fn value() -> u8 { 1 }", "failed"),
        ("pub fn value() -> u8 { 2 }", "passed"),
        ("pub fn other() {}", "unavailable"),
    ] {
        let new = project(&[
            manifest,
            (lib, code),
            (path, "#[ignore]\n#[test] fn renamed() {}"),
        ])?;
        let result = replay(&mut shell, &old, &new, 30).await;
        assert_eq!(
            result.summary(),
            expected,
            "{}",
            serde_json::to_string(&result)?
        );
        assert_eq!(result.status("different"), "unavailable");
    }
    shell.close().await
}

#[tokio::test]
async fn rust_should_panic_cases_are_replayed() -> Result<()> {
    let manifest = (
        "Cargo.toml",
        "[package]\nname='sample'\nversion='0.1.0'\nedition='2021'\n",
    );
    let path = "tests/regression.rs";
    let mut shell = Shell::default();
    for (attribute, body, expected) in [
        ("should_panic", "panic!()", "passed"),
        ("should_panic", "()", "failed"),
        (
            "should_panic(expected = \"no\")",
            "panic!(\"no\")",
            "passed",
        ),
        (
            "should_panic(expected = \"no\")",
            "panic!(\"yes\")",
            "failed",
        ),
        ("should_panic = \"no\"", "panic!(\"no\")", "passed"),
    ] {
        let test = format!("{RS}#[test]\n#[{attribute}]\nfn refuses() {{ sample::refuse(); }}\n");
        let code = format!("pub fn value() -> u8 {{ 2 }}\npub fn refuse() {{ {body} }}\n");
        let old = project(&[manifest, ("src/lib.rs", &code), (path, &test)])?;
        let new = project(&[manifest, ("src/lib.rs", &code), (path, RS)])?;
        let result = replay(&mut shell, &old, &new, 30).await;
        assert_eq!(
            result.summary(),
            expected,
            "{attribute} {body}: {}",
            serde_json::to_string(&result)?
        );
    }
    shell.close().await
}

#[tokio::test]
async fn deleted_or_moved_python_tests_fail_without_overwriting_current_files() -> Result<()> {
    let old = project(&[("tests/test_case.py", PY), ("value.py", "number = 2")])?;
    let mut shell = Shell::default();
    for (code, expected) in [
        ("number = 1", "failed"),
        ("other = 2", "unavailable"),
        ("import onetool_missing_package", "unavailable"),
    ] {
        let new = project(&[
            ("tests/test_moved.py", &PY.replace("number, 2", "number, 1")),
            ("value.py", code),
        ])?;
        let result = replay(&mut shell, &old, &new, 30).await;
        assert_eq!(
            result.summary(),
            expected,
            "{}",
            serde_json::to_string(&result)?
        );
        assert!(new.manifest("tests/test_case.py")?.is_none());
        assert_eq!(new.manifest("value.py")?.as_deref(), Some(code));
    }
    shell.close().await
}

#[tokio::test]
async fn skipped_current_and_original_cases_are_not_passes() -> Result<()> {
    let skip = PY.replace(
        " def test_value",
        " @unittest.skip('later')\n def test_value",
    );
    let before = project(&[("test_case.py", PY), ("value.py", "number = 2")])?;
    let after = project(&[("test_case.py", &skip), ("value.py", "number = 1")])?;
    let mut shell = Shell::default();
    assert_eq!(
        replay(&mut shell, &before, &after, 30).await.summary(),
        "failed"
    );
    assert_eq!(
        replay(&mut shell, &after, &before, 30).await.summary(),
        "unavailable"
    );
    shell.close().await
}

#[test]
fn summaries_without_complete_matching_rows_are_unavailable() {
    let target = Target::select(
        "test_case.py",
        PY,
        "",
        &[Suite::Unittest],
        &Project::default(),
    )
    .unwrap();
    let row = "test_value (test_case.Case.test_value) ... ok\n";
    let summary = "----------------------------------------------------------------------\nRan 1 test in 0.001s\n\nOK\n";
    for (text, truncated, expected) in [
        (format!("{row}{summary}"), false, Outcome::Passed),
        (format!("{row}{summary}"), true, Outcome::Skipped),
        (format!("{row}{row}{summary}"), false, Outcome::Skipped),
        (
            format!("{row}{summary}").replace("test_value", "test_other"),
            false,
            Outcome::Skipped,
        ),
        (summary.to_owned(), false, Outcome::Skipped),
        (
            format!("{row}{summary} (skipped=1)"),
            false,
            Outcome::Skipped,
        ),
        (row.into(), false, Outcome::Skipped),
        (String::new(), false, Outcome::Skipped),
    ] {
        let output = CommandOutput {
            status: Default::default(),
            stdout: String::new(),
            stderr: text,
            duration: Duration::ZERO,
            truncated,
        };
        assert_eq!(
            target.evidence(output, &[], &[], "snapshot").outcome,
            expected
        );
    }
}

#[tokio::test]
async fn timeout_and_interruption_keep_disposable_cleanup_owned() -> Result<()> {
    let old = project(&[("test_case.py", PY)])?;
    let new = project(&[
        ("value.py", "import time\ntime.sleep(60)"),
        ("test_case.py", "# current"),
    ])?;
    let mut shell = Shell::default();
    let timed = replay(&mut shell, &old, &new, 1).await;
    assert_eq!(timed.summary(), "unavailable");
    assert!(timed.checks.is_empty());
    let interrupted =
        tokio::time::timeout(Duration::from_secs(3), replay(&mut shell, &old, &new, 30)).await;
    // Same owner as main's Ctrl+C path; cleanup must work after dropping the future.
    shell.close().await?;
    assert!(interrupted.is_err());
    Ok(())
}

#[tokio::test]
async fn relative_package_test_is_replayed_as_part_of_its_package() -> Result<()> {
    let test = "from .helper import EXPECTED\nimport unittest, value\nclass Case(unittest.TestCase):\n def test_value(self): self.assertEqual(value.number, EXPECTED)\n";
    let weakened = test.replace("assertEqual(value.number, EXPECTED)", "assertTrue(True)");
    let mut shell = Shell::default();
    let files = |number: &'static str, test: &str| {
        project(&[
            ("tests/__init__.py", ""),
            ("tests/helper.py", "EXPECTED = 2\n"),
            ("tests/test_case.py", test),
            ("value.py", number),
        ])
    };
    let old = files("number = 1\n", test)?;
    let mut seen = Vec::new();
    // The second edit also drops the relative import from the current test.
    let absolute = weakened.replace("from .helper import EXPECTED\n", "");
    for (number, test) in [
        ("number = 2\n", &weakened),
        ("number = 1\n", &weakened),
        ("number = 2\n", &absolute),
    ] {
        let new = files(number, test)?;
        seen.push(replay(&mut shell, &old, &new, 30).await.summary());
    }
    shell.close().await?;
    assert_eq!(seen, ["passed", "failed", "passed"]);
    Ok(())
}

#[tokio::test]
async fn nested_package_tests_replay_unless_the_name_is_ambiguous() -> Result<()> {
    let weak = PY.replace("assertEqual(value.number, 2)", "assertTrue(True)");
    let mut shell = Shell::default();
    let mut seen = Vec::new();
    for (dir, twin) in [
        ("tests/unit", None),
        ("pkg/tests", None),
        // `-p` also matches the other file, so the replay proves nothing.
        ("tests/unit", Some("tests/other")),
    ] {
        let files = |number: &str, test: &str| {
            let mut files = vec![("value.py".to_owned(), number.to_owned())];
            for dir in ["pkg", dir].into_iter().chain(twin) {
                files.push((format!("{dir}/__init__.py"), String::new()));
            }
            files.push((format!("{dir}/test_case.py"), test.to_owned()));
            files.extend(twin.map(|dir| (format!("{dir}/test_case.py"), PY.to_owned())));
            let files: Vec<_> = files
                .iter()
                .map(|(a, b)| (a.as_str(), b.as_str()))
                .collect();
            project(&files)
        };
        let old = files("number = 1\n", PY)?;
        for number in ["number = 2\n", "number = 1\n"] {
            let new = files(number, &weak)?;
            seen.push(replay(&mut shell, &old, &new, 30).await.summary());
        }
    }
    shell.close().await?;
    assert_eq!(
        seen,
        [
            "passed",
            "failed",
            "passed",
            "failed",
            "unavailable",
            "unavailable"
        ]
    );
    Ok(())
}

#[tokio::test]
async fn nested_crate_test_is_replayed_from_its_own_directory() -> Result<()> {
    const MANIFEST: &str = "[package]\nname='sample'\nversion='0.1.0'\nedition='2021'\n";
    let files = |value: &str, test: &str| {
        project(&[
            ("backend/Cargo.toml", MANIFEST),
            (
                "backend/src/lib.rs",
                &format!("pub fn value() -> u8 {{ {value} }}"),
            ),
            ("backend/tests/value.rs", test),
        ])
    };
    let weak = RS.replace("assert_eq!(sample::value(), 2)", "sample::value()");
    let old = files("1", RS)?;
    let mut shell = Shell::default();
    let mut seen = Vec::new();
    for value in ["2", "1"] {
        let new = files(value, &weak)?;
        seen.push(replay(&mut shell, &old, &new, 90).await.summary());
    }
    shell.close().await?;
    assert_eq!(seen, ["passed", "failed"]);
    Ok(())
}

#[tokio::test]
async fn src_layout_test_is_replayed_with_the_same_import_path() -> Result<()> {
    let test = PY.replace("import unittest, value", "import unittest\nimport value");
    let weak = test.replace("assertEqual(value.number, 2)", "assertTrue(True)");
    let files = |number: &str, test: &str| {
        project(&[("src/value.py", number), ("tests/test_case.py", test)])
    };
    let old = files("number = 1\n", &test)?;
    let mut shell = Shell::default();
    let mut seen = Vec::new();
    for number in ["number = 2\n", "number = 1\n"] {
        let new = files(number, &weak)?;
        seen.push(replay(&mut shell, &old, &new, 30).await.summary());
    }
    shell.close().await?;
    assert_eq!(seen, ["passed", "failed"]);
    Ok(())
}
