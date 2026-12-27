//! Line-based review hints, not verification evidence. Never return source text.
use super::{MAX_TEXT, STANDARD};
use anyhow::Result;
use base64::Engine;
use std::collections::BTreeMap;

#[derive(Default)]
struct Signals<'a> {
    cases: BTreeMap<&'a str, usize>,
    skips: BTreeMap<&'a str, usize>,
    assertions: BTreeMap<(&'a str, &'a str), usize>,
}

// A replacement test or the loss of a duplicate assertion can leave totals or
// the set of unique lines unchanged. Compare occurrence counts per key.
fn lost<K: Ord>(before: &BTreeMap<K, usize>, after: &BTreeMap<K, usize>) -> bool {
    before
        .iter()
        .any(|(key, n)| after.get(key).copied().unwrap_or(0) < *n)
}

pub(super) const UNAVAILABLE: &str = "scan unavailable (large or binary file)";

pub(super) fn warnings(path: &str, old: &str, new: &str) -> Result<Vec<&'static str>> {
    let rust = path.ends_with(".rs");
    if !(rust || path.ends_with(".py")) || old == new {
        return Ok(Vec::new());
    }
    let unavailable = || vec![UNAVAILABLE];
    if old.len().max(new.len()) > MAX_TEXT.div_ceil(3) * 4 {
        return Ok(unavailable());
    }
    let (a, b) = (STANDARD.decode(old)?, STANDARD.decode(new)?);
    let text = |bytes| {
        std::str::from_utf8(bytes)
            .ok()
            .filter(|s| s.len() <= MAX_TEXT && !s.contains('\0'))
    };
    let (Some(a), Some(b)) = (text(&a), text(&b)) else {
        return Ok(unavailable());
    };
    let before = scan(a, rust);
    let after = scan(b, rust);
    let mut warnings = Vec::new();
    if lost(&before.cases, &after.cases) {
        warnings.push("test removed or renamed");
    }
    if lost(&after.skips, &before.skips) {
        warnings.push("skip added");
    }
    if lost(&before.assertions, &after.assertions) {
        warnings.push("assertion changed or removed");
    }
    Ok(warnings)
}

// `before` may contain only Review::Changes originals after publication.
// Compare contents, not mode bits, and never select a newly created file.
pub(crate) fn changed_tests<'a>(
    before: &'a super::Project,
    current: &super::Project,
) -> Result<Vec<&'a str>> {
    let mut paths = Vec::new();
    for (path, (old, _)) in &before.0 {
        let rust = path.ends_with(".rs");
        if !(rust || path.ends_with(".py")) {
            continue;
        }
        let new = current.0.get(path).map_or("", |f| f.0.as_str());
        if old == new {
            continue;
        }
        let a = STANDARD.decode(old)?;
        let b = STANDARD.decode(new)?;
        let dedicated = if rust {
            path.starts_with("tests/") || path.contains("/tests/")
        } else {
            path.rsplit('/')
                .next()
                .is_some_and(|s| s.starts_with("test"))
        };
        let (Ok(a), Ok(b)) = (std::str::from_utf8(&a), std::str::from_utf8(&b)) else {
            paths.push(path.as_str());
            continue;
        };
        if dedicated || inline_changed(a, b, rust) {
            paths.push(path.as_str());
        }
    }
    Ok(paths)
}

/// Every inline `#[cfg(test)]` module with its body, up to the brace that
/// closes it. `mod tests;` only points to another file.
fn test_modules(text: &str) -> Vec<Vec<&str>> {
    let lines: Vec<_> = text.lines().collect();
    let opens = |line: &str| {
        let line = line
            .trim_start()
            .trim_start_matches("#[cfg(test)]")
            .trim_start();
        let item = line
            .strip_prefix("pub(crate) ")
            .or(line.strip_prefix("pub "))
            .unwrap_or(line);
        item.starts_with("mod ") && item.contains('{')
    };
    let mut modules = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim_start();
        let starts = line.starts_with("#[cfg(test)]")
            && (opens(line)
                || lines[i + 1..]
                    .iter()
                    .find(|line| !line.trim_start().starts_with("#["))
                    .is_some_and(|line| opens(line)));
        if !starts {
            i += 1;
            continue;
        }
        let indent = lines[i].len() - line.len();
        // Without a clear end the rest of the file counts as the module.
        let end = (i + 1..lines.len())
            .find(|&n| lines[n].len() == indent + 1 && lines[n].trim_start() == "}")
            .unwrap_or(lines.len() - 1);
        modules.push(lines[i..=end].to_vec());
        i = end + 1;
    }
    modules
}

/// Whether an edit to a source file touched the tests inside it. Inline Rust
/// test modules must stay the same, and nowhere may a test, skip or assertion
/// get lost. What cannot be read counts as touched.
pub(crate) fn test_edited(path: &str, old: &str, new: &str) -> bool {
    let rust = path.ends_with(".rs");
    if !(rust || path.ends_with(".py")) || old == new {
        return false;
    }
    let decode = |data: &str| {
        let bytes = STANDARD.decode(data).ok()?;
        String::from_utf8(bytes).ok()
    };
    let Some((old_text, new_text)) = decode(old).zip(decode(new)) else {
        return true;
    };
    if rust {
        // A module that is only new takes nothing away.
        let now = test_modules(&new_text);
        if !test_modules(&old_text).iter().all(|m| now.contains(m)) {
            return true;
        }
    }
    let marks = if rust { "#[test]" } else { "def test" };
    if old.len().max(new.len()) > MAX_TEXT.div_ceil(3) * 4 {
        return old_text.contains(marks);
    }
    let (before, after) = (scan(&old_text, rust), scan(&new_text, rust));
    lost(&before.cases, &after.cases)
        || lost(&after.skips, &before.skips)
        || lost(&before.assertions, &after.assertions)
}

fn inline_changed(old: &str, new: &str, rust: bool) -> bool {
    // Never restore a mixed source file. Avoid flagging an appended API or
    // implementation-only changes preceding the same test/attribute block.
    if rust
        && old.ends_with('\n')
        && new.strip_prefix(old).is_some_and(|suffix| {
            suffix.lines().map(str::trim).all(|line| {
                line.is_empty()
                    || (line.starts_with("pub fn ") && line.find('}') == line.len().checked_sub(1))
            })
        })
    {
        return false;
    }
    let start = |text: &str| {
        text.lines().position(|line| {
            if rust {
                line.contains("#[")
            } else {
                let line = line.trim_start();
                line.starts_with('@') || line.starts_with("def test")
            }
        })
    };
    if let (Some(i), Some(j)) = (start(old), start(new))
        && old.lines().skip(i).eq(new.lines().skip(j))
    {
        return false;
    }
    if old.len() > MAX_TEXT {
        // Bound scan's per-case maps without treating every large source
        // file as a test target.
        return old.contains(if rust { "#[" } else { "def test" });
    }
    !scan(old, rust).cases.is_empty() || (rust && old.contains("#[test]"))
}

fn split_attribute(text: &str) -> Option<(&str, &str)> {
    let mut quoted = false;
    let mut escaped = false;
    for (i, ch) in text.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if quoted {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                quoted = false;
            }
            continue;
        }
        match ch {
            '"' => quoted = true,
            ']' => return Some((&text[..i], &text[i + 1..])),
            _ => (),
        }
    }
    None
}

fn scan(text: &str, rust: bool) -> Signals<'_> {
    let mut signals = Signals::default();
    let mut test_attribute = false;
    let mut case = None;
    for mut line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with(if rust { "//" } else { "#" }) {
            continue;
        }
        if rust {
            // Stacked attributes may share a line with the function.
            while let Some((attr, rest)) = line.strip_prefix("#[").and_then(split_attribute) {
                let kind = attr.split(['(', '=']).next().unwrap_or_default().trim();
                test_attribute |= kind == "test" || kind.ends_with("::test");
                if kind == "ignore" {
                    *signals.skips.entry(attr).or_default() += 1;
                }
                line = rest.trim_start();
            }
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
        } else if [
            "@unittest.skip",
            "@skip",
            "self.skipTest(",
            "raise unittest.SkipTest",
            "@pytest.mark.skip",
            "pytest.skip(",
        ]
        .iter()
        .any(|prefix| line.starts_with(prefix))
        {
            *signals.skips.entry(line).or_default() += 1;
        }
        let declaration = line.strip_prefix("pub ").unwrap_or(line);
        let declaration = declaration.strip_prefix("async ").unwrap_or(declaration);
        if let Some((name, _)) = declaration
            .strip_prefix(if rust { "fn " } else { "def " })
            .and_then(|s| s.split_once('('))
        {
            let is_test = if rust {
                test_attribute
            } else {
                name.starts_with("test")
            };
            case = is_test.then(|| name.trim());
            if let Some(name) = case {
                *signals.cases.entry(name).or_default() += 1;
            }
        }
        test_attribute = false;
        let Some(name) = case else { continue };
        let assertion = if rust {
            ["assert!", "assert_eq!", "assert_ne!"]
                .iter()
                .any(|marker| line.contains(marker))
        } else {
            let body = declaration
                .strip_prefix("def ")
                .and_then(|s| s.split_once(':'))
                .map_or(line, |(_, body)| body.trim_start());
            body.starts_with("self.assert")
                || body.starts_with("assert ")
                || body.starts_with("assert(")
        };
        if assertion {
            *signals.assertions.entry((name, line)).or_default() += 1;
        }
    }
    signals
}
