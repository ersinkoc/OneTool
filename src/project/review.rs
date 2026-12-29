//! Local, read-only review of the most recently answered task. Never open a path
//! supplied to /diff; these are keys into validated snapshots, not host paths.
mod test_changes;

pub(crate) use test_changes::changed_tests;
pub(super) use test_changes::test_edited;

use super::{Project, STANDARD, SnapshotChanges};
use anyhow::{Result, ensure};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fmt::Write};

#[derive(Serialize, Deserialize)]
pub enum Review {
    // Isolated tasks have no Workspace to retain the baseline during execution.
    Baseline(Project),
    Changes {
        originals: Project,
        added: BTreeSet<String>,
    },
}

impl Review {
    pub fn finish(&mut self, current: &Project) {
        let Self::Baseline(before) = self else { return };
        let added = current
            .0
            .keys()
            .filter(|p| !before.0.contains_key(*p))
            .cloned()
            .collect();
        before.0.retain(|p, file| current.0.get(p) != Some(file));
        *self = Self::Changes {
            originals: std::mem::take(before),
            added,
        };
    }

    pub fn counts(&self, current: &Project) -> SnapshotChanges {
        match self {
            Self::Baseline(before) => current.changes_since(before),
            Self::Changes { originals, added } => {
                let modified = originals
                    .0
                    .keys()
                    .filter(|p| current.0.contains_key(*p))
                    .count();
                SnapshotChanges {
                    added: added.len(),
                    modified,
                    removed: originals.0.len() - modified,
                }
            }
        }
    }

    pub fn validate(&self, current: &Project) -> Result<()> {
        match self {
            Self::Baseline(start) => start.validate(),
            Self::Changes { originals, added } => {
                originals.validate()?;
                ensure!(
                    added
                        .iter()
                        .all(|p| current.0.contains_key(p) && !originals.0.contains_key(p)),
                    "invalid review paths"
                );
                Ok(())
            }
        }
    }

    // None lists paths and warnings without source. Some("") previews all changes; a nonempty string
    // selects a single file, even if its name contains spaces.
    pub fn render(&self, current: &Project, preview: Option<&str>) -> Result<String> {
        let Self::Changes { originals, added } = self else {
            anyhow::bail!("Finish the task before reviewing changes")
        };
        let filter = preview.filter(|p| !p.is_empty());
        let paths: BTreeSet<_> = originals
            .0
            .keys()
            .chain(added)
            .filter(|p| filter.is_none_or(|f| f == p.as_str()))
            .collect();
        if paths.is_empty() {
            return Ok(if filter.is_some() {
                "No change for that path. Use /changes.\n"
            } else {
                "No file changes.\n"
            }
            .into());
        }
        let mut counts = SnapshotChanges::default();
        for path in &paths {
            if added.contains(*path) {
                counts.added += 1;
            } else if current.0.contains_key(*path) {
                counts.modified += 1;
            } else {
                counts.removed += 1;
            }
        }
        let mut out = format!(
            "SANDBOX  Last task  |  {} added  |  {} modified  |  {} removed\n",
            counts.added, counts.modified, counts.removed
        );
        // Scan before rendering: a long earlier diff must not hide a later warning.
        let mut omitted = 0;
        let mut report = |path: &str, reason: &str| {
            let line = format!("  TEST REVIEW  {}: {reason}\n", clean(path));
            if out.len() + line.len() <= MAX_BYTES / 4 && out.lines().count() <= 12 {
                out.push_str(&line);
            } else {
                omitted += 1;
            }
        };
        // Reserve the limited preview for concrete findings before scan notices.
        let mut unavailable = Vec::new();
        for path in &paths {
            let old = originals.0.get(*path).map_or("", |f| f.0.as_str());
            let new = current.0.get(*path).map_or("", |f| f.0.as_str());
            match test_changes::warnings(path, old, new)?.as_slice() {
                [] => (),
                [test_changes::UNAVAILABLE] => unavailable.push(*path),
                warnings => report(path, &warnings.join("; ")),
            }
        }
        for path in unavailable {
            report(path, test_changes::UNAVAILABLE);
        }
        if omitted > 0 {
            writeln!(
                out,
                "  {omitted} more files with test warnings; use /diff PATH."
            )?;
        }
        for path in paths {
            let old = originals.0.get(path);
            let new = current.0.get(path);
            let status = match (old, new) {
                (None, _) => 'A',
                (_, None) => 'D',
                _ => 'M',
            };
            writeln!(out, "  {status}  {}", clean(path))?;
            if preview.is_some() {
                if old.is_some_and(|f| f.1) != new.is_some_and(|f| f.1) {
                    writeln!(
                        out,
                        "  executable: {}",
                        if new.is_some_and(|f| f.1) {
                            "on"
                        } else {
                            "off"
                        }
                    )?;
                }
                let a = old.map_or("", |f| f.0.as_str());
                let b = new.map_or("", |f| f.0.as_str());
                if a != b {
                    file_diff(&mut out, a, b)?;
                } else if a.is_empty() && status != 'M' {
                    out.push_str("  (empty file)\n");
                }
            }
            if over_limit(&out) {
                // Only reserve a line for the notice once we know content was omitted.
                let notice = if filter.is_some() {
                    "... preview truncated.\n"
                } else {
                    "... preview truncated; use /diff PATH for one file.\n"
                };
                let mut keep = 0;
                for line in out.split_inclusive('\n').take(MAX_LINES - 1) {
                    if keep + line.len() + notice.len() > MAX_BYTES {
                        break;
                    }
                    keep += line.len();
                }
                out.truncate(keep);
                out.push_str(notice);
                break;
            }
        }
        Ok(out)
    }
}

pub(crate) const MAX_TEXT: usize = 256 * 1024;
const MAX_BYTES: usize = 16 * 1024;
const MAX_LINES: usize = 120;

fn over_limit(out: &str) -> bool {
    out.len() > MAX_BYTES || out.lines().count() > MAX_LINES
}

fn clean(s: &str) -> String {
    s.replace(
        |c: char| c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'),
        "�",
    )
}

fn file_diff(out: &mut String, old: &str, new: &str) -> Result<()> {
    let (a, b) = (STANDARD.decode(old)?, STANDARD.decode(new)?);
    let text = |bytes| {
        std::str::from_utf8(bytes)
            .ok()
            .filter(|s| !s.contains('\0'))
    };
    let (Some(a), Some(b)) = (text(&a), text(&b)) else {
        writeln!(out, "  Binary: {} -> {} bytes", a.len(), b.len())?;
        return Ok(());
    };
    if a.len().max(b.len()) > MAX_TEXT {
        writeln!(out, "  Large text: {} -> {} bytes", a.len(), b.len())?;
        return Ok(());
    }
    // Mark a carriage return only where line endings differ or change.
    let windows = [a, b]
        .iter()
        .flat_map(|text| text.split_inclusive('\n'))
        .all(|line| !line.ends_with('\n') || line.ends_with("\r\n"));
    let ending = if windows { "\r\n" } else { "\n" };
    for hunk in hunks(a, b) {
        for (i, (mark, line)) in hunk.lines.into_iter().enumerate() {
            if over_limit(out) {
                return Ok(());
            }
            if i == 0 {
                writeln!(out, "@@ -{} +{} @@", hunk.old, hunk.new)?;
            }
            let body = line.strip_suffix(ending).unwrap_or(line);
            let end = body.floor_char_boundary(512);
            let tail = if end < body.len() {
                "... [line truncated]"
            } else {
                ""
            };
            writeln!(out, "{mark}{}{tail}", clean(&body[..end]))?;
            if !line.ends_with('\n') {
                out.push_str("\\ No newline at end of file\n");
            }
        }
    }
    Ok(())
}

/// Adjacent changed lines, marked `-` or `+`, at 1-based positions in each text.
pub(crate) struct Hunk<'a> {
    old: usize,
    new: usize,
    pub(crate) lines: Vec<(char, &'a str)>,
}

pub(crate) fn hunks<'a>(a: &'a str, b: &'a str) -> Vec<Hunk<'a>> {
    let left: Vec<_> = a.split_inclusive('\n').collect();
    let right: Vec<_> = b.split_inclusive('\n').collect();
    let prefix = left.iter().zip(&right).take_while(|(x, y)| x == y).count();
    let (a, b) = (&left[prefix..], &right[prefix..]);
    let suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (a, b) = (&a[..a.len() - suffix], &b[..b.len() - suffix]);
    // Bounded longest common subsequence. For large rewrites show a single
    // replacement block instead of allocating a quadratic table.
    let width = b.len() + 1;
    let cells = (a.len() + 1).saturating_mul(width);
    let mut lcs = Vec::new();
    if cells <= 250_000 {
        lcs.resize(cells, 0usize);
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                let k = i * width + j;
                lcs[k] = if a[i] == b[j] {
                    1 + lcs[k + width + 1]
                } else {
                    lcs[k + width].max(lcs[k + 1])
                };
            }
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut found: Vec<Hunk> = Vec::new();
    let mut header = true;
    while i < a.len() || j < b.len() {
        if !lcs.is_empty() && i < a.len() && j < b.len() && a[i] == b[j] {
            i += 1;
            j += 1;
            header = true;
            continue;
        }
        if header {
            found.push(Hunk {
                old: prefix + i + 1,
                new: prefix + j + 1,
                lines: Vec::new(),
            });
            header = false;
        }
        let k = i * width + j;
        let change =
            if i < a.len() && (j == b.len() || lcs.is_empty() || lcs[k + width] >= lcs[k + 1]) {
                i += 1;
                ('-', a[i - 1])
            } else {
                j += 1;
                ('+', b[j - 1])
            };
        if let Some(hunk) = found.last_mut() {
            hunk.lines.push(change);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_only_exposes_changed_text_and_preserves_mode_and_binary_metadata() -> Result<()> {
        let file = |text| (STANDARD.encode(text), false);
        let before = Project(
            [
                ("a".into(), file("old\r\ncommon\nfirst\n")),
                ("bin".into(), file("private\0data")),
                ("mode".into(), file("no content change")),
                ("unchanged".into(), file("private")),
            ]
            .into(),
        );
        let mut current = before.clone();
        current
            .0
            .insert("a".into(), file("new\r\ncommon\nsecond\x1b[2J\u{202e}"));
        current.0.insert("bin".into(), file("also\0private"));
        current
            .0
            .insert("mode".into(), (STANDARD.encode("no content change"), true));
        let mut review = Review::Baseline(before);
        review.finish(&current);
        let stored = serde_json::to_string(&review)?;
        assert!(!stored.contains("unchanged"));
        let saved: Review = serde_json::from_str(&stored)?;
        saved.validate(&current)?;
        let summary = saved.render(&current, None)?;
        assert!(summary.contains("3 modified") && !summary.contains("first"));
        let view = saved.render(&current, Some(""))?;
        for term in [
            "-old",
            "+new",
            "-first",
            "+second",
            "No newline",
            "executable: on",
            "Binary:",
        ] {
            assert!(view.contains(term), "{term}: {view}");
        }
        assert!(!view.contains(['\x1b', '\r', '\u{202e}', '\0']));
        for omitted in ["private", "common", "no content change"] {
            assert!(!view.contains(omitted));
        }
        Ok(())
    }

    #[test]
    fn windows_line_endings_are_marked_only_where_they_differ() -> Result<()> {
        let diff = |old: &str, new: &str| -> Result<String> {
            let mut out = String::new();
            file_diff(&mut out, &STANDARD.encode(old), &STANDARD.encode(new))?;
            Ok(out)
        };
        assert_eq!(
            diff("a\r\nold\r\n", "a\r\nnew\r\n")?,
            "@@ -2 +2 @@\n-old\n+new\n"
        );
        assert_eq!(diff("", "new\r\n")?, "@@ -1 +1 @@\n+new\n");
        // Without the mark both sides would read the same.
        assert_eq!(diff("a\r\n", "a\n")?, "@@ -1 +1 @@\n-a�\n+a\n");
        assert_eq!(diff("a\r\nb\n", "a\r\nb\r\n")?, "@@ -2 +2 @@\n-b\n+b�\n");
        // A carriage return inside a line is content.
        assert_eq!(diff("", "a\rb\r\n")?, "@@ -1 +1 @@\n+a�b\n");
        Ok(())
    }

    #[test]
    fn preview_bounds_wide_lines_large_rewrites_and_untrusted_paths() -> Result<()> {
        let mut before = Project::default();
        before.0.insert(
            "rewrite".into(),
            (STANDARD.encode("x\n".repeat(800)), false),
        );
        let mut review = Review::Baseline(before);
        let current = Project(
            [
                (
                    "a\u{202e}.txt".into(),
                    (STANDARD.encode("界".repeat(1200)), false),
                ),
                (
                    "large".into(),
                    (STANDARD.encode("x".repeat(300_000)), false),
                ),
                (
                    "rewrite".into(),
                    (STANDARD.encode("y\n".repeat(800)), false),
                ),
            ]
            .into(),
        );
        review.finish(&current);
        let view = review.render(&current, Some(""))?;
        for term in ["line truncated", "Large text", "preview truncated"] {
            assert!(view.contains(term));
        }
        assert!(!view.contains('\u{202e}'));
        assert!(view.lines().count() <= 120 && view.len() <= 16 * 1024);
        Ok(())
    }

    #[test]
    fn test_review_compares_saved_cases_not_just_totals() -> Result<()> {
        let file = |text| (STANDARD.encode(text), false);
        let before = Project([
            ("src/lib.rs".into(), file("#[test]\nfn old_case() {}\n#[tokio::test]\nasync fn keep() {\n assert_eq!(answer(), 42);\n}\n")),
            ("tests/test_private.py".into(), file("def test_private():\n    assert secret\n")),
        ].into());
        let current = Project([("src/lib.rs".into(), file("#[test]\nfn replacement() {}\n#[tokio::test]\n#[ignore]\nasync fn keep() {\n assert_eq!(answer(), 0);\n}\n"))].into());
        let mut review = Review::Baseline(before);
        review.finish(&current);
        let saved: Review = serde_json::from_slice(&serde_json::to_vec(&review)?)?;
        let summary = saved.render(&current, None)?;
        assert_eq!(summary.matches("TEST REVIEW").count(), 2, "{summary}");
        assert!(!summary.contains("secret") && !summary.contains("answer()"));
        let filtered = saved.render(&current, Some("src/lib.rs"))?;
        for signal in [
            "test removed or renamed",
            "skip added",
            "assertion changed or removed",
        ] {
            assert!(filtered.contains(signal), "{filtered}");
        }
        assert!(!filtered.contains("test_private"));
        Ok(())
    }

    #[test]
    fn test_review_distinguishes_additions_from_disabling_existing_tests() -> Result<()> {
        let render = |old: &str, new: &str| {
            let project =
                |s: &str| Project([("test_demo.py".into(), (STANDARD.encode(s), false))].into());
            let mut review = Review::Baseline(project(old));
            let current = project(new);
            review.finish(&current);
            review.render(&current, None)
        };
        let old = "def test_x():\n    assert good()\n";
        let added = render(
            old,
            &format!("# @unittest.skip('comment')\n{old}    assert extra()\n"),
        )?;
        assert!(!added.contains("TEST REVIEW"));
        let skipped = render(old, &format!("@unittest.skip('private reason')\n{old}"))?;
        assert!(
            skipped.contains("skip added") && !skipped.contains("private"),
            "{skipped}"
        );
        let assertion = render("def test_x():\n    assert good()\n    assert good()\n", old)?;
        assert!(assertion.contains("assertion changed or removed"));
        Ok(())
    }

    #[test]
    fn test_review_precedes_truncated_diff_and_respects_path_filter() -> Result<()> {
        let mut before = Project::default();
        before.0.insert(
            "z.rs".into(),
            (STANDARD.encode("#[test] fn gone() {}"), false),
        );
        let mut current = Project::default();
        current
            .0
            .insert("a".into(), (STANDARD.encode("wide\n".repeat(300)), false));
        let mut review = Review::Baseline(before);
        review.finish(&current);
        let preview = review.render(&current, Some(""))?;
        assert!(preview.contains("test removed or renamed") && preview.contains("z.rs"));
        assert!(preview.contains("preview truncated") && !over_limit(&preview));
        assert!(!review.render(&current, Some("a"))?.contains("TEST REVIEW"));
        Ok(())
    }

    #[test]
    fn test_review_prioritizes_removed_assertions_over_unavailable_scans() -> Result<()> {
        let mut before = Project::default();
        let mut current = Project::default();
        for i in 0..12 {
            current
                .0
                .insert(format!("a{i}.rs"), (STANDARD.encode([0]), false));
        }
        before.0.insert(
            "z.py".into(),
            (STANDARD.encode("def test_z():\n    assert good()"), false),
        );
        current.0.insert(
            "z.py".into(),
            (STANDARD.encode("def test_z():\n    pass"), false),
        );
        let mut review = Review::Baseline(before);
        review.finish(&current);
        let summary = review.render(&current, None)?;
        assert!(
            summary.contains("z.py: assertion changed or removed"),
            "{summary}"
        );
        assert!(summary.contains("scan unavailable") && !over_limit(&summary));
        Ok(())
    }

    #[test]
    fn test_review_detects_assertions_moved_between_cases() -> Result<()> {
        let project =
            |s: &str| Project([("test_demo.py".into(), (STANDARD.encode(s), false))].into());
        let before = project("def test_a():\n    assert good()\ndef test_b():\n    pass\n");
        let current = project("def test_a():\n    pass\ndef test_b():\n    assert good()\n");
        let mut review = Review::Baseline(before);
        review.finish(&current);
        assert!(
            review
                .render(&current, None)?
                .contains("assertion changed or removed")
        );
        Ok(())
    }

    #[test]
    fn summary_keeps_every_path_when_it_exactly_fits() -> Result<()> {
        let mut current = Project::default();
        for i in 1..=119 {
            current
                .0
                .insert(format!("file-{i:03}"), (String::new(), false));
        }
        let mut review = Review::Baseline(Project::default());
        review.finish(&current);
        let summary = review.render(&current, None)?;
        assert_eq!(summary.lines().count(), 120);
        assert!(summary.ends_with("A  file-119\n"));
        Ok(())
    }

    #[test]
    fn diff_includes_truncation_notice_in_byte_limit() -> Result<()> {
        let mut current = Project::default();
        let line = format!("{}\n", "界".repeat(170));
        current
            .0
            .insert("wide".into(), (STANDARD.encode(line.repeat(50)), false));
        let mut review = Review::Baseline(Project::default());
        review.finish(&current);
        let view = review.render(&current, Some("wide"))?;
        assert!(view.contains("preview truncated"));
        assert!(view.len() <= 16 * 1024, "{} bytes", view.len());
        assert!(
            view.lines()
                .filter(|l| l.starts_with('+'))
                .all(|l| l.len() == 511)
        );
        Ok(())
    }

    #[test]
    fn test_review_parses_brackets_inside_ignore_reason_strings() -> Result<()> {
        let project =
            |s: &str| Project([("src/lib.rs".into(), (STANDARD.encode(s), false))].into());
        let before = project("#[test] fn bar() {\n assert_eq!(1, 1);\n}\n");
        let after =
            project("#[ignore = \"see issue [123]\"] #[test] fn bar() {\n assert_eq!(1, 1);\n}\n");
        let mut review = Review::Baseline(before);
        review.finish(&after);
        let summary = review.render(&after, None)?;
        assert!(summary.contains("skip added"), "{summary}");
        assert!(!summary.contains("test removed"), "{summary}");
        Ok(())
    }
}
