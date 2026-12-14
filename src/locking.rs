//! Lock stable sidecars, never the JSON files replaced by atomic saves.
use anyhow::{Context, Result};
use std::{
    fs::{File, TryLockError},
    path::Path,
    time::Duration,
};
use tokio::time::{sleep, timeout};

pub fn open(path: &Path) -> Result<File> {
    Ok(File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?)
}

// A blocking File::lock would prevent Ctrl+C on the single-threaded runtime.
pub async fn acquire(path: &Path) -> Result<File> {
    let file = open(path)?;
    timeout(Duration::from_secs(125), async {
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(TryLockError::WouldBlock) => sleep(Duration::from_millis(25)).await,
                Err(TryLockError::Error(e)) => return Err(e.into()),
            }
        }
    })
    .await
    .context("timed out waiting for another OneTool process")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "current_thread")]
    async fn waiting_can_be_cancelled_and_retried_without_truncating() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("session.lock");
        std::fs::write(&path, "existing")?;
        let owner = acquire(&path).await?;
        assert!(
            timeout(Duration::from_millis(50), acquire(&path))
                .await
                .is_err()
        );
        drop(owner);
        drop(timeout(Duration::from_secs(2), acquire(&path)).await??);
        assert_eq!(std::fs::read_to_string(path)?, "existing");
        Ok(())
    }

    #[tokio::test(flavor = "current_thread")]
    async fn missing_parent_is_not_created() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let parent = dir.path().join("missing");
        let err = acquire(&parent.join("session.lock")).await.unwrap_err();
        let cause = err.downcast_ref::<std::io::Error>().unwrap();
        assert_eq!(cause.kind(), std::io::ErrorKind::NotFound);
        assert!(!parent.exists());
        Ok(())
    }
}
