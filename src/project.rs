//! A bounded, portable project snapshot. Never extract a container archive onto the host.
use crate::limits::{PROJECT_BYTES, PROJECT_FILES};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io::Write, path::Path};

mod map;
pub(crate) mod prepare;
pub mod protect;
pub mod review;
pub mod sync;
mod transfer;

pub const MAX_WIRE: u64 = 14 * 1024 * 1024;

// Only the container runs Python. Isolated mode ignores imports from the project.
pub const SAVE: &str = r#"
import base64, hashlib, json, os, stat, sys
selection = json.load(sys.stdin)
listing = selection == 'list'
# A mapping is the selected paths with optional previous content digests.
# Lists request full contents for the comparison probe; null is isolated mode.
incremental = isinstance(selection, dict)
allowed = set(selection) if isinstance(selection, (list, dict)) else None
files = {}
size = 0
def fail(e): raise e
for root, dirs, names, parent in os.fwalk('.', onerror=fail, follow_symlinks=False):
    dirs[:] = [d for d in dirs if d not in ('.git','target','__pycache__','node_modules')]
    for name in names:
        path = os.path.relpath(os.path.join(root, name))
        info = os.stat(name, dir_fd=parent, follow_symlinks=False)
        mode = info.st_mode
        if not stat.S_ISREG(mode): continue
        if listing:
            if len(files) >= 32768: sys.exit(3)
            files[path] = None
            continue
        if allowed is not None and path not in allowed: continue
        fd = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=parent)
        with os.fdopen(fd, 'rb') as f:
            opened = os.fstat(fd)
            if not os.path.samestat(info, opened): sys.exit(4)
            # Never silently remove the original file from a checkpoint.
            if opened.st_nlink != 1: sys.exit(5)
            data = f.read(8388609)
        size += len(data)
        if size > 8388608 or len(files) >= 4096: sys.exit(2)
        if incremental:
            digest = base64.b64encode(hashlib.sha256(data).digest()).decode('ascii')
            body = None if selection[path] == digest else base64.b64encode(data).decode('ascii')
            files[path] = [path, bool(opened.st_mode & 0o111), digest, body]
        else:
            files[path] = [base64.b64encode(data).decode('ascii'),bool(mode & 0o111)]
if incremental:
    json.dump(list(files.values()), sys.stdout, separators=(',', ':'), ensure_ascii=False)
else:
    json.dump(list(files) if listing else files, sys.stdout)
"#;

pub const LOAD: &str = r#"
import base64, json, os, sys
for path, (data, executable) in json.load(sys.stdin).items():
    os.makedirs(os.path.dirname(path) or '.', exist_ok=True)
    with open(path, 'xb') as f: f.write(base64.b64decode(data, validate=True))
    if executable: os.chmod(path, 0o700)
"#;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Project(BTreeMap<String, (String, bool)>);

#[derive(Debug, Default, PartialEq, Eq)]
pub struct SnapshotChanges {
    pub added: usize,
    pub modified: usize,
    pub removed: usize,
}

impl Project {
    // Only checkpointed, eligible files may be addressed by structured tools.
    pub fn tool_paths(&self) -> Vec<&str> {
        self.0
            .keys()
            .map(String::as_str)
            .filter(|p| p.split('/').all(sync::eligible))
            .collect()
    }

    /// Only for disposable checks. Everything except this single test target
    /// comes from the current snapshot, including other changed files.
    pub(crate) fn with_original_test(&self, before: &Self, path: &str) -> Option<Self> {
        let original = before.0.get(path)?;
        let mut copy = self.clone();
        copy.0.insert(path.into(), original.clone());
        Some(copy)
    }

    /// Inspect only files already admitted by the workspace scan.
    pub fn manifest(&self, path: &str) -> Result<Option<String>> {
        self.0
            .get(path)
            .map(|(data, _)| {
                let bytes = STANDARD.decode(data)?;
                Ok(String::from_utf8_lossy(&bytes).into_owned())
            })
            .transpose()
    }

    /// Exact saved bytes; callers decide how to treat invalid UTF-8.
    pub(crate) fn bytes(&self, path: &str) -> Result<Option<Vec<u8>>> {
        self.0
            .get(path)
            .map(|(data, _)| Ok(STANDARD.decode(data)?))
            .transpose()
    }

    pub fn file_digest(&self, path: &str) -> Result<Option<String>> {
        use sha2::{Digest, Sha256};
        self.0
            .get(path)
            .map(|(encoded, _)| {
                let data = STANDARD.decode(encoded)?;
                Ok(STANDARD.encode(Sha256::digest(data)))
            })
            .transpose()
    }

    pub(crate) fn same_files(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    /// Compare saved file contents and executable bits, not host sync eligibility.
    pub fn changes_since(&self, before: &Self) -> SnapshotChanges {
        let mut changes = SnapshotChanges::default();
        for (path, file) in &self.0 {
            match before.0.get(path) {
                None => changes.added += 1,
                Some(old) if old != file => changes.modified += 1,
                Some(_) => (),
            }
        }
        changes.removed = before.0.keys().filter(|p| !self.0.contains_key(*p)).count();
        changes
    }

    // A journal records content writes, not executable-only differences.
    pub(crate) fn content_writes_since(&self, before: &Self) -> usize {
        self.0
            .iter()
            .filter(|(path, (data, _))| before.0.get(*path).is_none_or(|(old, _)| old != data))
            .count()
    }

    /// Net sandbox changes against the saved baseline, never the live host.
    pub fn changed_paths<'a>(
        &'a self,
        before: &'a Self,
    ) -> impl Iterator<Item = (&'a str, &'static str)> {
        let writes = self
            .0
            .iter()
            .filter_map(|(path, file)| match before.0.get(path) {
                None => Some((path.as_str(), "added")),
                Some(old) if old != file => Some((path.as_str(), "modified")),
                _ => None,
            });
        writes.chain(
            before
                .0
                .keys()
                .filter(|p| !self.0.contains_key(*p))
                .map(|p| (p.as_str(), "removed")),
        )
    }

    #[cfg(test)]
    pub fn matches_selection(&self, paths: &std::collections::BTreeSet<String>) -> bool {
        self.0.keys().eq(paths.iter())
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.0.len() <= PROJECT_FILES,
            "project exceeds {PROJECT_FILES} files"
        );
        let mut size = 0;
        for (path, (encoded, _)) in &self.0 {
            ensure!(
                path.len() <= 1024 && path.split('/').all(portable),
                "unsafe or non-portable project path"
            );
            size += STANDARD.decode(encoded)?.len();
            ensure!(
                size <= PROJECT_BYTES,
                "project exceeds {} MiB",
                PROJECT_BYTES >> 20
            );
        }
        Ok(())
    }

    pub fn export(&self, dir: &Path) -> Result<()> {
        self.validate()?;
        ensure!(!self.0.is_empty(), "no project files to export");
        let parent = dir.parent().context("missing export parent")?;
        let parent = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        ensure!(
            !dir.try_exists()? && !dir.is_symlink(),
            "export requires a new directory"
        );
        let stage =
            tempfile::tempdir_in(parent).context("export parent must exist and be writable")?;
        for (path, (encoded, executable)) in &self.0 {
            let dest = stage.path().join(path);
            fs::create_dir_all(dest.parent().context("missing parent")?)?;
            let mut file = fs::File::create_new(dest)?;
            file.write_all(&STANDARD.decode(encoded)?)?;
            if *executable {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    file.set_permissions(fs::Permissions::from_mode(0o700))?;
                }
            }
        }
        ensure!(
            !dir.try_exists()? && !dir.is_symlink(),
            "export destination appeared during staging"
        );
        fs::rename(stage.path(), dir).context("publishing exported project")?;
        Ok(())
    }
}

fn portable(part: &str) -> bool {
    let stem = part
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !part.is_empty()
        && !part.ends_with(['.', ' '])
        && !part.eq_ignore_ascii_case(".git")
        && !part
            .chars()
            .any(|c| c.is_control() || "\\:*?\"<>|".contains(c))
        && !matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix)
                .is_some_and(|s| s.chars().count() == 1 && s.chars().all(char::is_numeric))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_counts_net_changes_including_executable_bits() {
        let before = Project(BTreeMap::from([
            ("keep".into(), (STANDARD.encode("same"), false)),
            ("script".into(), (STANDARD.encode("run"), false)),
            ("old".into(), (String::new(), false)),
        ]));
        let mut after = before.clone();
        assert_eq!(after.changes_since(&before), SnapshotChanges::default());
        after.0.remove("old");
        after
            .0
            .insert("script".into(), (STANDARD.encode("run"), true));
        after.0.insert("new".into(), (String::new(), false));
        assert_eq!(
            after.changes_since(&before),
            SnapshotChanges {
                added: 1,
                modified: 1,
                removed: 1
            }
        );
    }

    #[test]
    fn export_cannot_overwrite_or_escape() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dest = root.path().join("project");
        let project = |path: &str| {
            Project(BTreeMap::from([(
                path.into(),
                (STANDARD.encode("hello"), false),
            )]))
        };
        for bad in [
            "../escape",
            "/abs",
            "x/./a",
            "c:/file",
            "a\\b",
            "x:stream",
            "AUX.txt",
            ".git/config",
        ] {
            assert!(project(bad).export(&dest).is_err());
            assert!(!dest.exists());
        }
        project("src/Ω.txt").export(&dest)?;
        assert!(project("other").export(&dest).is_err());
        assert_eq!(fs::read_to_string(dest.join("src/Ω.txt"))?, "hello");
        Ok(())
    }
}
