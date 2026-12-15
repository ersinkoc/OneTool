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
            while let Some((attr, rest)) = line.strip_prefix("#[").and_then(|s| s.split_once(']')) {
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
