//! Test-only object store for project, workspace and review snapshots.
//! Each fixture owns a private temporary directory and has a single writer.
use super::{BYTES, Session};
use crate::session::write_json;
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};

mod migration;
mod recovery;

const SNAPSHOTS: [&str; 2] = ["/project", "/workspace/before"];
const MANIFEST: &str = "manifest.json";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    sha256: String,
    executable: bool,
}

fn digest(bytes: &[u8]) -> String {
    use std::fmt::Write;
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut key, byte| {
            write!(key, "{byte:02x}").expect("writing to a String cannot fail");
            key
        })
}

fn read_file(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let meta = path.symlink_metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= limit,
        "invalid storage file"
    );
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= limit, "oversized storage file");
    Ok(bytes)
}

fn load_object(dir: &Path, key: &str, remaining: usize) -> Result<Vec<u8>> {
    ensure!(
        key.len() == 64
            && key
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f')),
        "invalid object key"
    );
    let bytes = read_file(&dir.join(key), remaining as u64)?;
    ensure!(digest(&bytes) == key, "object digest mismatch");
    Ok(bytes)
}

#[derive(Default)]
struct Writes {
    objects: usize,
    payload: usize,
}

const OBJECT_VERSION: u64 = 1;

fn snapshot_paths(manifest: &Value) -> Vec<&'static str> {
    SNAPSHOTS
        .into_iter()
        .chain(["/review/Baseline", "/review/Changes/originals"])
        .filter(|p| manifest.pointer(p).is_some_and(|v| !v.is_null()))
        .collect()
}

fn validate_snapshots(session: &Session) -> Result<()> {
    // The session version gates host publication, independently of object layout.
    ensure!(
        match session.version {
            1 => session.policy.automatic() && !session.held,
            2 => !session.policy.automatic() && session.workspace.is_some(),
            _ => false,
        },
        "unsupported session version or publication policy"
    );
    let before = session.workspace.as_ref().and_then(|w| w.baseline());
    if session.held || (session.active.is_some() && session.workspace.is_some()) {
        ensure!(before.is_some(), "missing baseline");
    }
    if let Some(snapshot) = before {
        snapshot.validate()?;
    }
    session.project.validate()?;
    if let Some(review) = &session.review {
        review.validate(&session.project)?;
    }
    Ok(())
}

// sync_all on a file does not flush its new directory entry on Unix.
// On Windows this prototype tests process interruption, not power loss.
fn sync_directory(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    fs::File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

fn save(dir: &Path, session: &Session) -> Result<Writes> {
    save_with_sync(dir, session, sync_directory)
}

fn save_with_sync(
    dir: &Path,
    session: &Session,
    sync_objects: impl FnOnce(&Path) -> std::io::Result<()>,
) -> Result<Writes> {
    validate_snapshots(session)?;
    let mut manifest = serde_json::to_value(session)?;
    manifest["object_version"] = json!(OBJECT_VERSION);
    let mut writes = Writes::default();
    for pointer in snapshot_paths(&manifest) {
        let files = manifest
            .pointer_mut(pointer)
            .and_then(Value::as_object_mut)
            .context("missing snapshot")?;
        for file in files.values_mut() {
            let (encoded, executable): (String, bool) = serde_json::from_value(file.take())?;
            let bytes = STANDARD.decode(encoded)?;
            let sha256 = digest(&bytes);
            let path = dir.join(&sha256);
            if path.try_exists()? {
                ensure!(
                    load_object(dir, &sha256, bytes.len())? == bytes,
                    "wrong existing object"
                );
            } else {
                let mut temp = tempfile::NamedTempFile::new_in(dir)?;
                temp.write_all(&bytes)?;
                temp.as_file().sync_all()?;
                temp.persist_noclobber(path)?;
                writes.objects += 1;
                writes.payload += bytes.len();
            }
            *file = serde_json::to_value(Reference { sha256, executable })?;
        }
    }
    // A previous attempt may have left complete but uncommitted objects.
    // Always run the barrier, even when every digest was reused.
    sync_objects(dir).context("sync objects before publishing manifest")?;
    write_json(dir, MANIFEST, &manifest)?;
    sync_directory(dir).context("manifest replaced; durability unconfirmed")?;
    Ok(writes)
}

fn load(dir: &Path) -> Result<Session> {
    let mut manifest: Value =
        serde_json::from_slice(&read_file(&dir.join(MANIFEST), 32 * 1024 * 1024)?)?;
    match manifest.get("object_version") {
        Some(v) => ensure!(
            v.as_u64() == Some(OBJECT_VERSION),
            "unsupported object version"
        ),
        // The unversioned prototype required a synchronized baseline and no review.
        None => ensure!(
            manifest
                .pointer("/workspace/before")
                .is_some_and(Value::is_object)
                && manifest.get("review").is_none(),
            "unrecognized legacy object manifest"
        ),
    }
    for pointer in snapshot_paths(&manifest) {
        let files = manifest
            .pointer_mut(pointer)
            .and_then(Value::as_object_mut)
            .context("missing snapshot")?;
        ensure!(files.len() <= 4096, "too many entries");
        let mut remaining = BYTES;
        for file in files.values_mut() {
            let reference: Reference = serde_json::from_value(file.take())?;
            let data = load_object(dir, &reference.sha256, remaining)?;
            remaining -= data.len();
            *file = json!([STANDARD.encode(data), reference.executable]);
        }
    }
    let mut session: Session = serde_json::from_value(manifest)?;
    validate_snapshots(&session)?;
    session.restore_context()?;
    Ok(session)
}

// Run after the full-snapshot probes, against the same initial and final states.
// Include the baseline, tool history and all other session fields in both sizes.
pub(super) fn compare(
    initial: &[u8],
    state: &Session,
    files: usize,
    modified: usize,
) -> Result<Value> {
    use std::time::Instant;
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let before: Session = serde_json::from_slice(initial)?;
    let started = Instant::now();
    let first = save(dir, &before)?;
    let first_ns = started.elapsed().as_nanos();
    ensure!((first.objects, first.payload) == (files, BYTES));
    let first_bytes = first.payload as u64 + fs::metadata(dir.join(MANIFEST))?.len();
    ensure!(serde_json::to_value(load(dir)?)? == serde_json::to_value(&before)?);

    let started = Instant::now();
    let writes = save(dir, state)?;
    let save_ns = started.elapsed().as_nanos();
    ensure!(writes.objects == modified && writes.payload == modified * (BYTES / files));
    let manifest_bytes = fs::metadata(dir.join(MANIFEST))?.len();
    let started = Instant::now();
    let restored = load(dir)?;
    let reload_ns = started.elapsed().as_nanos();
    ensure!(serde_json::to_value(&restored)? == serde_json::to_value(state)?);
    let written = writes.payload as u64 + manifest_bytes;
    let mut retained = 0;
    for entry in fs::read_dir(dir)? {
        retained += entry?.metadata()?.len();
    }
    ensure!(retained == first.payload as u64 + written);
    Ok(json!({
        "fixture":"objects/v1", "first_bytes":first_bytes, "first_ns":first_ns,
        "new_objects":writes.objects, "payload_bytes":writes.payload,
        "manifest_bytes":manifest_bytes, "written_bytes":written, "retained_bytes":retained,
        "save_ns":save_ns, "reload_ns":reload_ns,
    }))
}

fn fixture() -> Result<Session> {
    let mut s = Session::new("demo".into(), None, ["Edit fixture".into()].into())?;
    s.review = None;
    s.project = serde_json::from_value(json!({"δ.bin":["AP8=",false],"run":["AP8=",true]}))?;
    s.workspace = Some(serde_json::from_value(
        json!({"root":"fixture","before":s.project}),
    )?);
    s.begin_context()?;
    Ok(s)
}

#[test]
fn shared_bytes_keep_distinct_modes_and_survive_mode_edits() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut s = fixture()?;
    let first = save(tmp.path(), &s)?;
    assert_eq!((first.objects, first.payload), (1, 2));
    assert_eq!(
        serde_json::to_value(load(tmp.path())?)?,
        serde_json::to_value(&s)?
    );
    s.project = serde_json::from_value(json!({"δ.bin":["AP8=",true],"run":["AP8=",true]}))?;
    s.edited_context()?;
    assert_eq!(save(tmp.path(), &s)?.objects, 0);
    assert_eq!(
        serde_json::to_value(load(tmp.path())?)?,
        serde_json::to_value(&s)?
    );
    Ok(())
}

#[test]
fn reject_corrupt_reuse_and_missing_objects() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let s = fixture()?;
    save(dir, &s)?;
    let before = fs::read(dir.join(MANIFEST))?;
    let object = dir.join(digest(&[0, 255]));
    fs::write(&object, [0, 254])?;
    assert!(load(dir).is_err());
    assert!(save(dir, &s).is_err());
    assert_eq!(fs::read(dir.join(MANIFEST))?, before);
    fs::remove_file(object)?;
    assert!(load(dir).is_err());
    Ok(())
}

#[test]
fn invalid_keys_missing_modes_and_unsafe_paths_are_rejected() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    save(dir, &fixture()?)?;
    let original: Value = serde_json::from_slice(&fs::read(dir.join(MANIFEST))?)?;
    for pointer in SNAPSHOTS {
        for field in ["sha256", "executable", "path"] {
            let mut manifest = original.clone();
            let files = manifest
                .pointer_mut(pointer)
                .and_then(Value::as_object_mut)
                .context("snapshot")?;
            let mut entry = files.remove("run").context("missing entry")?;
            let name = match field {
                "sha256" => {
                    entry[field] = json!("../not-an-object");
                    "run"
                }
                "executable" => {
                    entry.as_object_mut().context("missing mode")?.remove(field);
                    "run"
                }
                _ => "../bad",
            };
            files.insert(name.into(), entry);
            write_json(dir, MANIFEST, &manifest)?;
            assert!(load(dir).is_err(), "{pointer} {field}");
        }
    }
    Ok(())
}
