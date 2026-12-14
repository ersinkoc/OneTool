//! One synchronized capture. The immutable source is the immediately preceding
//! sandbox snapshot, never the publication baseline or a file on the host.
use super::{BTreeMap, Context, Project, Result, ensure};
use std::collections::BTreeSet;

pub(crate) struct Transfer<'a> {
    previous: &'a Project,
    selected: BTreeMap<String, Option<String>>,
}

impl Project {
    pub(crate) fn transfer_for(&self, paths: BTreeSet<String>) -> Result<Transfer<'_>> {
        let mut selected = BTreeMap::new();
        for path in paths {
            let digest = self.file_digest(&path)?;
            selected.insert(path, digest);
        }
        Ok(Transfer {
            previous: self,
            selected,
        })
    }
}

impl Transfer<'_> {
    pub(crate) fn request(&self) -> Result<Vec<u8>> {
        Ok(serde_json::to_vec(&self.selected)?)
    }

    pub(crate) fn finish(mut self, data: &[u8]) -> Result<Project> {
        // A list rather than a JSON map makes duplicate paths observable.
        type Entry = (String, bool, String, Option<String>);
        let entries: Vec<Entry> =
            serde_json::from_slice(data).context("invalid snapshot response")?;
        ensure!(
            entries.len() == self.selected.len(),
            "sandbox files changed while taking the snapshot; avoid background writers"
        );
        let mut next = Project::default();
        for (path, executable, digest, body) in entries {
            let expected = self
                .selected
                .remove(&path)
                .context("unexpected or duplicate snapshot path")?;
            if let Some(encoded) = body {
                next.0.insert(path.clone(), (encoded, executable));
                ensure!(
                    next.file_digest(&path)?.as_deref() == Some(&digest),
                    "snapshot content digest mismatch"
                );
            } else {
                ensure!(
                    expected.as_ref() == Some(&digest),
                    "unknown snapshot reference"
                );
                let (encoded, _) = self
                    .previous
                    .0
                    .get(&path)
                    .context("missing snapshot source")?;
                next.0.insert(path, (encoded.clone(), executable));
            }
        }
        next.validate()?;
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn incremental_transfer_rejects_bad_entries_without_replacing_the_source() -> Result<()> {
        let source: Project =
            serde_json::from_value(json!({"a": ["YQ==",false], "b":["Yg==",true]}))?;
        let saved = serde_json::to_vec(&source)?;
        let digest = source.file_digest("a")?.context("a missing")?;
        let a = json!(["a", true, digest, null]);
        let request = || source.transfer_for(["a".into(), "b".into()].into());
        for reply in [
            json!([a]),
            json!([a, a]),
            json!([a, ["missing", false, digest, "YQ=="]]),
            json!([a, ["b", false, digest, null]]),
            json!([a, ["b", false, digest, "Yg=="]]),
            json!([a, ["b", false, digest, "!!!"]]),
            json!([a, ["b", false, digest]]),
        ] {
            ensure!(request()?.finish(&serde_json::to_vec(&reply)?).is_err());
        }
        let new = source.transfer_for(["new".into()].into())?;
        ensure!(
            new.finish(&serde_json::to_vec(&json!([["new", false, digest, null]]))?)
                .is_err()
        );
        ensure!(serde_json::to_vec(&source)? == saved);
        ensure!(
            source
                .transfer_for(BTreeSet::new())?
                .finish(b"[]")?
                .tool_paths()
                .is_empty()
        );
        Ok(())
    }
}
