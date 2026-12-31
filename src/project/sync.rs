//! Host-only project synchronization. No Docker mount, Git command or shell.
use super::{Project, portable};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

mod only;
mod survey;
#[cfg(test)]
mod tests;

pub(crate) use only::Only;
pub(crate) use survey::TooLarge;

use crate::limits::{PROJECT_BYTES as MAX_BYTES, PROJECT_FILES};

/// Directory entries examined by one scan, including the ones it skips.
const MAX_ENTRIES: usize = 32768;

#[derive(Serialize, Deserialize)]
pub struct Workspace {
    root: PathBuf,
    // Present from prompt start through publication. Never rebase a paused task.
    before: Option<Project>,
    // Readers before checkpoint version 5 would import the whole project.
    #[serde(default, skip_serializing_if = "Only::is_empty")]
    only: Only,
}

impl Workspace {
    pub fn baseline(&self) -> Option<&Project> {
        self.before.as_ref()
    }

    pub fn bind(cwd: &Path, account: &Path) -> Result<Self> {
        let root = cwd.canonicalize()?;
        let account = account.canonicalize()?;
        Self::bind_root(root, &account)
    }

    fn bind_root(root: PathBuf, account: &Path) -> Result<Self> {
        ensure!(
            root.is_dir()
                && root.parent().is_some()
                && !root.starts_with(account)
                && !account.starts_with(&root)
                && !root.components().any(|c| {
                    matches!(
                        c.as_os_str()
                            .to_string_lossy()
                            .to_ascii_lowercase()
                            .as_str(),
                        ".git" | ".onetool" | ".ssh" | ".aws" | ".gnupg"
                    )
                }),
            "choose a project directory outside account storage, or use --isolated"
        );
        Ok(Self {
            root,
            before: None,
            only: Only::default(),
        })
    }

    pub fn check(&self, cwd: &Path, account: &Path) -> Result<()> {
        ensure!(
            self.root == Self::bind(cwd, account)?.root,
            "resume from the original project directory: {:?}",
            self.root
        );
        if let Some(before) = &self.before {
            before.validate()?;
        }
        Ok(())
    }

    pub(crate) fn only(&self) -> &Only {
        &self.only
    }

    /// Work on a part of the project from the next snapshot on.
    pub(crate) fn select(&mut self, only: Only) -> Result<()> {
        ensure!(!self.pending(), "finish pending publication before --only");
        only.locate(&self.root)?;
        self.only = only;
        Ok(())
    }

    /// What the next task would import now.
    pub(crate) fn current(&self) -> Result<Project> {
        Ok(self.scan()?.files)
    }

    // A first-time user's account directory may not exist yet. Resolve its
    // parent without creating storage or changing the normal binding rules.
    pub fn preview(cwd: &Path, account: &Path) -> Result<(Project, usize)> {
        Self::preview_only(cwd, account, Only::default())
    }

    pub(crate) fn preview_only(cwd: &Path, account: &Path, only: Only) -> Result<(Project, usize)> {
        let account = if metadata(account)?.is_some() {
            account.canonicalize()?
        } else {
            account
                .parent()
                .context("missing home directory")?
                .canonicalize()?
                .join(".onetool")
        };
        let mut workspace = Self::bind_root(cwd.canonicalize()?, &account)?;
        workspace.only = only;
        let scan = workspace.scan()?;
        Ok((scan.files, scan.bytes))
    }

    fn scan(&self) -> Result<Scan> {
        self.only.locate(&self.root)?;
        let mut scan = Scan {
            only: self.only.clone(),
            ..Scan::default()
        };
        if let Err(error) = scan.walk(&self.root, "") {
            if !error.is::<TooLarge>() {
                return Err(error);
            }
            // Say where the size is. A failure here must not hide the limit.
            return Err(TooLarge::explain(&self.root, &self.only).unwrap_or(error));
        }
        scan.files.validate()?;
        Ok(scan)
    }

    pub fn begin(&mut self, project: &mut Project) -> Result<()> {
        if self.before.is_none() {
            let scan = self.scan()?;
            if !crate::progress::quiet() {
                eprintln!(
                    "SYNC     {} files  |  {}",
                    scan.files.0.len(),
                    crate::progress::path_label(&self.root)
                );
                if !self.only.is_empty() {
                    eprintln!("ONLY     {}", self.only);
                    let missing = self.only.missing_packages(&self.root, &scan.files);
                    if !missing.is_empty() {
                        eprintln!(
                            "         No test suite found without {}; select it too to run the Python tests",
                            serde_json::json!(missing)
                        );
                    }
                }
            }
            self.before = Some(scan.files.clone());
            *project = scan.files;
        }
        Ok(())
    }

    pub fn pending(&self) -> bool {
        self.before.is_some()
    }

    // Use the recorded published bytes, never a fresh scan that could grant
    // permission to replace intervening editor changes.
    pub(crate) fn for_restore(&self, published: &Project) -> Result<Self> {
        ensure!(
            !self.pending(),
            "finish pending publication before restoring"
        );
        Ok(Self {
            root: self.root.clone(),
            before: Some(published.clone()),
            // The backup may come from another selection.
            only: Only::default(),
        })
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    // Never send host ignore files to Docker. Filter new candidates with the
    // same nested rules as import. Previously imported files remain subject
    // to publication checks even if the host rules changed during the task.
    pub fn select_paths(&self, candidates: Vec<String>) -> Result<BTreeSet<String>> {
        ensure!(candidates.len() <= MAX_ENTRIES, "too many sandbox entries");
        checked_dir(&self.root)?;
        let mut rules = Rules::default();
        let mut selected = BTreeSet::new();
        'candidate: for path in candidates {
            if path.len() > 1024 || !path.split('/').all(eligible) {
                continue;
            }
            if !self
                .before
                .as_ref()
                .is_some_and(|p| p.0.contains_key(&path))
            {
                if !self.only.covers(&path) {
                    continue;
                }
                let mut dest = self.root.clone();
                let mut parts = path.split('/').peekable();
                while let Some(part) = parts.next() {
                    dest.push(part);
                    let directory = parts.peek().is_some();
                    if rules.ignored(&self.root, &dest, directory)? {
                        continue 'candidate;
                    }
                    if directory && metadata(&dest)?.is_some() {
                        checked_dir(&dest)?;
                    }
                }
            }
            selected.insert(path);
            ensure!(
                selected.len() <= PROJECT_FILES,
                "over {PROJECT_FILES} eligible sandbox files; keep build output in target/"
            );
        }
        Ok(selected)
    }

    pub(crate) fn prepare<'a>(&'a self, project: &'a Project) -> Result<Batch<'a>> {
        let before = self.before.as_ref().context("missing sync baseline")?;
        before.validate()?;
        project.validate()?;
        ensure!(
            before.0.keys().all(|p| project.0.contains_key(p)),
            "sync blocked: deleting or renaming existing files is not allowed"
        );
        let mut rules = Rules::default();
        let mut changes = Vec::new();
        let known: BTreeSet<_> = before
            .0
            .keys()
            .flat_map(|path| prefixes(path).map(|(name, _)| name))
            .collect();
        let mut names = BTreeMap::new();
        for (path, (content, _executable)) in &project.0 {
            for (name, dir) in prefixes(path) {
                let (other, other_dir) = *names.entry(name.to_lowercase()).or_insert((name, dir));
                if (other, other_dir) == (name, dir) {
                    continue;
                }
                // `SRC/` beside `src/` merges on a case-insensitive host. A
                // project that already had both comes from a host that keeps
                // them apart.
                ensure!(
                    other != name
                        && (dir || other_dir)
                        && known.contains(other)
                        && known.contains(name),
                    "ambiguous case in project: {path}"
                );
            }
            let previous = before.0.get(path);
            #[cfg(unix)]
            if previous.is_some_and(|(_, old)| old != _executable) {
                eprintln!("Sync: keeping host permissions for {path:?}; executable flag ignored");
            }
            let original = previous.map(|v| &v.0);
            if original == Some(content) {
                continue;
            }
            ensure!(
                path.split('/').all(eligible),
                "sync blocked: protected path {path}"
            );
            ensure!(
                original.is_some() || self.only.covers(path),
                "sync blocked: {path} is outside --only"
            );
            let bytes = STANDARD.decode(content)?;
            ensure!(
                original.is_none_or(|old| old.is_empty() || !bytes.is_empty()),
                "sync blocked: refusing to truncate {path}"
            );
            let change = Change {
                path,
                original,
                bytes,
                #[cfg(unix)]
                executable: *_executable,
            };
            let needed = change.check(&self.root, &mut rules, false)?.is_some();
            // Keep the full sorted delta: skipping already installed files here
            // would shift the journal cursor on the next attempt.
            changes.push((change, needed));
        }
        Ok(Batch {
            workspace: self,
            changes,
            cursor: 0,
        })
    }

    // Synchronous probes measure host writes independently of session journaling.
    #[cfg(test)]
    pub fn publish(
        &mut self,
        project: &Project,
        backup: impl FnOnce(&Project) -> Result<()>,
    ) -> Result<Option<Project>> {
        if !self.pending() {
            return Ok(None);
        }
        let mut batch = self.prepare(project)?;
        if batch.needs_writes() {
            backup(batch.baseline()?)?;
        }
        while batch.install_next()?.is_some() {}
        self.finish_publication().map(Some)
    }

    pub(crate) fn finish_publication(&mut self) -> Result<Project> {
        self.before.take().context("missing sync baseline")
    }
}

/// Every directory above `path` (true), then the file itself (false).
fn prefixes(path: &str) -> impl Iterator<Item = (&str, bool)> {
    path.match_indices('/')
        .map(|(end, _)| (&path[..end], true))
        .chain(std::iter::once((path, false)))
}

pub(crate) struct Batch<'a> {
    workspace: &'a Workspace,
    changes: Vec<(Change<'a>, bool)>,
    cursor: usize,
}

impl Batch<'_> {
    pub(crate) fn baseline(&self) -> Result<&Project> {
        self.workspace.baseline().context("missing sync baseline")
    }

    pub(crate) fn root(&self) -> &Path {
        &self.workspace.root
    }
    pub(crate) fn len(&self) -> usize {
        self.changes.len()
    }
    pub(crate) fn needs_writes(&self) -> bool {
        self.changes.iter().any(|(_, needed)| *needed)
    }

    pub(crate) fn resume(&mut self, completed: usize) -> Result<()> {
        ensure!(completed <= self.len(), "invalid publication progress");
        for (change, needed) in self.changes.iter().take(completed) {
            ensure!(
                !needed,
                Conflict(format!("{} changed after publication", change.path))
            );
        }
        self.cursor = completed;
        Ok(())
    }

    pub(crate) fn install_next(&mut self) -> Result<Option<usize>> {
        let Some((change, needed)) = self.changes.get(self.cursor) else {
            return Ok(None);
        };
        if *needed {
            change
                .apply(self.root())
                .with_context(|| format!("publishing {}", change.path))?;
        } else {
            // A match at preflight must not turn into permission to rewrite a revert.
            ensure!(
                change
                    .check(self.root(), &mut Rules::default(), false)?
                    .is_none(),
                Conflict(format!("{} changed during publication", change.path))
            );
        }
        self.cursor += 1;
        Ok(Some(self.cursor))
    }
}

pub(crate) fn eligible(part: &str) -> bool {
    let lower = part.to_ascii_lowercase();
    let name = lower.as_str();
    portable(part)
        && !part.starts_with('.')
        && !part.contains('~')
        && !matches!(
            name,
            "target"
                | "node_modules"
                | "__pycache__"
                | "dist"
                | "build"
                | "coverage"
                | "venv"
                | "vendor"
                | "id_rsa"
                | "id_dsa"
                | "id_ed25519"
                | "id_ecdsa"
                | "session.json"
                | "kubeconfig"
                | "netrc"
        )
        && ![
            "credential",
            "secret",
            "password",
            "private_key",
            "private-key",
            "access_token",
            "access-token",
            "api_key",
            "api-key",
        ]
        .iter()
        .any(|word| name.contains(word))
        && !matches!(
            name.rsplit('.').next(),
            Some(
                "env"
                    | "pem"
                    | "key"
                    | "pfx"
                    | "p12"
                    | "jks"
                    | "keystore"
                    | "kdbx"
                    | "ppk"
                    | "exe"
                    | "dll"
                    | "so"
                    | "dylib"
                    | "pyc"
            )
        )
}

fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        } // All reparse points, including junctions.
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.is_file() && meta.nlink() != 1 {
            return true;
        }
    }
    meta.is_symlink()
}

fn metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn checked_dir(dir: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(dir)?;
    ensure!(
        meta.is_dir() && !linked(&meta) && dir.canonicalize()? == dir,
        "unsafe or changed workspace directory: {dir:?}"
    );
    Ok(())
}

// Session sidecars must also be bounded, regular, unlinked files. Canonicalize
// the directory first: session paths on Windows need not use the extended prefix.
pub(crate) fn check_storage_dir(dir: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(dir)?;
    ensure!(meta.is_dir() && !linked(&meta), "unsafe session directory");
    Ok(())
}

pub(crate) fn sidecar(dir: &Path, name: &str, limit: usize) -> Result<Option<Vec<u8>>> {
    check_storage_dir(dir)?;
    let path = dir.canonicalize()?.join(name);
    let Some(meta) = metadata(&path)? else {
        return Ok(None);
    };
    ensure!(
        meta.is_file() && !linked(&meta),
        "unsafe publication metadata: {name}"
    );
    read(&path, limit).map(Some)
}

fn read(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let file = fs::File::open(path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && !linked(&meta) && path.canonicalize()? == path,
        "unsafe linked input {path:?}"
    );
    #[cfg(windows)]
    ensure!(
        winapi_util::file::information(&file)?.number_of_links() == 1,
        "hardlinked input {path:?}; exclude it with .onetoolignore"
    );
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= limit,
        "workspace input too large: {path:?}; exclude files with .onetoolignore"
    );
    Ok(bytes)
}

// Match one component at a time, so an excluded parent cannot be re-included
// by a child. Both sets of rules are host-owned and apply to new files too.
#[derive(Default)]
struct Rules {
    dirs: BTreeMap<PathBuf, Vec<Gitignore>>,
    bytes: usize,
}

impl Rules {
    fn ignored(&mut self, root: &Path, path: &Path, directory: bool) -> Result<bool> {
        let mut parent = path.parent().context("missing project parent")?;
        let mut ignored = [None, None];
        loop {
            if !self.dirs.contains_key(parent) {
                let mut rules = Vec::new();
                for name in [".gitignore", ".onetoolignore"] {
                    let source = parent.join(name);
                    let mut builder = GitignoreBuilder::new("");
                    if let Some(meta) = metadata(&source)? {
                        ensure!(meta.is_file() && !linked(&meta), "unsafe ignore file");
                        let data = read(&source, 1024 * 1024 - self.bytes)?;
                        self.bytes += data.len();
                        for line in std::str::from_utf8(&data)?
                            .trim_start_matches('\u{feff}')
                            .lines()
                        {
                            builder.add_line(None, line)?;
                        }
                    }
                    rules.push(builder.build()?);
                }
                self.dirs.insert(parent.into(), rules);
            }
            let relative = path.strip_prefix(parent)?;
            for (decision, matcher) in ignored
                .iter_mut()
                .zip(self.dirs.get(parent).context("missing rules")?)
            {
                let hit = matcher.matched(relative, directory);
                if decision.is_none() && !hit.is_none() {
                    *decision = Some(hit.is_ignore());
                }
            }
            if parent == root {
                break;
            }
            parent = parent.parent().context("outside workspace")?;
        }
        Ok(ignored.contains(&Some(true)))
    }
}

/// Skip an entry outside the selection by its name alone.
fn reaches(only: &Only, prefix: &str, entry: &fs::DirEntry) -> bool {
    only.is_empty()
        || entry
            .file_name()
            .to_str()
            .is_some_and(|name| only.reaches(&format!("{prefix}{name}")))
}

/// The one filter for host entries, shared by the import and the size survey.
fn admit(
    rules: &mut Rules,
    root: &Path,
    prefix: &str,
    entry: &fs::DirEntry,
) -> Result<Option<(String, fs::Metadata)>> {
    let Ok(name) = entry.file_name().into_string() else {
        return Ok(None);
    };
    if !eligible(&name) {
        return Ok(None);
    }
    let path = entry.path();
    let meta = fs::symlink_metadata(&path)?;
    if linked(&meta) || rules.ignored(root, &path, meta.is_dir())? {
        return Ok(None);
    }
    let relative = format!("{prefix}{name}");
    ensure!(
        relative.len() <= 1024 && prefix.matches('/').count() < 64,
        "workspace path too deep or long"
    );
    Ok(Some((relative, meta)))
}

#[derive(Default)]
struct Scan {
    only: Only,
    files: Project,
    rules: Rules,
    bytes: usize,
    entries: usize,
}

impl Scan {
    fn walk(&mut self, dir: &Path, prefix: &str) -> Result<()> {
        checked_dir(dir)?;
        let root = dir
            .ancestors()
            .nth(prefix.matches('/').count())
            .context("missing workspace root")?;
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if !reaches(&self.only, prefix, &entry) {
                continue;
            }
            self.entries += 1;
            ensure!(self.entries <= MAX_ENTRIES, TooLarge::default());
            let Some((relative, meta)) = admit(&mut self.rules, root, prefix, &entry)? else {
                continue;
            };
            let path = entry.path();
            if meta.is_dir() {
                self.walk(&path, &format!("{relative}/"))?;
            } else if meta.is_file() {
                ensure!(
                    self.files.0.len() < PROJECT_FILES
                        && meta.len() <= (MAX_BYTES - self.bytes) as u64,
                    TooLarge::default()
                );
                let data = read(&path, MAX_BYTES - self.bytes)?;
                self.bytes += data.len();
                #[cfg(unix)]
                let executable = {
                    use std::os::unix::fs::PermissionsExt;
                    meta.permissions().mode() & 0o111 != 0
                };
                #[cfg(not(unix))]
                let executable = false;
                self.files
                    .0
                    .insert(relative, (STANDARD.encode(data), executable));
            }
        }
        Ok(())
    }
}

// Preserve the diagnostic through anyhow contexts without parsing path text.
#[derive(Debug)]
pub(crate) struct Conflict(String);

impl std::fmt::Display for Conflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "sync conflict: {}", self.0)
    }
}

impl std::error::Error for Conflict {}

struct Change<'a> {
    path: &'a str,
    original: Option<&'a String>,
    bytes: Vec<u8>,
    #[cfg(unix)]
    executable: bool,
}

impl Change<'_> {
    // None means an interrupted publication already installed exactly these bytes.
    fn check(&self, root: &Path, rules: &mut Rules, create: bool) -> Result<Option<PathBuf>> {
        checked_dir(root)?;
        let mut dest = root.to_owned();
        let mut parts = self.path.split('/').peekable();
        while let Some(part) = parts.next() {
            dest.push(part);
            let directory = parts.peek().is_some();
            ensure!(
                !rules.ignored(root, &dest, directory)?,
                "sync blocked: ignored path {}",
                self.path
            );
            let meta = metadata(&dest)?;
            if directory {
                if meta.is_none() {
                    if !create {
                        continue;
                    }
                    fs::create_dir(&dest)?;
                }
                checked_dir(&dest)?;
            } else if let Some(meta) = meta {
                ensure!(
                    meta.is_file() && !linked(&meta) && dest.canonicalize()? == dest,
                    "unsafe sync destination {}",
                    self.path
                );
                let actual = read(&dest, MAX_BYTES)?;
                if actual == self.bytes {
                    return Ok(None);
                }
                ensure!(
                    self.original == Some(&STANDARD.encode(actual))
                        && !meta.permissions().readonly(),
                    Conflict(format!("{} changed or is read-only", self.path))
                );
            } else {
                ensure!(
                    self.original.is_none(),
                    Conflict(format!("{} disappeared", self.path))
                );
            }
        }
        Ok(Some(dest))
    }

    fn apply(&self, root: &Path) -> Result<()> {
        let Some(dest) = self.check(root, &mut Rules::default(), true)? else {
            return Ok(());
        };
        let mut temp = tempfile::NamedTempFile::new_in(dest.parent().context("missing parent")?)?;
        temp.write_all(&self.bytes)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = if self.original.is_some() {
                fs::symlink_metadata(&dest)?.permissions().mode() & 0o777
            } else if self.executable {
                0o700
            } else {
                0o600
            };
            temp.as_file()
                .set_permissions(fs::Permissions::from_mode(mode))?;
        }
        temp.as_file().sync_all()?;
        if self.check(root, &mut Rules::default(), false)?.is_some() {
            if self.original.is_some() {
                temp.persist(dest)?;
            } else {
                temp.persist_noclobber(dest)?;
            }
        }
        Ok(())
    }
}
