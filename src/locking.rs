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
