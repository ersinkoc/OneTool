use super::*;
use crate::{project::Project, tools::FileCall};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

fn project(files: &[(&str, &str)]) -> Result<Project> {
    let map: serde_json::Map<String, Value> = files
        .iter()
        .map(|(path, text)| ((*path).into(), json!([STANDARD.encode(text), false])))
        .collect();
    Ok(serde_json::from_value(map.into())?)
}

async fn call(
    shell: &mut Shell,
    project: &mut Project,
    name: &str,
    args: Value,
) -> Result<ToolResult> {
    let action = FileCall::parse(name, &args.to_string())?;
    shell.file(&action, project, None).await
}

#[tokio::test]
async fn search_pages_are_ordered_complete_and_without_duplicates() -> Result<()> {
    let many: String = (1..=230).map(|n| format!("Needle {n}\n")).collect();
    let long = format!("needle {}\nneedle end\n", "ö".repeat(6000));
    let mut project = project(&[
        ("src/a.rs", &many),
        ("src/b.rs", &long),
        ("z.txt", "needle z\nNEEDLE Z\n"),
        ("other.txt", "nothing\n"),
    ])?;
    let mut shell = Shell::default();
    let result = async {
        let mut expected: Vec<_> = (1..=230).map(|n| format!("src/a.rs:{n}")).collect();
        expected.extend(["src/b.rs:1", "src/b.rs:2", "z.txt:1", "z.txt:2"].map(String::from));
        let mut seen = Vec::new();
        let mut after = Value::Null;
        for page in 1.. {
            ensure!(page < 10, "pagination did not finish");
            let args = json!({"query":"nEEdle","glob":null,"ignore_case":true,"after":after});
            let found = call(&mut shell, &mut project, "search", args).await?;
            ensure!(
                found.success && found.output.len() <= LIMIT,
                "{}",
                found.output
            );
            let mut next = None;
            for row in found.output.lines() {
                if let Some(key) = row.strip_prefix("[truncated] after ") {
                    next = Some(key.to_owned());
                } else {
                    let mut parts = row.splitn(3, ':');
                    let path = parts.next().context("path")?;
                    let line = parts.next().context("line")?;
                    seen.push(format!("{path}:{line}"));
                }
            }
            let Some(key) = next else { break };
            assert_eq!(seen.last(), Some(&key));
            after = json!(key);
        }
        assert_eq!(seen, expected);
        for (args, output) in [
            (json!({"query":"NEEDLE"}), "z.txt:2:NEEDLE Z"),
            (json!({"query":"needle","glob":"*.txt"}), "z.txt:1:needle z"),
            (
                json!({"query":"needle","after":"z.txt:1"}),
                "No more matches",
            ),
            (
                json!({"query":"needle","glob":"lib"}),
                "No matches; no project files to search with this glob",
            ),
            (json!({"query":"absent"}), "No matches"),
        ] {
            let found = call(&mut shell, &mut project, "search", args).await?;
            assert!(found.success);
            assert_eq!(found.output, output);
        }
        let bad = json!({"query":"needle","after":"z.txt"});
        let bad = call(&mut shell, &mut project, "search", bad).await?;
        assert!(!bad.success && bad.output.contains("Invalid after"));
        Ok(())
    }
    .await;
    crate::finish(result, shell.close().await)
}

#[tokio::test]
async fn one_read_covers_several_files_and_reports_each_problem() -> Result<()> {
    let wide: String = (1..=300)
        .map(|n| format!("{n} {}\n", "w".repeat(90)))
        .collect();
    let mut project = project(&[
        ("a.py", "== b.py ==\ndef a():\n    pass\n"),
        ("b.py", "def b():\n    pass\n"),
        ("data.txt", "text\n"),
        ("bin.txt", "a\0b"),
        ("wide.txt", &wide),
    ])?;
    let mut shell = Shell::default();
    let result = async {
        let missing = "[File missing or excluded from the project]";
        let binary = "[Expected UTF-8 text, not binary data]";
        // (path, start, end), whether to outline, the reply and its success.
        for (ranges, outline, output, success) in [
            (
                vec![("a.py", 1, 2), ("b.py", 1, 9), ("a.py", 3, 3)],
                false,
                "== a.py ==\n1: == b.py ==\n2: def a():\n== b.py ==\n1: def b():\n2:     pass\n[end of file at line 2]\n== a.py ==\n3:     pass".to_owned(),
                true,
            ),
            (
                vec![("gone.py", 1, 5), ("b.py", 1, 1), ("bin.txt", 1, 1)],
                false,
                format!("== gone.py ==\n{missing}\n== b.py ==\n1: def b():\n== bin.txt ==\n{binary}"),
                true,
            ),
            (
                vec![("gone.py", 1, 5), ("gone.py", 7, 8), ("bin.txt", 1, 1)],
                false,
                format!("== gone.py ==\n{missing}\n== bin.txt ==\n{binary}"),
                false,
            ),
            (
                vec![("a.py", 1, 900), ("data.txt", 1, 900), ("b.py", 2, 900)],
                true,
                "== a.py ==\n2: def a():\n== data.txt ==\n[No outline for this file type; read a line range or search]\n== b.py ==\n[No declarations found in this range]".into(),
                true,
            ),
        ] {
            let more: Vec<_> = ranges[1..]
                .iter()
                .map(|(path, a, b)| json!({"path":path,"start_line":a,"end_line":b}))
                .collect();
            let (path, a, b) = ranges[0];
            let args = json!({"path":path,"start_line":a,"end_line":b,"more_ranges":more,"outline":outline});
            let got = call(&mut shell, &mut project, "read_file", args).await?;
            assert_eq!((got.output, got.success), (output, success));
        }
        // The limits cover the call, and the marker names the file to go on with.
        let args = json!({"path":"b.py","start_line":1,"end_line":2,
            "more_ranges":[{"path":"wide.txt","start_line":1,"end_line":200}]});
        let cut = call(&mut shell, &mut project, "read_file", args).await?;
        assert!(cut.success && cut.output.len() <= LIMIT);
        let mut rows = cut.output.lines().rev();
        let marker = rows.next().context("marker")?;
        let (last, _) = rows.next().and_then(|r| r.split_once(": ")).context("row")?;
        assert_eq!(
            marker,
            format!("[truncated] stopped in wide.txt after line {last}; request the rest")
        );
        Ok(())
    }
    .await;
    crate::finish(result, shell.close().await)
}

#[tokio::test]
async fn an_empty_search_lists_files_in_pages() -> Result<()> {
    let names: Vec<_> = (0..230).map(|n| format!("src/f{n:03}.rs")).collect();
    let mut files: Vec<_> = names.iter().map(|name| (name.as_str(), "secret")).collect();
    files.push(("a.txt", "secret"));
    let mut project = project(&files)?;
    let mut shell = Shell::default();
    let result = async {
        let (mut seen, mut after) = (Vec::new(), Value::Null);
        for page in 1.. {
            ensure!(page < 5, "pagination did not finish");
            let args = json!({"query":"","glob":null,"ignore_case":null,"after":after});
            let found = call(&mut shell, &mut project, "search", args).await?;
            ensure!(found.success && !found.output.contains("secret"));
            let (rows, next) = match found.output.rsplit_once("\n[truncated] after ") {
                Some((rows, next)) => (rows, Some(next)),
                None => (found.output.as_str(), None),
            };
            seen.extend(rows.lines().map(str::to_owned));
            let Some(next) = next else { break };
            after = json!(next);
        }
        let mut expected = vec!["a.txt".to_owned()];
        expected.extend(names.clone());
        ensure!(seen == expected, "{seen:?}");
        for (args, output) in [
            (json!({"query":"","glob":"*.txt"}), "a.txt"),
            (json!({"query":"","after":"src/f229.rs:1"}), "No more files"),
            (
                json!({"query":"","glob":"lib"}),
                "No matches; no project files to search with this glob",
            ),
        ] {
            let found = call(&mut shell, &mut project, "search", args).await?;
            ensure!(found.success && found.output == output, "{}", found.output);
        }
        Ok(())
    }
    .await;
    crate::finish(result, shell.close().await)
}

#[tokio::test]
async fn reads_cover_multiple_ranges_and_outlines_with_explicit_truncation() -> Result<()> {
    let rust = "//! Docs\nuse std::fs;\n\npub(crate) struct A {\n    fn_like: u8,\n}\n\nimpl A {\n    pub const fn new() -> Self {\n        let type_name = 1;\n    }\n    async fn run(&self) {}\n}\n";
    let wide: String = (1..=500)
        .map(|n| format!("{n} {}\n", "w".repeat(90)))
        .collect();
    let defs: String = (1..=450)
        .map(|n| format!("def f{n}():\n    pass\n"))
        .collect();
    let mut project = project(&[
        ("a.rs", rust),
        ("wide.txt", &wide),
        ("defs.py", &defs),
        ("note.md", "# Ω title\ntext\n## Part\n"),
    ])?;
    let mut shell = Shell::default();
    let result = async {
        let read = |path: &str, ranges: &[(u32, u32)], outline: bool| {
            let more: Vec<_> = ranges[1..]
                .iter()
                .map(|(a, b)| json!({"start_line":a,"end_line":b}))
                .collect();
            json!({"path":path,"start_line":ranges[0].0,"end_line":ranges[0].1,
                "more_ranges":more,"outline":outline})
        };
        for (args, output) in [
            (
                read("a.rs", &[(8, 9), (1, 1), (13, 20)], false),
                "8: impl A {\n9:     pub const fn new() -> Self {\n1: //! Docs\n13: }\n[end of file at line 13]",
            ),
            (read("a.rs", &[(2, 2)], false), "2: use std::fs;"),
            (read("a.rs", &[(90, 99)], false), "End of file"),
            (
                read("a.rs", &[(1, 8_388_609)], true),
                "4: pub(crate) struct A {\n8: impl A {\n9:     pub const fn new() -> Self {\n12:     async fn run(&self) {}",
            ),
            (read("note.md", &[(1, 999)], true), "1: # Ω title\n3: ## Part"),
            (
                read("a.rs", &[(1, 3)], true),
                "No declarations found in this range",
            ),
            (
                read("wide.txt", &[(1, 3)], true),
                "No outline for this file type; read a line range or search",
            ),
        ] {
            let got = call(&mut shell, &mut project, "read_file", args).await?;
            assert!(got.success);
            assert_eq!(got.output, output);
        }
        // Naming the same file again changes nothing about the reply.
        let args = json!({"path":"a.rs","start_line":8,"end_line":9,
            "more_ranges":[{"path":"a.rs","start_line":13,"end_line":20}]});
        let got = call(&mut shell, &mut project, "read_file", args).await?;
        assert_eq!(
            got.output,
            "8: impl A {\n9:     pub const fn new() -> Self {\n13: }\n[end of file at line 13]"
        );
        let args = read("wide.txt", &[(1, 60), (400, 460)], false);
        let cut = call(&mut shell, &mut project, "read_file", args).await?;
        assert!(cut.output.len() <= LIMIT);
        let mut rows = cut.output.lines().rev();
        let marker = rows.next().context("marker")?;
        let (last, _) = rows.next().and_then(|r| r.split_once(": ")).context("row")?;
        assert!(marker.starts_with(&format!("[truncated] last line shown: {last};")), "{marker}");

        // Continuing from the marker visits every declaration exactly once.
        let mut seen = Vec::new();
        let mut start = 1;
        loop {
            let args = read("defs.py", &[(start, 8_388_609)], true);
            let page = call(&mut shell, &mut project, "read_file", args).await?;
            let mut next = None;
            for row in page.output.lines() {
                match row.strip_prefix("[truncated] outline continues at line ") {
                    Some(line) => next = Some(line.parse()?),
                    None => seen.push(row.split_once(": ").context("row")?.1.to_owned()),
                }
            }
            let Some(line) = next else { break };
            ensure!(line > start, "outline did not advance");
            start = line;
        }
        let expected: Vec<_> = (1..=450).map(|n| format!("def f{n}():")).collect();
        assert_eq!(seen, expected);
        Ok(())
    }
    .await;
    crate::finish(result, shell.close().await)
}

#[tokio::test]
async fn grouped_patches_apply_together_or_leave_the_sandbox_unchanged() -> Result<()> {
    let mut project = project(&[
        ("a.txt", "one\ntwo\nthree\n"),
        ("b.txt", "same same\nunique\n"),
        ("c.txt", "last\n"),
    ])?;
    let edit =
        |path: &str, old: &str, new: &str| json!({"path":path,"old_text":old,"new_text":new});
    let group = |edits: &[Value]| {
        let mut first = edits[0].clone();
        first["more_edits"] = json!(edits[1..]);
        first
    };
    let mut shell = Shell::default();
    let result = async {
        let before = serde_json::to_value(&project)?;
        let state = "stat -c '%n %i %Y %Z %s' *; sha256sum *; ls -A | wc -l";
        shell.restore(&project).await?;
        let files = shell.execute(state, 30).await?.output;
        for (edits, message) in [
            (
                vec![edit("a.txt", "two", "2"), edit("b.txt", "gone", "x")],
                "Edit 2 (b.txt), no files changed: Missing or stale",
            ),
            (
                vec![edit("a.txt", "two", "2"), edit("b.txt", "same", "x")],
                "Edit 2 (b.txt), no files changed: Ambiguous",
            ),
            (
                vec![edit("a.txt", "one\ntwo", "1"), edit("a.txt", "two\nthree", "3")],
                "Edit 2 (a.txt), no files changed: Overlaps",
            ),
            // Anchors refer to the original version, not an earlier edit.
            (
                vec![edit("a.txt", "two", "new"), edit("a.txt", "new", "x")],
                "Edit 2 (a.txt), no files changed: Missing or stale",
            ),
            (
                vec![edit("a.txt", "two", "2"), edit("missing.txt", "x", "y")],
                "missing.txt; no files changed",
            ),
        ] {
            let got = call(&mut shell, &mut project, "apply_patch", group(&edits)).await?;
            assert!(!got.success && !got.changed && got.output.contains(message), "{}", got.output);
            assert_eq!(shell.execute(state, 30).await?.output, files);
        }

        // A file that no longer has its checkpointed version rejects the group.
        shell.execute("echo background >> b.txt", 30).await?;
        let stale = shell.execute(state, 30).await?.output;
        let edits = group(&[edit("a.txt", "two", "2"), edit("b.txt", "unique", "x")]);
        let got = call(&mut shell, &mut project, "apply_patch", edits).await?;
        assert!(!got.success && got.output.contains("differs from checkpoint"), "{}", got.output);
        assert_eq!(shell.execute(state, 30).await?.output, stale);
        assert_eq!(serde_json::to_value(&project)?, before);
        shell.execute("printf 'same same\\nunique\\n' > b.txt", 30).await?;

        // Fail the second replacement. The first must be put back.
        let edits = group(&[edit("a.txt", "two", "2"), edit("c.txt", "last", "x")]);
        let action = FileCall::parse("apply_patch", &edits.to_string())?;
        let digests = json!({"a.txt":project.file_digest("a.txt")?,"c.txt":project.file_digest("c.txt")?});
        let program = format!(
            "import os\nreal = os.replace\ncalls = []\ndef flaky(*a, **k):\n    calls.append(a)\n    if len(calls) == 2: raise OSError('injected')\n    return real(*a, **k)\nos.replace = flaky\n{}",
            include_str!("../../file_tools.py")
        );
        let reply = shell.transfer(&program, serde_json::to_vec(&(action, digests))?).await?;
        let reply: Value = serde_json::from_slice(&reply)?;
        assert_eq!(reply["success"], false);
        assert_eq!(reply["output"], "Cannot write patch; no files changed");
        let listing = shell.execute("cat *; ls -A | wc -l", 30).await?.output;
        assert!(listing.contains("one\ntwo\nthree\nsame same\nunique\nlast\n3\n"), "{listing}");

        let edits = group(&[
            edit("a.txt", "three", "3"),
            edit("c.txt", "last", "done"),
            edit("a.txt", "one", "1"),
        ]);
        let got = call(&mut shell, &mut project, "apply_patch", edits).await?;
        assert!(got.success && got.changed, "{}", got.output);
        assert_eq!(got.output, "Applied 3 replacements in 2 file(s)");
        assert_eq!(project.manifest("a.txt")?.as_deref(), Some("1\ntwo\n3\n"));
        assert_eq!(project.manifest("c.txt")?.as_deref(), Some("done\n"));
        Ok(())
    }
    .await;
    crate::finish(result, shell.close().await)
}

#[tokio::test]
async fn patches_match_and_keep_windows_line_endings() -> Result<()> {
    // read_file shows no `\r`, so the model writes plain line feeds.
    let crlf = "def f():\r\n    x = 1\r\n    return x\r\n";
    let mixed = "a\r\nb\nc\r\nd\n";
    let twice = "a\r\nb\r\na\nb\n";
    let cases = [
        (
            crlf,
            "    x = 1\n    return x",
            "    x = 2\n    y = 3\n    return y",
            Ok("def f():\r\n    x = 2\r\n    y = 3\r\n    return y\r\n"),
        ),
        (
            crlf,
            "    x = 1",
            "    x = 2\n    x += 1",
            Ok("def f():\r\n    x = 2\r\n    x += 1\r\n    return x\r\n"),
        ),
        (
            crlf,
            "\n    x = 1\n",
            "\n",
            Ok("def f():\r\n    return x\r\n"),
        ),
        // Text with a `\r` is taken literally, for example to change endings.
        (
            crlf,
            "f():\r\n",
            "f():\n",
            Ok("def f():\n    x = 1\r\n    return x\r\n"),
        ),
        // New lines follow the ending at their place.
        (mixed, "b\nc", "b\nx\nc", Ok("a\r\nb\nx\nc\r\nd\n")),
        (mixed, "c", "x\nc", Ok("a\r\nb\nx\r\nc\r\nd\n")),
        (mixed, "d", "x\nd", Ok("a\r\nb\nc\r\nx\nd\n")),
        ("one", "one", "one\ntwo", Ok("one\ntwo")),
        // Either ending counts when an anchor must be unique.
        (twice, "a\nb", "c", Err("Ambiguous anchor")),
        (twice, "a\r\nb", "c", Ok("c\r\na\nb\n")),
        ("a\nb\n", "a\r\nb", "c", Err("Missing or stale")),
    ];
    let names: Vec<_> = (0..cases.len()).map(|n| format!("{n}.txt")).collect();
    let texts: Vec<_> = names
        .iter()
        .zip(&cases)
        .map(|(path, case)| (path.as_str(), case.0))
        .collect();
    let mut files = project(&texts)?;
    let mut shell = Shell::default();
    let result = async {
        for (path, (text, old, new, expected)) in names.iter().zip(cases) {
            let args = json!({"path":path,"old_text":old,"new_text":new,"more_edits":null});
            let reply = call(&mut shell, &mut files, "apply_patch", args).await?;
            let after = files.manifest(path)?.context("file")?;
            match expected {
                Ok(wanted) => ensure!(
                    reply.success && after == wanted,
                    "{path}: {} {after:?}",
                    reply.output
                ),
                Err(reason) => ensure!(
                    !reply.success && reply.output.contains(reason) && after == text,
                    "{path}: {} {after:?}",
                    reply.output
                ),
            }
        }
        Ok::<_, anyhow::Error>(())
    }
    .await;
    crate::finish(result, shell.close().await)
}

#[tokio::test]
async fn bash_reports_exit_duration_and_saved_changes() -> Result<()> {
    let mut project = project(&[("a", "1"), ("b", "2")])?;
    let mut shell = Shell::default();
    let result = async {
        let script =
            "echo hi; echo 3 > a; rm b; echo new > c; mkdir target; echo x > target/d; exit 7";
        let ran = shell.code(script, &mut project, 30, None).await?;
        assert!(ran.changed && !ran.success);
        let text = ran.into_output();
        let line = text.lines().nth(1).context("result line")?;
        let value: Value = serde_json::from_str(line.strip_prefix("result: ").context("label")?)?;
        assert_eq!(value["exit_code"], 7);
        assert!(value["duration_ms"].as_u64().is_some());
        assert_eq!(value["paths_omitted"], 0);
        assert_eq!(
            value["changed_paths"],
            json!([
                {"path":"a","change":"modified"},
                {"path":"c","change":"added"},
                {"path":"b","change":"removed"}
            ])
        );
        assert!(text.contains("\nstdout:\nhi\n\nstderr:\n"), "{text}");
        let check = shell.check("echo 4 > a", &project, 30).await?.into_output();
        assert!(check.contains(r#""changed_paths":[]"#), "{check}");
        Ok(())
    }
    .await;
    crate::finish(result, shell.close().await)
}
