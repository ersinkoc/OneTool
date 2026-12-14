//! The coding contract extends the existing shell namespace, never the host API.
#[cfg(test)]
mod tests;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

fn function(name: &str, description: &str, properties: Value) -> Value {
    let required: Vec<_> = properties
        .as_object()
        .into_iter()
        .flat_map(|p| p.keys())
        .collect();
    json!({"type":"function", "name": name, "description": description, "strict": true,
        "parameters":{"type":"object", "properties":properties, "required":required,
                      "additionalProperties":false}})
}

pub fn coding(bash: Value) -> Value {
    let path = json!({"type":"string","description":"Relative UTF-8 project file path under /work, using /; no links or dot components."});
    let line = json!({"type":"integer","minimum":1,"maximum":8388609});
    json!([
        bash,
        function(
            "read_file",
            "Read numbered UTF-8 lines, 1-based inclusive, at most 200 lines and 8 KiB. Narrow the range if truncated.",
            json!({"path":path,"start_line":line,"end_line":line})
        ),
        function(
            "search",
            "Find a case-sensitive single-line literal (1-512 bytes) in project text. Returns path:line:text, up to 100 lines and 8 KiB.",
            json!({"query":{"type":"string"}})
        ),
        function(
            "apply_patch",
            "Replace one exact, unique old_text in an existing UTF-8 project file with new_text (each up to 8192 bytes). Include context to disambiguate. No file deletion. Read again on conflict.",
            json!({"path":path,"old_text":{"type":"string"},"new_text":{"type":"string"}})
        )
    ])
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Read {
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Search {
    pub query: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    pub path: String,
    pub old_text: String,
    pub new_text: String,
}

#[derive(Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum FileCall {
    ReadFile(Read),
    Search(Search),
    ApplyPatch(Patch),
}

impl FileCall {
    pub fn parse(name: &str, raw: &str) -> Result<Self> {
        let call = match name {
            "read_file" => {
                let a: Read = serde_json::from_str(raw).context("invalid read_file arguments")?;
                ensure!(
                    a.start_line > 0
                        && a.end_line <= 8388609
                        && a.end_line >= a.start_line
                        && a.end_line - a.start_line < 200,
                    "invalid read_file range"
                );
                Self::ReadFile(a)
            }
            "search" => {
                let a: Search = serde_json::from_str(raw).context("invalid search arguments")?;
                ensure!(
                    !a.query.is_empty()
                        && a.query.len() <= 512
                        && !a.query.contains(['\n', '\r', '\0']),
                    "invalid search literal"
                );
                Self::Search(a)
            }
            "apply_patch" => {
                let a: Patch =
                    serde_json::from_str(raw).context("invalid apply_patch arguments")?;
                ensure!(
                    !a.old_text.is_empty()
                        && a.old_text != a.new_text
                        && [&a.old_text, &a.new_text]
                            .iter()
                            .all(|s| s.len() <= 8192 && !s.contains('\0')),
                    "invalid patch text"
                );
                Self::ApplyPatch(a)
            }
            _ => bail!("unknown coding tool"),
        };
        if let Some(path) = call.path() {
            ensure!(
                path.len() <= 1024 && path.split('/').all(crate::project::sync::eligible),
                "expected an eligible relative project path"
            );
        }
        Ok(call)
    }

    pub fn path(&self) -> Option<&str> {
        match self {
            Self::ReadFile(a) => Some(&a.path),
            Self::ApplyPatch(a) => Some(&a.path),
            Self::Search(_) => None,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::ReadFile(_) => "read_file",
            Self::Search(_) => "search",
            Self::ApplyPatch(_) => "apply_patch",
        }
    }
}
