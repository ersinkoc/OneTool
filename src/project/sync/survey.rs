//! Why a project does not fit: a second walk with the import filter that counts
//! entries and reads no file contents.
use super::{MAX_BYTES, MAX_ENTRIES, Only, PROJECT_FILES, Rules, admit, checked_dir, reaches};
use anyhow::{Context, Result};
use std::{
    cmp::Reverse,
    fmt::{Display, Formatter},
    fs,
    path::Path,
    time::{Duration, Instant},
};

/// Stop counting at either bound, so a home directory or a data lake still answers soon.
const ENTRIES: usize = 262_144;
// Tests compare exact totals, also on a slow machine.
const TIME: Duration = Duration::from_secs(if cfg!(test) { 120 } else { 5 });
const ROWS: usize = 8;
/// Leave out rows below this share of every limit, in millionths.
const SHOWN: u64 = 50_000;

/// The project is over an import limit. The default value only marks that fact
/// until `explain` has counted the tree.
#[derive(Debug, Default)]
pub(crate) struct TooLarge {
    total: Size,
    partial: bool,
    part: bool,
    rows: Vec<(String, Size)>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Size {
    files: usize,
    bytes: u64,
    entries: usize,
}

impl Size {
    fn add(&mut self, other: Self) {
        self.files += other.files;
        self.bytes += other.bytes;
        self.entries += other.entries;
    }

    fn fits(&self) -> bool {
        self.files <= PROJECT_FILES && self.bytes <= MAX_BYTES as u64 && self.entries <= MAX_ENTRIES
    }

    /// The share of the tightest limit, in millionths, to rank unlike rows.
    fn weight(&self) -> u64 {
        let share = |n: u64, limit: usize| n.saturating_mul(1_000_000) / limit as u64;
        share(self.files as u64, PROJECT_FILES)
            .max(share(self.bytes, MAX_BYTES))
            .max(share(self.entries as u64, MAX_ENTRIES))
    }
}

struct Survey {
    only: Only,
    rules: Rules,
    seen: usize,
    until: Instant,
    partial: bool,
    rows: Vec<(String, Size)>,
}

impl Survey {
    /// Totals include subdirectories, as in `du`.
    fn walk(&mut self, root: &Path, dir: &Path, prefix: &str) -> Result<Size> {
        checked_dir(dir)?;
        let (mut total, mut own) = (Size::default(), Size::default());
        for entry in fs::read_dir(dir)? {
            if self.seen >= ENTRIES || Instant::now() >= self.until {
                self.partial = true;
                break;
            }
            self.seen += 1;
            let entry = entry?;
            if !reaches(&self.only, prefix, &entry) {
                continue;
            }
            own.entries += 1;
            let Some((relative, meta)) = admit(&mut self.rules, root, prefix, &entry)? else {
                continue;
            };
            if meta.is_dir() {
                let name = format!("{relative}/");
                let size = self.walk(root, &entry.path(), &name)?;
                self.row(name, size);
                total.add(size);
            } else if meta.is_file() {
                let file = Size {
                    files: 1,
                    bytes: meta.len(),
                    entries: 0,
                };
                // A file that takes an eighth of the budget deserves its name.
                if meta.len() >= MAX_BYTES as u64 / 8 {
                    total.add(file);
                    self.row(relative, file);
                } else {
                    own.add(file);
                }
            }
        }
        total.add(own);
        // A directory that is nearly all of its parent only repeats that row.
        self.rows.retain(|(name, size)| {
            let child = name
                .strip_prefix(prefix)
                .and_then(|n| n.strip_suffix('/'))
                .is_some_and(|n| !n.contains('/'));
            prefix.is_empty() || !child || size.weight() * 10 < total.weight() * 9
        });
        if prefix.is_empty() {
            self.row("./*".into(), own);
        }
        Ok(total)
    }

    fn row(&mut self, name: String, size: Size) {
        if size.weight() >= SHOWN {
            self.rows.push((name, size));
        }
    }
}

impl TooLarge {
    pub(super) fn explain(root: &Path, only: &Only) -> Option<anyhow::Error> {
        let mut survey = Survey {
            only: only.clone(),
            rules: Rules::default(),
            seen: 0,
            until: Instant::now() + TIME,
            partial: false,
            rows: Vec::new(),
        };
        let total = survey.walk(root, root, "").context("survey").ok()?;
        let mut rows = survey.rows;
        rows.sort_by(|a, b| (Reverse(a.1.weight()), &a.0).cmp(&(Reverse(b.1.weight()), &b.0)));
        // The tree can shrink between the two walks; then keep the plain limit.
        (!total.fits()).then(|| {
            Self {
                total,
                partial: survey.partial,
                part: !only.is_empty(),
                rows,
            }
            .into()
        })
    }
}

fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Rounded up, so a total just over the limit never reads as the limit itself.
fn mib(bytes: u64) -> String {
    let tenths = bytes.saturating_mul(10).div_ceil(1 << 20);
    format!("{}.{} MiB", tenths / 10, tenths % 10)
}

impl Display for TooLarge {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let limit = format!(
            "The limit is {} files and {} MiB after filtering",
            grouped(PROJECT_FILES),
            MAX_BYTES >> 20
        );
        write!(
            f,
            "{} is too large. ",
            if self.part {
                "the selected part"
            } else {
                "this project"
            }
        )?;
        if self.total.entries == 0 {
            return write!(
                f,
                "{limit}, with at most {} entries scanned. Exclude files with .onetoolignore.",
                grouped(MAX_ENTRIES)
            );
        }
        let at_least = if self.partial { "At least " } else { "" };
        write!(
            f,
            "{at_least}{} eligible files, {}",
            grouped(self.total.files),
            mib(self.total.bytes)
        )?;
        let entries = self.total.entries > MAX_ENTRIES;
        if entries {
            write!(f, ", {} entries scanned", grouped(self.total.entries))?;
        }
        write!(f, ". {limit}")?;
        if entries {
            write!(f, ", with at most {} entries", grouped(MAX_ENTRIES))?;
        }
        writeln!(f, ".")?;
        for (path, size) in self.rows.iter().take(ROWS) {
            write!(
                f,
                "  {:>7} files  {:>10}",
                grouped(size.files),
                mib(size.bytes)
            )?;
            if entries {
                write!(f, "  {:>7} entries", grouped(size.entries))?;
            }
            // Names are project data: quoted, with control characters escaped.
            writeln!(f, "  {path:?}")?;
        }
        if self.rows.len() > ROWS {
            writeln!(f, "  and {} smaller", grouped(self.rows.len() - ROWS))?;
        }
        write!(
            f,
            "Choose what the task needs with --only or .onetoolignore: https://github.com/ersinkoc/OneTool/blob/main/docs/workspace.md#large-projects"
        )
    }
}

impl std::error::Error for TooLarge {}

#[cfg(test)]
mod tests;
