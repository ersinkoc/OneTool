//! Compare identical serde_json input, including executable bits and key order.
use super::BYTES;
use crate::{project::Project, session::verify};
use anyhow::Result;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::time::Instant;

fn buffered(project: &Project) -> Result<String> {
    Ok(STANDARD.encode(Sha256::digest(serde_json::to_vec(project)?)))
}

#[test]
fn canonical_digest_matches_buffered_for_modes_and_binary_data() -> Result<()> {
    let empty = Project::default();
    assert_eq!(verify::digest(&empty)?, buffered(&empty)?);
    let mut snapshot = json!({"δ/工具": ["AP8=", false], "a": ["",false]});
    let plain: Project = serde_json::from_value(snapshot.clone())?;
    snapshot["δ/工具"][1] = json!(true);
    let executable: Project = serde_json::from_value(snapshot)?;
    for project in [&plain, &executable] {
        project.validate()?;
        assert_eq!(verify::digest(project)?, buffered(project)?);
    }
    assert_ne!(verify::digest(&plain)?, verify::digest(&executable)?);
    Ok(())
}

#[test]
fn canonical_digest_comparison() -> Result<()> {
    for files in [16, 4096] {
        let encoded = STANDARD.encode(vec![b'x'; BYTES / files]);
        let entries = (0..files)
            .map(|i| (format!("f{i:04}.txt"), json!([encoded, i % 2 == 0])))
            .collect::<serde_json::Map<_, _>>();
        let project: Project = serde_json::from_value(serde_json::Value::Object(entries))?;
        project.validate()?;
        let start = Instant::now();
        let baseline = buffered(&project)?;
        let buffered_us = start.elapsed().as_micros();
        let start = Instant::now();
        let actual = verify::digest(&project)?;
        let stream_us = start.elapsed().as_micros();
        assert_eq!(actual, baseline);
        let size = serde_json::to_vec(&project)?.len();
        eprintln!(
            "DIGEST files={files} json_bytes={size} buffered_us={buffered_us} stream_us={stream_us}"
        );
    }
    Ok(())
}
