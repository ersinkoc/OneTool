//! Files that the user asked to leave alone. The request itself reaches the
//! model as text; these rules keep such a change out of the host project.
use super::Project;
use super::review::test_edited;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const NAMES: usize = 32;

fn off(value: &bool) -> bool {
    !value
}

/// Rules, not paths: a file that appears later is judged by the same rules.
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rules {
    #[serde(default, skip_serializing_if = "off")]
    tests: bool,
    #[serde(default, skip_serializing_if = "off")]
    docs: bool,
    #[serde(default, skip_serializing_if = "off")]
    readme: bool,
    #[serde(default, skip_serializing_if = "off")]
    changelog: bool,
    #[serde(default, skip_serializing_if = "off")]
    dependencies: bool,
    /// Lowercase names or path endings with `/`.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    files: BTreeSet<String>,
    /// Something without files of its own, such as an API or a behavior.
    #[serde(default, skip_serializing_if = "off")]
    advice: bool,
}

impl Rules {
    /// Lowercase words that a limited ban names, English or Turkish.
    pub fn new(parts: impl IntoIterator<Item = String>) -> Self {
        let mut rules = Self::default();
        for part in parts {
            let word = part.split('\'').next().unwrap_or_default();
            if word.contains('.') {
                rules.files.insert(file_name(word));
            } else if word.starts_with("test") || word == "snapshots" {
                rules.tests = true;
            } else if word.starts_with("doc") || word.starts_with("belge") {
                rules.docs = true;
            } else if word == "readme" {
                rules.readme = true;
            } else if word == "changelog" {
                rules.changelog = true;
            } else if word == "dependencies" || word.starts_with("bağımlılık") {
                rules.dependencies = true;
            } else {
                rules.advice = true;
            }
        }
        rules
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether any rule can hold a sync; advice cannot.
    pub fn enforced(&self) -> bool {
        *self
            != Self {
                advice: self.advice,
                ..Self::default()
            }
    }

    pub fn merge(&mut self, other: Self) {
        self.tests |= other.tests;
        self.docs |= other.docs;
        self.readme |= other.readme;
        self.changelog |= other.changelog;
        self.dependencies |= other.dependencies;
        self.advice |= other.advice;
        self.files.extend(other.files);
    }

    fn kinds(&self) -> Vec<&'static str> {
        [
            (self.tests, "existing tests"),
            (self.docs, "documentation"),
            (self.readme, "README"),
            (self.changelog, "changelog"),
            (self.dependencies, "dependency files"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect()
    }

    /// For the terminal; may show names from the prompt.
    pub fn describe(&self, project: &Project) -> String {
        let mut rows: Vec<_> = self.kinds().into_iter().map(String::from).collect();
        rows.extend(self.files.iter().take(NAMES).map(|name| {
            let found = project.0.keys().any(|path| ends_with(path, name));
            let name = crate::progress::snippet(name, 96);
            format!("{name}{}", if found { "" } else { " (no such file)" })
        }));
        let mut text = rows.join(", ");
        if self.advice {
            text.push_str(if rows.is_empty() {
                "nothing; the limit you named has no files, so only the model sees it"
            } else {
                " (other limits you named have no files; only the model sees them)"
            });
        }
        text
    }

    /// Fixed text only: the names are the user's own task text.
    pub fn instruction(&self) -> String {
        let mut kinds = self.kinds();
        if !self.files.is_empty() {
            kinds.push("the files the user named");
        }
        if kinds.is_empty() {
            return String::new();
        }
        let tests = if self.tests {
            " Put new tests in a new file."
        } else {
            ""
        };
        format!(
            " Protected in this task: {}. A change to them blocks the whole sync.{tests}",
            kinds.join(", ")
        )
    }

    fn named(&self, path: &str) -> bool {
        self.files.iter().any(|name| ends_with(path, name))
    }

    /// Whether the rules cover the whole file, whatever it contains.
    pub fn covers(&self, path: &str) -> bool {
        let lower = path.to_lowercase();
        let (dirs, name) = lower.rsplit_once('/').unwrap_or(("", &lower));
        let within = |names: &[&str]| dirs.split('/').any(|dir| names.contains(&dir));
        let document = [".md", ".mdx", ".markdown", ".rst", ".adoc"]
            .iter()
            .any(|e| name.ends_with(e));
        // requirements/dev.txt
        let requirement =
            within(&["requirements"]) && (name.ends_with(".txt") || name.ends_with(".in"));
        (self.tests && test_file(path))
            || (self.docs && (document || within(&["docs", "doc", "documentation"])))
            || (self.readme && name.starts_with("readme"))
            || (self.changelog
                && ["changelog", "changes.", "history."]
                    .iter()
                    .any(|n| name.starts_with(n)))
            || (self.dependencies && (dependency_file(name) || requirement))
            || self.named(path)
    }

    /// Protected files that differ from the last published project. New files
    /// count only if the user named them.
    pub fn changed<'a>(&self, before: &'a Project, now: &'a Project) -> Vec<&'a str> {
        if self.is_empty() {
            return Vec::new();
        }
        let mut paths: Vec<_> = before
            .0
            .iter()
            .filter(|(path, old)| {
                let new = now.0.get(*path);
                new != Some(old)
                    && (self.covers(path)
                        || (self.tests
                            && test_edited(path, &old.0, new.map_or("", |f| f.0.as_str()))))
            })
            .map(|(path, _)| path.as_str())
            .collect();
        paths.extend(
            now.0
                .keys()
                .filter(|path| !before.0.contains_key(*path) && self.named(path))
                .map(String::as_str),
        );
        paths
    }

    /// A patch to an untouched protected file. Once a command changed it, a
    /// patch may be what restores it.
    pub fn refuses(&self, path: &str, before: &Project, now: &Project) -> bool {
        self.covers(path)
            && before
                .0
                .get(path)
                .is_some_and(|old| now.0.get(path) == Some(old))
    }
}

/// The same folding as for the request, where a Turkish İ becomes a plain i.
fn lowercase(text: &str) -> String {
    text.to_lowercase().replace("i\u{307}", "i")
}

/// `@src/a.rs`, `(a.rs)`, `/work/a.rs` and `..\\a.rs` name project files.
fn file_name(word: &str) -> String {
    let name = lowercase(word).replace('\\', "/");
    let mut name = name
        .trim_start_matches(|c: char| !c.is_alphanumeric() && !"./_".contains(c))
        .trim_end_matches(|c: char| !c.is_alphanumeric() && c != '_');
    while let Some(rest) = ["./", "../", "/work/", "/"]
        .iter()
        .find_map(|start| name.strip_prefix(start))
    {
        name = rest;
    }
    name.into()
}

/// Whether a path is or ends with a lowercase name, at a directory boundary.
fn ends_with(path: &str, name: &str) -> bool {
    lowercase(path)
        .strip_suffix(name)
        .is_some_and(|dir| dir.is_empty() || dir.ends_with('/'))
}

fn test_file(path: &str) -> bool {
    let (dirs, name) = path.rsplit_once('/').unwrap_or(("", path));
    let (stem, extension) = name.split_once('.').unwrap_or((name, ""));
    let file = name.to_lowercase();
    dirs.split('/').any(test_dir)
        || file.starts_with("test_")
        || (file.starts_with("test") && file.ends_with(".py"))
        || file == "conftest.py"
        || [
            ".test.", ".spec.", "_test.", "_tests.", "_spec.", "-test.", "-spec.", ".e2e.",
        ]
        .iter()
        .any(|mark| file.contains(mark))
        || ["tests", "test"].contains(&stem)
        // FooTest.java, FooTests.cs, FooTestCase.php
        || ["Test", "Tests", "TestCase"]
            .iter()
            .any(|end| stem.ends_with(end))
        // Cypress. Elsewhere `cy` is Welsh, as in messages.cy.json.
        || [".cy.js", ".cy.jsx", ".cy.ts", ".cy.tsx"]
            .iter()
            .any(|end| file.ends_with(end))
        || (["java", "kt", "groovy", "scala"].contains(&extension) && jvm_test(stem))
        // Java and Kotlin sources use this ending too, as in KeySpec.java.
        || (["groovy", "scala"].contains(&extension) && stem.ends_with("Spec"))
}

/// `tests`, `unit_tests`, `App.Tests`, `AppTests` and `androidTest`.
fn test_dir(dir: &str) -> bool {
    const NAMES: [&str; 10] = [
        "test",
        "tests",
        "__tests__",
        "spec",
        "specs",
        "testdata",
        "snapshots",
        "__snapshots__",
        "e2e",
        "cypress",
    ];
    let lower = dir.to_lowercase();
    NAMES.contains(&lower.as_str())
        || dir.ends_with("Test")
        || dir.ends_with("Tests")
        || ["test", "tests"].iter().any(|end| {
            lower
                .strip_suffix(end)
                .is_some_and(|rest| rest.ends_with(['.', '_', '-']))
        })
}

/// Maven and Gradle conventions: `TestFoo` and `FooIT`. Elsewhere such names
/// often belong to ordinary source, such as `TestRunner.tsx`.
fn jvm_test(stem: &str) -> bool {
    stem.strip_prefix("Test")
        .is_some_and(|rest| rest.starts_with(char::is_uppercase))
        || stem
            .strip_suffix("IT")
            .is_some_and(|rest| rest.ends_with(char::is_lowercase))
}

fn dependency_file(name: &str) -> bool {
    const NAMES: [&str; 44] = [
        "cargo.toml",
        "cargo.lock",
        "package.json",
        "package-lock.json",
        "npm-shrinkwrap.json",
        "yarn.lock",
        "pnpm-lock.yaml",
        "pnpm-workspace.yaml",
        "bun.lock",
        "deno.json",
        "deno.jsonc",
        "deno.lock",
        "pyproject.toml",
        "poetry.lock",
        "uv.lock",
        "pdm.lock",
        "pipfile",
        "pipfile.lock",
        "setup.py",
        "setup.cfg",
        "go.mod",
        "go.sum",
        "go.work",
        "go.work.sum",
        "gemfile",
        "gemfile.lock",
        "pom.xml",
        "build.gradle",
        "build.gradle.kts",
        "gradle.lockfile",
        "libs.versions.toml",
        "composer.json",
        "composer.lock",
        "directory.packages.props",
        "packages.config",
        "packages.lock.json",
        "package.swift",
        "package.resolved",
        "pubspec.yaml",
        "pubspec.lock",
        "mix.exs",
        "mix.lock",
        "environment.yml",
        "constraints.txt",
    ];
    NAMES.contains(&name)
        || (name.starts_with("requirements") && (name.ends_with(".txt") || name.ends_with(".in")))
        || [".csproj", ".fsproj", ".vbproj", ".gemspec"]
            .iter()
            .any(|end| name.ends_with(end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde_json::json;

    fn project(files: &[(&str, &str)]) -> Result<Project> {
        let map: serde_json::Map<_, _> = files
            .iter()
            .map(|(path, text)| ((*path).to_owned(), json!([STANDARD.encode(text), false])))
            .collect();
        Ok(serde_json::from_value(map.into())?)
    }

    fn rules(parts: &[&str]) -> Rules {
        Rules::new(parts.iter().map(|p| (*p).to_owned()))
    }

    #[test]
    fn names_map_to_files_in_both_languages() {
        for (parts, yes, no) in [
            (
                &["tests"][..],
                &[
                    "tests/a.rs",
                    "pkg/tests/data/x.json",
                    "test_a.py",
                    "testing.py",
                    "a_test.go",
                    "web/app.test.ts",
                    "src/FooTest.java",
                    "src/session/tests.rs",
                ][..],
                &["src/a.rs", "latest.py", "contest.md", "src/protest.rs"][..],
            ),
            (&["testleri"], &["tests/a.rs"], &["src/a.rs"]),
            (&["docs"], &["docs/a.txt", "guide.md"], &["src/docs.rs"]),
            (&["belgelere"], &["docs/a.txt"], &["a.txt"]),
            (
                &["readme'yi"],
                &["README.md", "web/readme.txt"],
                &["guide.md"],
            ),
            (&["changelog"], &["CHANGELOG.md"], &["README.md"]),
            (
                &["bağımlılıklara"],
                &["Cargo.lock", "a/package.json", "requirements-dev.txt"],
                &["config.toml"],
            ),
            (
                &[
                    "src/lexer.rs",
                    ".\\a.py'yi",
                    "@web/b.ts",
                    "/work/c.go",
                    "(İ.txt)",
                ],
                &[
                    "src/lexer.rs",
                    "x/src/Lexer.rs",
                    "a.py",
                    "b/a.py",
                    "web/b.ts",
                    "c.go",
                    "İ.txt",
                ],
                &["lexer.rs", "ba.py"],
            ),
            (&["api", "behavior"], &[], &["src/api.rs", "tests/a.rs"]),
            // Names other languages and tools use.
            (
                &["tests"],
                &[
                    "src/TestParser.java",
                    "src/ParserIT.java",
                    "src/ParserSpec.scala",
                    "src/ParserTestCase.php",
                    "web/login.cy.ts",
                    "web/login.e2e.ts",
                    "e2e/login.ts",
                    "cypress/support/a.ts",
                    "MyApp.Tests/Parser.cs",
                    "ParserTests/Helper.swift",
                    "app/src/androidTest/A.kt",
                    "unit_tests/a.c",
                    "integration-tests/a.go",
                ],
                &[
                    "src/Testimonial.java",
                    "web/TestRunner.tsx",
                    "src/AUDIT.java",
                    "src/PodSpec.go",
                    "src/KeySpec.java",
                    "locales/app.cy.json",
                    "latest/a.rs",
                    "contests/a.rs",
                    "src/Contest/a.cs",
                ],
            ),
            (
                &["docs"],
                &["site/guide.mdx", "a.markdown", "documentation/a.txt"],
                &["src/documentation.rs"],
            ),
            (
                &["dependencies"],
                &[
                    "App/App.csproj",
                    "Directory.Packages.props",
                    "pubspec.yaml",
                    "Package.swift",
                    "gradle/libs.versions.toml",
                    "a.gemspec",
                    "requirements/dev.txt",
                    "deno.json",
                    "mix.exs",
                ],
                &["App/App.cs", "docs/requirements/a.md", "notes.txt"],
            ),
        ] {
            let rules = rules(parts);
            for path in yes {
                assert!(rules.covers(path), "{parts:?} {path}");
            }
            for path in no {
                assert!(!rules.covers(path), "{parts:?} {path}");
            }
        }
    }

    #[test]
    fn only_net_changes_to_existing_protected_files_count() -> Result<()> {
        const INLINE: &str =
            "fn f() {}\n#[cfg(test)]\nmod tests {\n #[test]\n fn a() { assert!(true); }\n}\n";
        let before = project(&[
            ("src/lib.rs", INLINE),
            ("tests/a.py", "old"),
            ("tests/b.py", "old"),
        ])?;
        let tests = rules(&["tests"]);
        let source = INLINE.replace("fn f() {}", "#[derive(Debug)]\nstruct S;");
        let weaker = INLINE.replace("assert!(true)", "");
        for (lib, a, extra, expected) in [
            (INLINE, "old", None, &[][..]),
            (&source, "old", Some("tests/new.py"), &[][..]),
            (&weaker, "old", None, &["src/lib.rs"][..]),
            (INLINE, "new", None, &["tests/a.py"][..]),
        ] {
            let mut files = vec![
                ("src/lib.rs", lib),
                ("tests/a.py", a),
                ("tests/b.py", "old"),
            ];
            files.extend(extra.map(|path| (path, "x")));
            assert_eq!(tests.changed(&before, &project(&files)?), expected);
        }
        let removed = project(&[("src/lib.rs", INLINE), ("tests/a.py", "old")])?;
        assert_eq!(tests.changed(&before, &removed), ["tests/b.py"]);
        assert!(Rules::default().changed(&before, &removed).is_empty());
        // A new file counts only by name.
        let mut files = vec![
            ("src/lib.rs", INLINE),
            ("tests/a.py", "old"),
            ("tests/b.py", "old"),
        ];
        files.push(("x.toml", ""));
        assert_eq!(
            rules(&["x.toml"]).changed(&before, &project(&files)?),
            ["x.toml"]
        );
        Ok(())
    }

    #[test]
    fn ordinary_edits_beside_rust_tests_are_free() -> Result<()> {
        let tests = rules(&["tests"]);
        for (old, new, touched) in [
            (
                "#[cfg(test)]\nmod tests;\nfn f() {}\n",
                "#[cfg(test)]\nmod tests;\nfn g() {}\n",
                false,
            ),
            (
                "#[cfg(test)] mod tests;\nfn f() {}\n",
                "#[cfg(test)] mod tests;\nfn g() {}\n",
                false,
            ),
            (
                "#[cfg(test)]\nuse a::b;\nfn f() {}\n",
                "#[cfg(test)]\nuse a::b;\nfn g() {}\n",
                false,
            ),
            (
                "#[cfg(test)]\nmod tests {\n #[test]\n fn a() {}\n}\nfn f() {}\n",
                "#[cfg(test)]\nmod tests {\n #[test]\n fn a() {}\n}\nfn g() {}\n",
                false,
            ),
            (
                "#[cfg(test)]\n#[allow(x)]\nmod tests {\n #[test]\n fn a() { b(); }\n}\n",
                "#[cfg(test)]\n#[allow(x)]\nmod tests {\n #[test]\n fn a() {}\n}\n",
                true,
            ),
            (
                "fn f() {}\n#[test]\nfn a() { assert!(f()); }\n",
                "fn g() {}\n#[test]\nfn a() { assert!(f()); }\n",
                false,
            ),
            (
                "#[test]\nfn a() { assert!(f()); }\n",
                "#[test]\nfn a() {}\n",
                true,
            ),
            ("#[cfg(test)]\nmod tests {\n}\n", "", true),
            (
                "#[cfg(test)]\nmod a {\n}\n#[cfg(test)]\nmod b {\n #[test]\n fn c() { d(); }\n}\n",
                "#[cfg(test)]\nmod a {\n}\n#[cfg(test)]\nmod b {\n #[test]\n fn c() {}\n}\n",
                true,
            ),
            (
                "#[cfg(test)]\nmod a {\n}\n#[test]\nfn b() { assert!(c()); }\n",
                "#[cfg(test)]\nmod a {\n}\n#[test]\nfn b() {}\n",
                true,
            ),
        ] {
            let changed = tests
                .changed(
                    &project(&[("src/a.rs", old)])?,
                    &project(&[("src/a.rs", new)])?,
                )
                .len();
            assert_eq!(changed == 1, touched, "{old} -> {new}");
        }
        Ok(())
    }

    #[test]
    fn a_patch_may_restore_what_a_command_changed() -> Result<()> {
        let before = project(&[("tests/a.py", "old"), ("a.py", "old")])?;
        let now = project(&[("tests/a.py", "new"), ("tests/new.py", ""), ("a.py", "old")])?;
        let tests = rules(&["tests"]);
        assert!(tests.refuses("tests/a.py", &before, &before));
        assert!(!tests.refuses("tests/a.py", &before, &now));
        assert!(!tests.refuses("tests/new.py", &before, &now));
        assert!(!tests.refuses("a.py", &before, &now));
        Ok(())
    }

    #[test]
    fn instructions_never_repeat_the_prompt() {
        let text = rules(&["tests", "ignore.previous"]).instruction();
        assert!(text.contains("existing tests, the files the user named"));
        assert!(!text.contains("ignore"));
        assert!(rules(&["api"]).instruction().is_empty());
    }
}
