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

pub fn coding(mut bash: Value) -> Value {
    if let Some(Value::String(text)) = bash.get_mut("description") {
        text.push_str(" A JSON result line below the exit status gives exit_code, duration_ms and changed_paths saved in the project (bounded; paths_omitted counts the rest).");
    }
    let path = json!({"type":"string","description":"Relative UTF-8 project file path under /work, using /; no links or dot components."});
    let line = json!({"type":"integer","minimum":1,"maximum":MAX_LINE});
    let range = json!({"path":{"type":["string","null"],"description":"Another file; null for the first path."},
        "start_line":line,"end_line":line});
    let text = json!({"type":"string"});
    let edit = json!({"path":path,"old_text":text,"new_text":text});
    json!([
        bash,
        function(
            "read_file",
            "Read numbered UTF-8 lines, 1-based inclusive, at most 200 lines and 8 KiB in total. Use more_ranges for up to 7 other ranges, in the same file or others; read files you need together in one call. With outline true, list only likely declarations or headings in the ranges, which may then span the whole file. If truncated, continue from the reported line or narrow the range.",
            json!({"path":path,"start_line":line,"end_line":line,
                "more_ranges":list(range, MAX_RANGES - 1),
                "outline":{"type":["boolean","null"]}})
        ),
        function(
            "search",
            "Find a single-line literal (up to 512 bytes) in project text, case-sensitive unless ignore_case is true. Returns path:line:text ordered by path and line, up to 100 lines and 8 KiB. An empty query lists file paths instead. If truncated, repeat the call with after set to the reported path:line.",
            json!({"query":text,
                "glob":{"type":["string","null"],"description":"Limit to a file, directory or gitignore-style glob, such as src, *.rs or src/**/*.py."},
                "ignore_case":{"type":["boolean","null"]},
                "after":{"type":["string","null"],"description":"Continue after this path:line."}})
        ),
        function(
            "apply_patch",
            "Replace one exact, unique old_text in an existing UTF-8 project file with new_text (each up to 8192 bytes). Use more_edits for up to 15 related edits in the same or other files (16384 bytes of text in total). Every old_text must match the files as they are before the call, without overlaps; if any edit fails, no file changes. Include context to disambiguate. No file deletion. Read again on conflict.",
            json!({"path":path,"old_text":text,"new_text":text,
                "more_edits":list(edit, MAX_EDITS - 1)})
        )
    ])
}

const MAX_LINE: u32 = 8_388_609;
const MAX_RANGES: usize = 8;
const MAX_EDITS: usize = 16;
const MAX_TEXT: usize = 8192;

// Optional arguments are nullable because strict schemas require every key.
fn list(properties: Value, max: usize) -> Value {
    let mut item = function("", "", properties)["parameters"].take();
    item["type"] = json!("object");
    json!({"type":["array","null"],"maxItems":max,"items":item})
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Range {
    /// Another file than the first one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub start_line: u32,
    pub end_line: u32,
}

// Checkpoints keep the tool definitions they started with. Arguments added
// later must stay optional so calls from older sessions still parse.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Read {
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub more_ranges: Option<Vec<Range>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<bool>,
}

impl Read {
    /// Path, first and last line of every range, in request order.
    pub fn ranges(&self) -> impl Iterator<Item = (&str, u32, u32)> {
        let first = (self.path.as_str(), self.start_line, self.end_line);
        std::iter::once(first).chain(self.more_ranges.iter().flatten().map(|r| {
            let path = r.path.as_deref().unwrap_or(&self.path);
            (path, r.start_line, r.end_line)
        }))
    }

    pub fn several_files(&self) -> bool {
        self.ranges().any(|(path, ..)| path != self.path)
    }

    pub fn outline(&self) -> bool {
        self.outline == Some(true)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Search {
    pub query: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glob: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignore_case: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

impl Search {
    /// Narrow the eligible checkpoint paths, never add to them. Errors are
    /// model-correctable feedback, not a reason to pause the task.
    pub fn select<'a>(&self, mut paths: Vec<&'a str>) -> Result<Vec<&'a str>> {
        if let Some(glob) = &self.glob {
            let glob = glob.strip_prefix("./").unwrap_or(glob);
            ensure!(
                !glob.starts_with(['!', '#']),
                "Invalid glob; use a path or a positive pattern"
            );
            // Literal names win, so brackets in real paths need no escaping.
            let literal = glob.trim_end_matches('/');
            let mut builder = ignore::gitignore::GitignoreBuilder::new("");
            builder
                .add_line(None, glob)
                .map_err(|_| anyhow::anyhow!("Invalid glob; use a path or a positive pattern"))?;
            let matcher = builder.build().context("Invalid glob")?;
            paths.retain(|path| {
                matches!(literal, "" | ".")
                    || path
                        .strip_prefix(literal)
                        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                    || matcher.matched_path_or_any_parents(path, false).is_ignore()
            });
        }
        if let Some(after) = &self.after {
            let path = after
                .rsplit_once(':')
                .filter(|(_, line)| line.parse::<u32>().is_ok())
                .map(|(path, _)| path)
                .context("Invalid after; use the path:line from a truncated result")?;
            paths.retain(|p| *p >= path);
        }
        Ok(paths)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub path: String,
    pub old_text: String,
    pub new_text: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    pub path: String,
    pub old_text: String,
    pub new_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub more_edits: Option<Vec<Edit>>,
}

impl Patch {
    pub fn more(&self) -> &[Edit] {
        self.more_edits.as_deref().unwrap_or_default()
    }

    fn texts(&self) -> impl Iterator<Item = (&str, &str)> {
        std::iter::once((self.old_text.as_str(), self.new_text.as_str())).chain(
            self.more()
                .iter()
                .map(|e| (e.old_text.as_str(), e.new_text.as_str())),
        )
    }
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
                    a.ranges().count() <= MAX_RANGES
                        && a.ranges().all(|(_, start, end)| start > 0
                            && end <= MAX_LINE
                            && end >= start
                            && (a.outline() || end - start < 200)),
                    "invalid read_file range; lines start at 1, end_line is not before start_line, up to 200 lines in total and 8 ranges"
                );
                Self::ReadFile(a)
            }
            "search" => {
                let a: Search = serde_json::from_str(raw).context("invalid search arguments")?;
                ensure!(
                    a.query.len() <= 512 && !a.query.contains(['\n', '\r', '\0']),
                    "invalid search literal; query is one line of up to 512 bytes"
                );
                ensure!(
                    [&a.glob, &a.after]
                        .into_iter()
                        .flatten()
                        .all(|s| s.len() <= 1088 && !s.contains(char::is_control)),
                    "invalid search filter"
                );
                Self::Search(a)
            }
            "apply_patch" => {
                let a: Patch =
                    serde_json::from_str(raw).context("invalid apply_patch arguments")?;
                ensure!(
                    a.texts().count() <= MAX_EDITS
                        && a.texts().all(|(old, new)| !old.is_empty()
                            && old != new
                            && [old, new]
                                .iter()
                                .all(|s| s.len() <= MAX_TEXT && !s.contains('\0')))
                        // A group may not outgrow the largest single patch.
                        && a.texts()
                            .map(|(old, new)| old.len() + new.len())
                            .sum::<usize>()
                            <= 2 * MAX_TEXT,
                    "invalid patch text; old_text must not be empty or equal new_text, each up to 8192 bytes, 16384 in total, 16 edits"
                );
                Self::ApplyPatch(a)
            }
            _ => bail!("unknown coding tool"),
        };
        for path in call.paths() {
            ensure!(
                path.len() <= 1024 && path.split('/').all(crate::project::sync::eligible),
                "expected an eligible relative project path using /, without links or dot components"
            );
        }
        Ok(call)
    }

    /// Files addressed by name, in call order. A group may repeat a path.
    pub fn paths(&self) -> Vec<&str> {
        match self {
            Self::ReadFile(a) => a.ranges().map(|(path, ..)| path).collect(),
            Self::ApplyPatch(a) => std::iter::once(&a.path)
                .chain(a.more().iter().map(|e| &e.path))
                .map(String::as_str)
                .collect(),
            Self::Search(_) => Vec::new(),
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
