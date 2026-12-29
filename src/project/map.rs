//! Local, on-demand navigation. Resolve links only to saved tool paths.
use super::Project;
use crate::progress::path_label;
use anyhow::Result;
use std::{cmp::Reverse, collections::BTreeSet, path::Path};

const MAX_ROWS: usize = 24;
const MAX_BYTES: usize = 4096;

fn role(path: &str, name: &str) -> &'static str {
    if matches!(
        name,
        "Cargo.toml" | "pyproject.toml" | "requirements.txt" | "package.json" | "go.mod"
    ) {
        "manifest"
    } else if path
        .split('/')
        .any(|p| matches!(p, "test" | "tests" | "__tests__"))
        || matches!(name, "tests.rs" | "tests.py")
        || name.starts_with("test_")
        || name.ends_with("_test.py")
        || name.ends_with("_test.go")
        || name.contains(".test.")
        || name.contains(".spec.")
    {
        "test"
    } else if matches!(
        name,
        "main.rs" | "lib.rs" | "main.py" | "__main__.py" | "main.go" | "index.js" | "index.ts"
    ) {
        "entry"
    } else {
        "file"
    }
}

/// Lowercase words, each followed by its parts if it joins several: `UserService`
/// gives `userservice`, `user` and `service`.
fn words(text: &str) -> impl Iterator<Item = String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .flat_map(|word| {
            let parts = parts(word);
            let joined = parts.len() > 1;
            std::iter::once(word)
                .chain(parts.into_iter().filter(move |_| joined))
                .map(str::to_lowercase)
        })
}

// Split before a capital that follows another kind of letter, and before the
// last capital of a run that starts a word: `HTTPServer` is `HTTP` and `Server`.
fn parts(word: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut previous = None;
    let mut chars = word.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let next = chars.peek().is_some_and(|(_, c)| c.is_lowercase());
        if c.is_uppercase() && previous.is_some_and(|p: char| !p.is_uppercase() || next) {
            out.extend(word.get(start..at));
            start = at;
        }
        previous = Some(c);
    }
    out.extend(word.get(start..));
    out
}

// A named module beats a partial match in a test name or a directory.
fn rank(path: &str, terms: &BTreeSet<String>) -> (usize, &'static str) {
    let name = path.rsplit('/').next().unwrap_or(path);
    let kind = role(path, name);
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let dirs = path.strip_suffix(name).unwrap_or_default();
    let hits = |text: &str| words(text).filter(|w| terms.contains(w)).take(8).count();
    let score = usize::from(terms.contains(&stem.to_lowercase())) * 1000
        + hits(stem) * 100
        + hits(dirs) * 10
        + match kind {
            "manifest" => 3,
            "entry" => 2,
            "test" => 1,
            _ => 0,
        };
    (score, kind)
}

// Cargo builds each file here as a crate of its own, so its modules are beside it.
fn crate_root(dir: &str, name: &str) -> bool {
    matches!(name, "lib.rs" | "main.rs")
        || dir == "src/bin"
        || dir.ends_with("/src/bin")
        || matches!(
            dir.rsplit('/').next(),
            Some("tests" | "benches" | "examples")
        ) && !dir.split('/').any(|part| part == "src")
}

// These are navigation hints, not a parser or dependency resolution. Never
// display an identifier from the source unless the corresponding path exists.
fn links<'a>(path: &str, text: &str, paths: &[&'a str]) -> Vec<&'a str> {
    let (dir, name) = path
        .rsplit_once('/')
        .map_or(("", path), |(dir, name)| (dir, name));
    let mut prefix = if dir.is_empty() {
        String::new()
    } else {
        format!("{dir}/")
    };
    let rust = path.ends_with(".rs");
    if rust && name != "mod.rs" && !crate_root(dir, name) {
        prefix.push_str(name.trim_end_matches(".rs"));
        prefix.push('/');
    }
    let mut found = Vec::new();
    for line in text.lines().take(512) {
        if line.len() > 2048 {
            continue;
        }
        let line = line.trim();
        let candidates = if rust {
            let decl = line
                .split_once("//")
                .map_or(line, |(decl, _)| decl.trim_end());
            let decl = decl
                .strip_prefix("pub ")
                .or_else(|| decl.strip_prefix("pub(crate) "))
                .or_else(|| decl.strip_prefix("pub(super) "))
                .unwrap_or(decl);
            let Some(module) = decl.strip_prefix("mod ").and_then(|s| s.strip_suffix(';')) else {
                continue;
            };
            if !module.chars().all(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            [
                format!("{prefix}{module}.rs"),
                format!("{prefix}{module}/mod.rs"),
            ]
        } else {
            let Some(module) = line
                .strip_prefix("import ")
                .or_else(|| line.strip_prefix("from "))
                .and_then(|s| s.split_whitespace().next())
            else {
                continue;
            };
            let (base, module) = module
                .strip_prefix('.')
                .map_or(("", module), |m| (prefix.as_str(), m));
            if !module.split('.').all(|part| {
                !part.is_empty() && part.chars().all(|c| c.is_alphanumeric() || c == '_')
            }) {
                continue;
            }
            let module = module.replace('.', "/");
            [
                format!("{base}{module}.py"),
                format!("{base}{module}/__init__.py"),
            ]
        };
        for candidate in candidates {
            if let Ok(index) = paths.binary_search(&candidate.as_str())
                && let Some(&target) = paths.get(index)
                && target != path
                && !found.contains(&target)
            {
                found.push(target);
                if found.len() == 3 {
                    return found;
                }
            }
        }
    }
    found
}

impl Project {
    pub fn project_map(&self, query: &str) -> Result<String> {
        let paths = self.tool_paths();
        let terms = words(query).collect();
        let mut ranked: Vec<_> = paths
            .iter()
            .map(|&path| {
                let (score, kind) = rank(path, &terms);
                (Reverse(score), path, kind)
            })
            .collect();
        ranked.sort_unstable();
        let mut out = format!(
            "PROJECT MAP  |  {} eligible files in saved snapshot\n",
            paths.len()
        );
        let mut shown = 0;
        for (_, path, kind) in ranked.into_iter().take(MAX_ROWS) {
            let mut row = format!("  {kind:<10}{}", path_label(Path::new(path)));
            if (path.ends_with(".rs") || path.ends_with(".py"))
                && let Some(text) = self.manifest(path)?
            {
                for (i, target) in links(path, &text, &paths).into_iter().enumerate() {
                    let label = path_label(Path::new(target));
                    if row.len() + label.len() > 1024 {
                        row.push_str(" ...");
                        break;
                    }
                    row.push_str(if i == 0 { " -> " } else { ", " });
                    row.push_str(&label);
                }
            }
            if out.len() + row.len() + 1 + 48 > MAX_BYTES {
                break;
            }
            out.push_str(&row);
            out.push('\n');
            shown += 1;
        }
        if shown < paths.len() {
            out.push_str(&format!(
                "  ... {} more files; use /map WORDS\n",
                paths.len() - shown
            ));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};

    #[test]
    fn project_map_resolves_only_local_modules() -> Result<()> {
        let mut project = Project::default();
        for (path, body) in [
            ("src/parser.rs", "pub mod lexer; // saved\nmod missing;"),
            ("src/parser/lexer/mod.rs", ""),
            (
                "pkg/main.py",
                "from .özet import run\nimport dist.private\nimport external",
            ),
            ("pkg/özet.py", ""),
            ("tests/test_özet.py", "import pkg.main"),
            ("dist/private.py", ""),
            (".hidden.rs", ""),
        ] {
            project
                .0
                .insert(path.into(), (STANDARD.encode(body), false));
        }
        let map = project.project_map("ÖZET")?;
        assert!(
            map.lines()
                .nth(1)
                .is_some_and(|s| s.ends_with("pkg/özet.py")),
            "{map}"
        );
        assert!(map.contains("src/parser.rs -> src/parser/lexer/mod.rs"));
        assert!(map.contains("entry     pkg/main.py -> pkg/özet.py"));
        assert!(map.contains("test      tests/test_özet.py -> pkg/main.py"));
        for absent in ["private", "external", "missing", "hidden"] {
            assert!(!map.contains(absent));
        }
        Ok(())
    }

    fn sample(paths: &[(&str, &str)]) -> Project {
        let mut project = Project::default();
        for (path, body) in paths {
            project
                .0
                .insert((*path).into(), (STANDARD.encode(body), false));
        }
        project
    }

    #[test]
    fn project_map_matches_words_inside_joined_names() -> Result<()> {
        let project = sample(&[
            ("a/index.ts", ""),
            ("src/UserService.ts", ""),
            ("src/HTTPServer.go", ""),
            ("src/userServiceHelper.ts", ""),
            ("webApp/zeta.ts", ""),
        ]);
        let order = |query: &str| -> Result<Vec<String>> {
            let map = project.project_map(query)?;
            Ok(map
                .lines()
                .skip(1)
                .filter_map(|line| line.split_whitespace().nth(1))
                .map(str::to_owned)
                .collect())
        };
        for (query, first) in [
            ("fix the user service", "src/UserService.ts"),
            ("UserService", "src/UserService.ts"),
            ("userservice", "src/UserService.ts"),
            ("helper", "src/userServiceHelper.ts"),
            ("server", "src/HTTPServer.go"),
            ("http", "src/HTTPServer.go"),
            ("app", "webApp/zeta.ts"),
        ] {
            assert_eq!(
                order(query)?.first().map(String::as_str),
                Some(first),
                "{query}"
            );
        }
        assert_eq!(
            order("UserService")?.get(1).map(String::as_str),
            Some("src/userServiceHelper.ts")
        );
        Ok(())
    }

    #[test]
    fn project_map_links_modules_of_rust_crate_roots() -> Result<()> {
        let map = sample(&[
            ("tests/api.rs", "mod common;"),
            ("tests/common/mod.rs", "pub(super) mod server;"),
            ("tests/common/server.rs", ""),
            ("crates/core/benches/speed.rs", "mod data;"),
            ("crates/core/benches/data.rs", ""),
            ("src/bin/tool.rs", "mod args;"),
            ("src/bin/args.rs", ""),
            ("src/parser.rs", "mod args;"),
            ("src/args.rs", ""),
            ("src/tests/case.rs", "mod args;"),
            ("src/tests/args.rs", ""),
        ])
        .project_map("")?;
        for link in [
            "tests/api.rs -> tests/common/mod.rs",
            "tests/common/mod.rs -> tests/common/server.rs",
            "crates/core/benches/speed.rs -> crates/core/benches/data.rs",
            "src/bin/tool.rs -> src/bin/args.rs",
        ] {
            assert!(map.contains(link), "{link}\n{map}");
        }
        // An ordinary module keeps its children in a directory of its own name.
        assert!(!map.contains("src/parser.rs ->"), "{map}");
        assert!(!map.contains("src/tests/case.rs ->"), "{map}");
        Ok(())
    }

    #[test]
    fn project_map_bounds_rows_bytes_and_terminal_text() -> Result<()> {
        let mut project = Project::default();
        assert!(project.project_map("")?.contains("0 eligible files"));
        for n in 0..100 {
            project
                .0
                .insert(format!("path_{n:03}.txt"), Default::default());
        }
        let short = project.project_map("")?;
        assert!(short.contains("76 more files"));
        assert_eq!(short, project.project_map("")?);
        assert!(
            project
                .project_map("099")?
                .lines()
                .nth(1)
                .is_some_and(|s| s.ends_with("path_099.txt"))
        );
        for n in 0..24 {
            project.0.insert(
                format!("{}/case_{n:02}.rs", "Ω".repeat(100)),
                Default::default(),
            );
        }
        project
            .0
            .insert("case\u{202e}.rs".into(), Default::default());
        let long = project.project_map("case")?;
        assert!(!long.contains('\u{202e}'));
        assert!(
            long.len() <= MAX_BYTES && long.contains("more files") && long.lines().count() < 26
        );
        Ok(())
    }
}
