//! Metadata only. Never load a session, claim its lock, or descend into exports.
use super::valid_name;
use anyhow::{Result, ensure};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

const MAX_ENTRIES: usize = 16_384;
const MAX_ROWS: usize = 100;

#[cfg(test)]
mod tests;

fn plain(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false; // Includes directory junctions.
        }
    }
    !meta.is_symlink()
}

fn numbered(name: &str, prefix: &str) -> bool {
    let Some(n) = name
        .strip_prefix(prefix)
        .and_then(|s| s.strip_suffix(".json"))
    else {
        return false;
    };
    n.parse::<u64>().is_ok_and(|value| value.to_string() == n)
}

#[derive(Default)]
struct Usage {
    checkpoint: u64,
    history: (u128, usize),
    backups: (u128, usize),
    journals: (u128, usize),
    partial: bool,
}

impl Usage {
    fn total(&self) -> u128 {
        u128::from(self.checkpoint) + self.history.0 + self.backups.0 + self.journals.0
    }
}

fn measure(dir: &Path, remaining: &mut usize) -> io::Result<Option<Usage>> {
    let directory = dir.symlink_metadata()?;
    if !directory.is_dir() || !plain(&directory) {
        return Ok(None);
    }
    let state = dir.join("state.json").symlink_metadata()?;
    if !state.is_file() || !plain(&state) {
        return Ok(None);
    }
    let mut usage = Usage {
        checkpoint: state.len(),
        ..Usage::default()
    };
    for item in fs::read_dir(dir)? {
        if *remaining == 0 {
            usage.partial = true;
            break;
        }
        *remaining -= 1;
        let entry = item?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let bucket = if numbered(name, "history-") {
            &mut usage.history
        } else if numbered(name, "before-") || numbered(name, "prior-") {
            &mut usage.backups
        } else if numbered(name, "publish-") || numbered(name, "restore-") {
            &mut usage.journals
        } else {
            continue;
        };
        // DirEntry::metadata does not follow symbolic links.
        match entry.metadata() {
            Ok(meta) if meta.is_file() && plain(&meta) => {
                bucket.0 += u128::from(meta.len());
                bucket.1 += 1;
            }
            _ => usage.partial = true,
        }
    }
    Ok(Some(usage))
}

pub(super) fn report(root: &Path, arg: &str, out: &mut impl Write) -> Result<()> {
    ensure!(arg.is_empty() || valid_name(arg), "usage: /storage [NAME]");
    let safe_root = match root.symlink_metadata() {
        Ok(meta) => meta.is_dir() && plain(&meta),
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(e.into()),
    };
    ensure!(safe_root, "Session storage unavailable.");
    let mut remaining = MAX_ENTRIES;
    let mut names = Vec::new();
    let mut partial = false;
    if arg.is_empty() {
        for item in fs::read_dir(root)? {
            if remaining == 0 {
                partial = true;
                break;
            }
            remaining -= 1;
            let entry = item?;
            if let Some(name) = entry
                .file_name()
                .to_str()
                .and_then(|s| s.strip_prefix("session-"))
                && valid_name(name)
                && entry.file_type()?.is_dir()
            {
                names.push(name.to_owned());
            }
        }
        names.sort_unstable();
    } else {
        names.push(arg.to_owned());
    }

    writeln!(out, "STORAGE  |  logical bytes, read-only")?;
    let mut rows = 0;
    let mut total = 0;
    for name in names {
        if rows == MAX_ROWS || remaining == 0 {
            partial = true;
            break;
        }
        match measure(&root.join(format!("session-{name}")), &mut remaining) {
            Ok(Some(usage)) => {
                let mark = if usage.partial { " (partial)" } else { "" };
                writeln!(out, "  {name}  |  {} B{mark}", usage.total())?;
                if !arg.is_empty() {
                    writeln!(out, "  Checkpoint: {} B", usage.checkpoint)?;
                    writeln!(
                        out,
                        "  History: {} B ({})",
                        usage.history.0, usage.history.1
                    )?;
                    writeln!(
                        out,
                        "  Backups: {} B ({})",
                        usage.backups.0, usage.backups.1
                    )?;
                    writeln!(
                        out,
                        "  Journals: {} B ({})",
                        usage.journals.0, usage.journals.1
                    )?;
                }
                partial |= usage.partial;
                total += usage.total();
                rows += 1;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Ok(None) | Err(_) => partial = true,
        }
    }
    if partial {
        writeln!(
            out,
            "Partial report: scan limit or unavailable entries. Try /storage NAME."
        )?;
    } else if rows == 0 {
        if arg.is_empty() {
            writeln!(out, "No saved sessions.")?;
        } else {
            writeln!(out, "No saved session named {arg}.")?;
        }
        return Ok(());
    }
    writeln!(out, "Shown: {total} B  |  Shared object store: none")?;
    writeln!(
        out,
        "Cleanup preview: 0 B eligible. Keep checkpoints, history, backups and journals. Exports excluded."
    )?;
    Ok(())
}
