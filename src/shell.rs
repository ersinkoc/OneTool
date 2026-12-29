use crate::limits::{PROJECT_BYTES, PROJECT_FILES, SOURCE_BYTES, SOURCE_ENTRIES};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    process::Command,
    time::timeout,
};
use uuid::Uuid;

mod diagnostic;
use diagnostic::FirstDiagnostic;

pub(crate) const IMAGE: &str =
    "debian@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e";
pub(crate) const DEV_IMAGE: &str =
    "rust@sha256:e6f2cff35d0f309acf8433b4f05878ed77092602c5065cc81801177da0bb3a9c";
pub(crate) const LIMIT: usize = 8192;
// Verification parses the whole runner report locally, so it reads far more
// than a tool result may send. A longer stream still cannot prove a pass.
const CHECK_LIMIT: usize = 1 << 20;
// Bash reads its script from stdin, where a program that asks for input would
// find the remaining lines and skip them. Read them all first, then leave stdin
// empty. `eval` keeps the script's line numbers and exit status.
const WHOLE_SCRIPT: &str = "IFS= read -rd '' REPLY; exec </dev/null; eval \"$REPLY\"\n";

pub struct ToolResult {
    pub output: String,
    pub success: bool,
    pub changed: bool,
    pub report: Option<Report>,
}

/// Facts about one Bash run. Kept apart from `output` because the duration
/// differs on every run and must not hide a repeated result.
pub struct Report {
    exit_code: Option<i32>,
    duration: Duration,
    // Net effect on the saved project. Empty for disposable checks.
    changed_paths: Vec<(String, &'static str)>,
    paths_omitted: usize,
}

impl Report {
    const PATHS: usize = 32;
    const PATH_BYTES: usize = 2048;

    fn record<'a>(&mut self, changes: impl Iterator<Item = (&'a str, &'static str)>) {
        let mut left = Self::PATH_BYTES;
        for (path, change) in changes {
            if self.changed_paths.len() < Self::PATHS && path.len() <= left {
                left -= path.len();
                self.changed_paths.push((path.into(), change));
            } else {
                self.paths_omitted += 1;
            }
        }
    }
}

impl ToolResult {
    /// The text stored for the model. A report goes directly below the exit
    /// status, ahead of anything the script printed.
    pub fn into_output(self) -> String {
        let (Some(report), Some((status, streams))) = (&self.report, self.output.split_once('\n'))
        else {
            return self.output;
        };
        let paths: Vec<_> = report
            .changed_paths
            .iter()
            .map(|(path, change)| serde_json::json!({"path":path, "change":change}))
            .collect();
        let result = serde_json::json!({
            "exit_code": report.exit_code,
            "duration_ms": u64::try_from(report.duration.as_millis()).unwrap_or(u64::MAX),
            "changed_paths": paths,
            "paths_omitted": report.paths_omitted,
        });
        format!("{status}\nresult: {result}\n{streams}")
    }
}

// Keep the two bounded streams separate until verification has read the runner report.
pub(crate) struct CommandOutput {
    pub status: std::process::ExitStatus,
    pub duration: Duration,
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
}

impl CommandOutput {
    pub fn into_tool(self) -> ToolResult {
        ToolResult {
            output: format!(
                "{}\nstdout:\n{}\nstderr:\n{}",
                self.status, self.stdout, self.stderr
            ),
            success: self.status.success(),
            changed: false,
            report: Some(Report {
                exit_code: self.status.code(),
                duration: self.duration,
                changed_paths: Vec::new(),
                paths_omitted: 0,
            }),
        }
    }
}

#[derive(Default)]
pub struct Shell {
    pub source: Option<PathBuf>,
    container: Option<String>,
    // While verification owns `container`, retain the coding container for cleanup on cancellation.
    suspended: Option<String>,
    // The `docker run` that creates `container`, kept when a start is cancelled.
    starting: Option<tokio::process::Child>,
    snapshot: Option<tempfile::TempDir>,
}

// Only expose regular files, never a live host tree (including sockets or links).
fn copy_inputs(from: &Path, to: &Path, left: &mut u64, entries: &mut usize) -> Result<()> {
    for item in fs::read_dir(from)? {
        let item = item?;
        *entries = entries
            .checked_sub(1)
            .with_context(|| format!("source exceeds {SOURCE_ENTRIES} entries"))?;
        let name = item.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let kind = item.file_type()?;
        let dest = to.join(&name);
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if item.metadata()?.file_attributes() & 0x400 != 0 {
                continue;
            }
        }
        if kind.is_dir() {
            fs::create_dir(&dest)?;
            copy_inputs(&item.path(), &dest, left, entries)?;
        } else if kind.is_file() {
            *left = left
                .checked_sub(item.metadata()?.len())
                .with_context(|| format!("source exceeds {} MiB", SOURCE_BYTES >> 20))?;
            let mut input = fs::File::open(item.path())?;
            std::io::copy(&mut input, &mut fs::File::create_new(dest)?)?;
        }
    }
    Ok(())
}

pub(crate) fn docker() -> Command {
    let mut cmd = Command::new("docker");
    cmd.kill_on_drop(true).stdin(Stdio::null());
    cmd
}

impl Shell {
    async fn start(&mut self, coding: bool) -> Result<()> {
        let name = format!("onetool-{}", Uuid::new_v4());
        let mut cmd = docker();
        cmd.args([
            "run",
            "--detach",
            "--rm",
            "--name",
            &name,
            "--network=none",
            "--read-only",
            "--cap-drop=ALL",
            "--security-opt=no-new-privileges",
            "--user=10001:10001",
            "--pids-limit=64",
            "--log-driver=none",
            "--env=HOME=/tmp",
        ]);
        if coding {
            cmd.args([
                "--memory=1g",
                "--memory-swap=1g",
                "--cpus=1",
                "--tmpfs=/tmp:rw,nosuid,nodev,size=128m,mode=1777",
                "--tmpfs=/work:rw,exec,nosuid,nodev,size=256m,mode=1777",
                "--workdir=/work",
                "--env=CARGO_HOME=/tmp/cargo",
                "--env=CARGO_NET_OFFLINE=true",
                "--env=CARGO_BUILD_JOBS=1",
                // Cargo's default Git setup creates a .gitignore that blocks publication.
                "--env=CARGO_CARGO_NEW_VCS=none",
                // The image has no `python`, yet a live model called it first in
                // almost every run. An exported function needs no writable PATH entry.
                r#"--env=BASH_FUNC_python%%=() { python3 "$@"; }"#,
            ]);
        } else {
            cmd.args([
                "--memory=128m",
                "--memory-swap=128m",
                "--cpus=0.5",
                "--tmpfs=/tmp:rw,nosuid,nodev,size=64m,mode=1777",
                "--workdir=/tmp",
            ]);
        }
        for var in [
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "FTP_PROXY",
            "ALL_PROXY",
            "NO_PROXY",
        ] {
            cmd.arg(format!("--env={var}="))
                .arg(format!("--env={}=", var.to_lowercase()));
        }
        if let Some(source) = &self.source {
            let root = source.canonicalize()?;
            let temp = tempfile::tempdir()?;
            ensure!(
                root.is_dir()
                    && root.parent().is_some()
                    && !temp.path().canonicalize()?.starts_with(&root),
                "choose a small source folder, not a drive or ancestor of temp"
            );
            if let Some(home) = std::env::home_dir() {
                let credentials = home.join(".onetool");
                if let Ok(dir) = credentials.canonicalize() {
                    ensure!(
                        !root.starts_with(&dir) && !dir.starts_with(&root),
                        "source overlaps OneTool account storage"
                    );
                }
            }
            let input = temp.path().join("input");
            fs::create_dir(&input)?;
            let (mut bytes, mut entries) = (SOURCE_BYTES, SOURCE_ENTRIES);
            copy_inputs(&root, &input, &mut bytes, &mut entries)?;
            let path = input.to_str().context("non-UTF8 temp path")?;
            ensure!(!path.contains([',', '"']), "unsupported Docker mount path");
            cmd.arg("--mount")
                .arg(format!("type=bind,src={path},dst=/input,readonly"));
            self.snapshot = Some(temp);
        }
        self.container = Some(name);
        let (image, lifetime) = if coding {
            (DEV_IMAGE, "3660")
        } else {
            (IMAGE, "930")
        };
        let started = async {
            let child = cmd
                .args([image, "sleep", lifetime])
                .stdout(Stdio::null())
                .spawn()?;
            let limit = Duration::from_secs(if coding { 300 } else { 90 });
            let status = timeout(limit, self.starting.insert(child).wait()).await??;
            self.starting = None;
            ensure!(
                status.success(),
                "failed to start isolated Bash; check Linux Docker"
            );
            Ok(())
        }
        .await;
        if started.is_err() {
            // The next command must start afresh, not use a broken container.
            // If Docker cannot remove it now, close() retries and reports that.
            self.settle().await;
            if Self::remove(&mut self.container).await.is_ok() {
                self.snapshot = None;
            }
        }
        started
    }

    pub async fn run(&mut self, script: &str) -> Result<ToolResult> {
        if self.container.is_none() {
            self.start(false).await?;
        }
        self.execute(script, 30).await
    }

    pub async fn code(
        &mut self,
        script: &str,
        project: &mut crate::project::Project,
        seconds: u64,
        workspace: Option<&crate::project::sync::Workspace>,
    ) -> Result<ToolResult> {
        self.restore(project).await?;
        let result = self.execute(script, seconds).await?;
        self.snapshot(result, project, workspace).await
    }

    /// Run against only the checkpoint, never live files, old build products or
    /// a model's background processes. Discard even successful check writes.
    pub async fn check(
        &mut self,
        script: &str,
        project: &crate::project::Project,
        seconds: u64,
    ) -> Result<ToolResult> {
        self.check_bounded(script, project, seconds, LIMIT)
            .await
            .map(CommandOutput::into_tool)
    }

    /// Like `check`, for engine evidence that is never sent as a tool result.
    pub(crate) async fn check_output(
        &mut self,
        script: &str,
        project: &crate::project::Project,
        seconds: u64,
    ) -> Result<CommandOutput> {
        self.check_bounded(script, project, seconds, CHECK_LIMIT)
            .await
    }

    async fn check_bounded(
        &mut self,
        script: &str,
        project: &crate::project::Project,
        seconds: u64,
        limit: usize,
    ) -> Result<CommandOutput> {
        ensure!(
            self.suspended.is_none(),
            "previous check cleanup pending; exit to retry Docker cleanup"
        );
        self.suspended = self.container.take();
        let result = async {
            self.restore(project).await?;
            self.execute_output(script, seconds, limit).await
        }
        .await;
        self.settle().await;
        let cleanup = Self::remove(&mut self.container).await;
        // If removal failed, keep the check ID in `suspended` for close().
        std::mem::swap(&mut self.container, &mut self.suspended);
        crate::finish(result, cleanup)
    }

    async fn restore(&mut self, project: &crate::project::Project) -> Result<()> {
        use crate::project::LOAD;
        if self.container.is_none() {
            project.validate()?;
            self.start(true).await?;
            let loaded = async {
                self.transfer(LOAD, serde_json::to_vec(project)?)
                    .await
                    .context("restore workspace")
            }
            .await;
            if loaded.is_err() {
                // A partly loaded project must not serve the next command.
                let cleanup = Self::remove(&mut self.container).await;
                return crate::finish(loaded.map(drop), cleanup);
            }
        }
        Ok(())
    }

    pub async fn file(
        &mut self,
        action: &crate::tools::FileCall,
        project: &mut crate::project::Project,
        workspace: Option<&crate::project::sync::Workspace>,
    ) -> Result<ToolResult> {
        use crate::tools::FileCall;
        let reply = |output: String, success| ToolResult {
            output,
            success,
            changed: false,
            report: None,
        };
        self.restore(project).await?;
        let input = if let FileCall::Search(search) = action {
            match search.select(project.tool_paths()) {
                Err(error) => return Ok(reply(error.to_string(), false)),
                Ok(paths) if paths.is_empty() && search.glob.is_some() => {
                    return Ok(reply(
                        "No matches; no project files to search with this glob".into(),
                        true,
                    ));
                }
                Ok(paths) => serde_json::to_vec(&(action, paths))?,
            }
        } else {
            let paths = action.paths();
            // One unreadable file must not cost the others another request.
            let partial = matches!(action, FileCall::ReadFile(read) if read.several_files());
            let mut digests = std::collections::BTreeMap::new();
            for path in &paths {
                let digest = project.file_digest(path)?;
                if digest.is_none() && !partial {
                    let missing = "File missing or excluded from the project";
                    return Ok(reply(
                        if paths.len() > 1 {
                            format!("{missing}: {path}; no files changed")
                        } else {
                            missing.into()
                        },
                        false,
                    ));
                }
                digests.insert(*path, digest);
            }
            serde_json::to_vec(&(action, digests))?
        };
        #[derive(serde::Deserialize)]
        struct Reply {
            output: String,
            success: bool,
        }
        let wire = self
            .transfer(include_str!("file_tools.py"), input)
            .await
            .context("Docker file tool failed")?;
        let Reply { output, success } =
            serde_json::from_slice(&wire).context("invalid file tool reply")?;
        ensure!(output.len() <= LIMIT, "oversized file tool reply");
        let result = reply(output, success);
        if success && matches!(action, FileCall::ApplyPatch(_)) {
            self.snapshot(result, project, workspace).await
        } else {
            Ok(result)
        }
    }

    async fn snapshot(
        &self,
        mut result: ToolResult,
        project: &mut crate::project::Project,
        workspace: Option<&crate::project::sync::Workspace>,
    ) -> Result<ToolResult> {
        use crate::project::{Project, SAVE};
        let transfer = if let Some(workspace) = workspace {
            let listing = self
                .transfer(SAVE, serde_json::to_vec("list")?)
                .await
                .context("cannot list sandbox files; keep generated trees in target/")?;
            let names: Vec<String> =
                serde_json::from_slice(&listing).context("invalid sandbox listing")?;
            let count = names.len();
            let paths = workspace.select_paths(names)?;
            let skipped = count - paths.len();
            if skipped > 0 {
                crate::progress::detail(format_args!(
                    "FILTER   {skipped} file(s) excluded by workspace filters"
                ));
                result.output.push_str(&format!("\n[OneTool: {skipped} file(s) excluded from checkpoint and sync by workspace filters]"));
            }
            Some(project.transfer_for(paths)?)
        } else {
            None
        };
        let request = match &transfer {
            Some(transfer) => transfer.request()?,
            None => b"null".to_vec(),
        };
        let data = self.transfer(SAVE, request).await.with_context(|| {
            format!(
                "snapshot failed ({} MiB / {PROJECT_FILES} files); keep artifacts in target/ or /tmp; last checkpoint retained",
                PROJECT_BYTES >> 20
            )
        })?;
        let next = if let Some(transfer) = transfer {
            transfer.finish(&data)?
        } else {
            let isolated: Project =
                serde_json::from_slice(&data).context("invalid project snapshot")?;
            isolated.validate()?;
            isolated
        };
        let changes = next.changes_since(project);
        result.changed = changes != Default::default();
        if let Some(report) = &mut result.report {
            report.record(next.changed_paths(project));
        }
        if result.changed {
            crate::progress::detail(format_args!(
                "SANDBOX  {} added  |  {} modified  |  {} removed",
                changes.added, changes.modified, changes.removed
            ));
        }
        *project = next;
        Ok(result)
    }

    async fn transfer(&self, program: &str, input: Vec<u8>) -> Result<Vec<u8>> {
        let name = self.container.as_deref().context("missing container")?;
        let mut child = docker()
            .args(["exec", "-i", name, "python3", "-I", "-S", "-c", program])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut writer = child.stdin.take().context("missing snapshot writer")?;
        let mut reader = child
            .stdout
            .take()
            .context("missing snapshot reader")?
            .take(crate::project::MAX_WIRE + 1);
        timeout(Duration::from_secs(30), async {
            let mut data = Vec::new();
            let send = async move {
                let result = writer.write_all(&input).await;
                drop(writer);
                result
            };
            let ((), _, status) =
                tokio::try_join!(send, reader.read_to_end(&mut data), child.wait())?;
            ensure!(
                status.code() != Some(5) || program != crate::project::SAVE,
                "sandbox file has a hard link; use independent copies instead"
            );
            ensure!(
                status.success() && data.len() as u64 <= crate::project::MAX_WIRE,
                "invalid or oversized snapshot"
            );
            Ok(data)
        })
        .await
        .context("snapshot timeout")?
    }

    async fn execute(&mut self, script: &str, seconds: u64) -> Result<ToolResult> {
        self.execute_output(script, seconds, LIMIT)
            .await
            .map(CommandOutput::into_tool)
    }

    async fn execute_output(
        &mut self,
        script: &str,
        seconds: u64,
        limit: usize,
    ) -> Result<CommandOutput> {
        let started = std::time::Instant::now();
        let name = self.container.as_deref().context("no sandbox")?;
        let mut child = docker()
            .args(["exec", "-i", name, "bash", "--noprofile", "--norc", "-s"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut stdin = child.stdin.take().context("no stdin")?;
        let stdout = child.stdout.take().context("no stdout")?;
        let stderr = child.stderr.take().context("no stderr")?;
        timeout(Duration::from_secs(seconds), async {
            let send = async move {
                stdin.write_all(WHOLE_SCRIPT.as_bytes()).await?;
                stdin.write_all(script.as_bytes()).await?;
                drop(stdin);
                Ok::<_, std::io::Error>(())
            };
            let ((), (out, stdout_bytes), (err, stderr_bytes), status) = tokio::try_join!(
                send,
                capture(stdout, limit),
                capture(stderr, limit),
                child.wait()
            )?;
            let duration = started.elapsed();
            let code = status
                .code()
                .map_or_else(|| "signal".to_owned(), |v| v.to_string());
            if crate::progress::quiet() && !status.success() {
                eprintln!("Bash: failed (exit {code})");
            }
            crate::progress::detail(format_args!(
                "{} (exit {code})\n         stdout: {}  |  stderr: {}",
                crate::progress::bash_status(status.success()),
                stream_size(stdout_bytes, limit),
                stream_size(stderr_bytes, limit)
            ));
            Ok(CommandOutput {
                status,
                duration,
                stdout: out,
                stderr: err,
                truncated: stdout_bytes.max(stderr_bytes) > limit as u64,
            })
        })
        .await
        .with_context(|| {
            format!("Bash exceeded {seconds}s; increase --command-seconds for coding sessions")
        })?
    }

    /// Let an interrupted `docker run` finish before its container is removed.
    /// Killed earlier, it can leave the daemon to create the container after
    /// `docker rm` found nothing.
    async fn settle(&mut self) {
        if let Some(child) = &mut self.starting {
            if timeout(Duration::from_secs(10), child.wait())
                .await
                .is_err()
            {
                let _ = child.kill().await;
            }
            self.starting = None;
        }
    }

    pub async fn close(&mut self) -> Result<()> {
        self.settle().await;
        let active = Self::remove(&mut self.container).await;
        crate::finish(active, Self::remove(&mut self.suspended).await)
    }

    async fn remove(slot: &mut Option<String>) -> Result<()> {
        if let Some(name) = slot.as_deref() {
            let status = timeout(
                Duration::from_secs(10),
                docker()
                    .args(["rm", "-f", name])
                    .stdout(Stdio::null())
                    .status(),
            )
            .await??;
            ensure!(status.success(), "could not confirm cleanup of {name}");
            *slot = None;
        }
        Ok(())
    }
}

fn stream_size(bytes: u64, limit: usize) -> String {
    if bytes > limit as u64 {
        format!("{bytes} B (truncated)")
    } else {
        format!("{bytes} B")
    }
}

async fn capture(mut pipe: impl AsyncRead + Unpin, limit: usize) -> std::io::Result<(String, u64)> {
    let mut data = Vec::with_capacity(LIMIT);
    (&mut pipe)
        .take(limit as u64)
        .read_to_end(&mut data)
        .await?;
    let mut bytes = data.len() as u64;
    if data.len() < limit {
        return Ok((String::from_utf8_lossy(&data).into_owned(), bytes));
    }

    // The second half is a ring so even noisy builds retain the final
    // diagnostics without buffering the full log.
    let mut first = FirstDiagnostic::default();
    first.feed(&data);
    let (head, tail) = data.split_at_mut(limit / 2);
    let mut cursor = 0;
    loop {
        let n = pipe.read(&mut tail[cursor..]).await?;
        if n == 0 {
            break;
        }
        first.feed(&tail[cursor..cursor + n]);
        bytes += n as u64;
        cursor = (cursor + n) % tail.len();
    }
    if bytes == limit as u64 {
        return Ok((String::from_utf8_lossy(&data).into_owned(), bytes));
    }
    tail.rotate_left(cursor);
    let omitted = bytes - limit as u64;
    let excerpt = first.lost(head.len() as u64, bytes - tail.len() as u64);
    // An excerpt replaces the end of the head, so the byte limit still holds.
    let head = String::from_utf8_lossy(&head[..head.len() - excerpt.len()]);
    let tail = String::from_utf8_lossy(tail);
    let text = if excerpt.is_empty() {
        format!("{head}\n[truncated] {omitted} bytes omitted\n{tail}")
    } else {
        format!(
            "{head}\n[truncated] {omitted} bytes omitted around the first diagnostic:\n{}\n[truncated]\n{tail}",
            String::from_utf8_lossy(&excerpt)
        )
    };
    Ok((text, bytes))
}

#[cfg(test)]
#[tokio::test]
async fn stream_summary_counts_drained_bytes_without_growing_output() -> anyhow::Result<()> {
    for size in [0, LIMIT, LIMIT + 1, 3 * LIMIT] {
        let data = vec![b'x'; size];
        let (output, bytes) = capture(data.as_slice(), LIMIT).await?;
        assert_eq!(bytes, size as u64);
        assert_eq!(
            stream_size(bytes, LIMIT).contains("truncated"),
            size > LIMIT
        );
        if size > LIMIT {
            let half = "x".repeat(LIMIT / 2);
            let omitted = size - LIMIT;
            assert_eq!(
                output,
                format!("{half}\n[truncated] {omitted} bytes omitted\n{half}")
            );
        } else {
            assert_eq!(output, "x".repeat(size));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    mod files;
    mod incremental;
    mod phases;

    #[tokio::test]
    async fn long_output_keeps_first_and_last_diagnostics() -> Result<()> {
        let data = format!(
            "start\n{}private middle{}\nFAILED: final test",
            "a".repeat(LIMIT),
            "b".repeat(3 * LIMIT)
        );
        let (text, bytes) = capture(data.as_bytes(), LIMIT).await?;
        assert_eq!(bytes, data.len() as u64);
        assert!(text.starts_with("start\n") && text.ends_with("FAILED: final test"));
        assert!(text.contains("[truncated]") && !text.contains("private middle"));
        Ok(())
    }

    #[tokio::test]
    async fn long_output_keeps_the_first_error_from_the_middle() -> Result<()> {
        let noise = "compiling\n".repeat(2000);
        let error = "error[E0308]: mismatched types\n  --> src/a.rs:4:2\n";
        let data = format!("start\n{noise}{error}{noise}error: second\n{noise}FAILED: total");
        let (text, bytes) = capture(data.as_bytes(), LIMIT).await?;
        assert_eq!(bytes, data.len() as u64);
        assert!(text.starts_with("start\n") && text.ends_with("FAILED: total"));
        assert!(text.contains(error) && !text.contains("error: second"));
        let omitted = format!("[truncated] {} bytes omitted", data.len() - LIMIT);
        assert!(text.contains(&omitted), "{text}");
        // Original bytes stay within the limit; only fixed labels are added.
        assert!(text.len() <= LIMIT + 120);
        // No excerpt when the first error is already in the start or the end.
        for data in [
            format!("{error}{noise}error: second\n{noise}"),
            format!("{noise}{error}"),
        ] {
            let (text, _) = capture(data.as_bytes(), LIMIT).await?;
            assert!(text.contains(error) && !text.contains("first diagnostic"));
            assert!(!text.contains("error: second"));
        }
        // A line split by the head boundary is restored whole, without overlap.
        let data = format!("{}\n{error}{noise}", "x".repeat(LIMIT / 2 - 10));
        let (text, _) = capture(data.as_bytes(), LIMIT).await?;
        assert_eq!(text.matches("error[E0308]: mismatched types").count(), 1);
        assert!(!text.contains("error[E03\n"));
        Ok(())
    }

    #[test]
    fn reports_bound_paths_and_stay_out_of_the_compared_output() -> Result<()> {
        let mut report = Report {
            exit_code: Some(3),
            duration: Duration::from_millis(12),
            changed_paths: Vec::new(),
            paths_omitted: 0,
        };
        let names: Vec<_> = (0..40).map(|n| format!("{n}\nstdout:\n")).collect();
        report.record(names.iter().map(|n| (n.as_str(), "added")));
        report.record([("x".repeat(3000).as_str(), "added")].into_iter());
        let result = ToolResult {
            output: "exit status: 3\nstdout:\nresult: fake\nstderr:\n".into(),
            success: false,
            changed: true,
            report: Some(report),
        };
        assert!(!result.output.contains("duration_ms"));
        let text = result.into_output();
        let (header, streams) = text.split_once("\nstdout:\n").context("streams")?;
        assert_eq!(streams, "result: fake\nstderr:\n");
        let (status, line) = header.split_once("\nresult: ").context("result")?;
        assert_eq!(status, "exit status: 3");
        let value: serde_json::Value = serde_json::from_str(line)?;
        assert_eq!(value["exit_code"], 3);
        assert_eq!(value["duration_ms"], 12);
        assert_eq!(value["changed_paths"].as_array().map(Vec::len), Some(32));
        assert_eq!(value["paths_omitted"], 9);
        Ok(())
    }

    #[tokio::test]
    async fn check_does_not_forget_pending_cleanup() -> Result<()> {
        // A failed cleanup must not lose its ID to the next /verify. An
        // invalid snapshot lets us exercise the guard without starting Docker.
        let invalid = serde_json::from_str(r#"{"../bad":["",false]}"#)?;
        let mut shell = Shell {
            suspended: Some("pending-check".into()),
            ..Shell::default()
        };
        assert!(shell.check("true", &invalid, 1).await.is_err());
        assert_eq!(shell.suspended.as_deref(), Some("pending-check"));
        assert!(shell.container.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn failed_restore_clears_container_so_next_project_loads_cleanly() -> Result<()> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let make = |entries: &[(&str, &str)]| -> Result<crate::project::Project> {
            let map: serde_json::Map<String, serde_json::Value> = entries
                .iter()
                .map(|(k, v)| ((*k).into(), serde_json::json!([STANDARD.encode(v), false])))
                .collect();
            Ok(serde_json::from_value(map.into())?)
        };
        let mut broken = make(&[("a", "partial"), ("a/b", "collision")])?;
        let mut good = make(&[("hello.txt", "world")])?;
        let mut shell = Shell::default();
        let result = async {
            // `ensure!`, so that a failure still closes the shell below.
            ensure!(shell.code("true", &mut broken, 30, None).await.is_err());
            ensure!(shell.container.is_none(), "broken container kept");
            let ran = shell.code("cat hello.txt", &mut good, 30, None).await?;
            ensure!(
                ran.success && ran.output.contains("world"),
                "{}",
                ran.output
            );
            ensure!(good.manifest("hello.txt")?.as_deref() == Some("world"));
            ensure!(good.manifest("a")?.is_none());
            Ok::<_, anyhow::Error>(())
        }
        .await;
        crate::finish(result, shell.close().await)
    }

    #[tokio::test]
    async fn docker_roundtrip() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("input");
        fs::write(&file, "original")?;
        fs::write(dir.path().join(".private"), "hidden")?;
        let mut shell = Shell {
            source: Some(dir.path().into()),
            ..Shell::default()
        };
        let result=async {
            let first=shell.run("printf 'cat /input/input; echo 42' > task.sh\ncat /sys/fs/cgroup/memory.max /sys/fs/cgroup/cpu.max\nid -u").await?;
            let second=shell.run("bash task.sh; test ! -f /input/.private && echo filtered; echo changed >/input/input").await?;
            let large=shell.run("yes hi | head -c 9000").await?;
            Ok::<_,anyhow::Error>((first.output,second.output,large.output))
        }.await;
        shell.close().await?;
        let (first, second, large) = result?;
        assert!(
            first.contains("134217728")
                && first.contains("50000 100000")
                && first.contains("10001"),
            "{first}"
        );
        assert!(
            second.contains("original42")
                && second.contains("filtered")
                && second.contains("Read-only file system"),
            "{second}"
        );
        assert_eq!(fs::read_to_string(file)?, "original");
        assert!(large.contains("[truncated]"));
        Ok(())
    }

    #[tokio::test]
    async fn a_program_that_reads_input_cannot_consume_the_script() -> Result<()> {
        let mut shell = Shell::default();
        let result = async {
            let mut seen = Vec::new();
            for script in [
                "cat\nread -r line || echo no input\necho next\nexit 7",
                "printf 'a\\n' | cat\ncat <<'X'\n$b\nX\n(exit 3)",
                "set -u\necho \"$missing\"",
                "nosuchcommand",
                "",
            ] {
                let run = shell.run(script).await?;
                let code = run.report.as_ref().and_then(|r| r.exit_code);
                seen.push((code, run.output));
            }
            Ok::<_, anyhow::Error>(seen)
        }
        .await;
        let seen = crate::finish(result, shell.close().await)?;
        let codes: Vec<_> = seen.iter().map(|(code, _)| *code).collect();
        assert_eq!(codes, [7, 3, 1, 127, 0].map(Some), "{seen:?}");
        for (row, text) in [
            (0, "stdout:\nno input\nnext\n\nstderr:\n"),
            (1, "stdout:\na\n$b\n\nstderr:\n"),
            (2, "bash: line 2: missing: unbound variable"),
            (3, "bash: line 1: nosuchcommand: command not found"),
        ] {
            assert!(seen[row].1.contains(text), "{text:?} in {:?}", seen[row]);
        }
        Ok(())
    }

    /// Cancelling while Docker still creates the container must not let it
    /// appear after the cleanup already looked for it.
    #[tokio::test]
    async fn an_interrupted_start_leaves_no_container() -> Result<()> {
        let mut runs = tokio::task::JoinSet::new();
        for n in 0..16 {
            runs.spawn(async move {
                let mut shell = Shell::default();
                let cut = Duration::from_millis(40 * n);
                let _ = timeout(cut, shell.start(false)).await;
                let name = shell.container.clone();
                shell.close().await?;
                Ok::<_, anyhow::Error>((cut, name))
            });
        }
        let mut names = Vec::new();
        while let Some(run) = runs.join_next().await {
            if let (cut, Some(name)) = run?? {
                names.push((cut, name));
            }
        }
        // A late creation would land well within this time.
        tokio::time::sleep(Duration::from_secs(3)).await;
        let mut left = Vec::new();
        for (cut, name) in names {
            let filter = format!("name={name}");
            let found = docker()
                .args(["ps", "-aq", "--filter", &filter])
                .output()
                .await?;
            ensure!(found.status.success(), "docker ps failed");
            if !found.stdout.is_empty() {
                left.push(cut);
                Shell::remove(&mut Some(name)).await?;
            }
        }
        assert!(left.is_empty(), "containers left after cuts at {left:?}");
        Ok(())
    }
}
