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

const IMAGE: &str =
    "debian@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e";
const LIMIT: usize = 8192;

#[derive(Default)]
pub struct Shell {
    pub source: Option<PathBuf>,
    container: Option<String>,
    snapshot: Option<tempfile::TempDir>,
}

// Only expose regular files, never a live host tree (including sockets or links).
fn copy_inputs(from: &Path, to: &Path, left: &mut u64, entries: &mut usize) -> Result<()> {
    for item in fs::read_dir(from)? {
        let item = item?;
        *entries = entries
            .checked_sub(1)
            .context("source exceeds 4096 entries")?;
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
                .context("source exceeds 32 MiB")?;
            let mut input = fs::File::open(item.path())?;
            std::io::copy(&mut input, &mut fs::File::create_new(dest)?)?;
        }
    }
    Ok(())
}

fn docker() -> Command {
    let mut cmd = Command::new("docker");
    cmd.kill_on_drop(true).stdin(Stdio::null());
    cmd
}

impl Shell {
    async fn start(&mut self) -> Result<()> {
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
            "--memory=128m",
            "--memory-swap=128m",
            "--cpus=0.5",
            "--log-driver=none",
            "--tmpfs=/tmp:rw,nosuid,nodev,size=64m,mode=1777",
            "--workdir=/tmp",
            "--env=HOME=/tmp",
        ]);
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
            copy_inputs(&root, &input, &mut (32 * 1024 * 1024), &mut 4096)?;
            let path = input.to_str().context("non-UTF8 temp path")?;
            ensure!(!path.contains([',', '"']), "unsupported Docker mount path");
            cmd.arg("--mount")
                .arg(format!("type=bind,src={path},dst=/input,readonly"));
            self.snapshot = Some(temp);
        }
        self.container = Some(name);
        let status = timeout(
            Duration::from_secs(90),
            cmd.args([IMAGE, "sleep", "930"])
                .stdout(Stdio::null())
                .status(),
        )
        .await??;
        ensure!(
            status.success(),
            "failed to start isolated Bash; check Linux Docker"
        );
        Ok(())
    }

    pub async fn run(&mut self, script: &str) -> Result<String> {
        if self.container.is_none() {
            self.start().await?;
        }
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
        timeout(Duration::from_secs(30), async {
            let send = async move {
                stdin.write_all(script.as_bytes()).await?;
                drop(stdin);
                Ok::<_, std::io::Error>(())
            };
            let ((), out, err, status) =
                tokio::try_join!(send, capture(stdout), capture(stderr), child.wait())?;
            Ok(format!("{status}\nstdout:\n{out}\nstderr:\n{err}"))
        })
        .await
        .context("Bash timeout")?
    }

    pub async fn close(&mut self) -> Result<()> {
        if let Some(name) = self.container.take() {
            let status = timeout(
                Duration::from_secs(10),
                docker()
                    .args(["rm", "-f", &name])
                    .stdout(Stdio::null())
                    .status(),
            )
            .await??;
            ensure!(status.success(), "could not confirm cleanup of {name}");
        }
        Ok(())
    }
}

async fn capture(mut pipe: impl AsyncRead + Unpin) -> std::io::Result<String> {
    let mut data = Vec::new();
    (&mut pipe).take(8193).read_to_end(&mut data).await?;
    let clipped = data.len() > LIMIT;
    data.truncate(LIMIT);
    if clipped {
        tokio::io::copy(&mut pipe, &mut tokio::io::sink()).await?;
        data.extend_from_slice(b"\n[truncated]");
    }
    Ok(String::from_utf8_lossy(&data).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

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
            Ok::<_,anyhow::Error>((first,second,large))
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
}
