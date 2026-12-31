//! Offline hints from root manifests: line based, without resolving anything.
use std::collections::BTreeMap;

/// Split at `sep` outside quotes, brackets and braces.
fn split(text: &str, sep: char) -> Vec<&str> {
    let (mut parts, mut start, mut depth) = (Vec::new(), 0, 0i32);
    let mut quote = None;
    let mut escaped = false;
    for (at, c) in text.char_indices() {
        if let Some(open) = quote {
            if c == open && !escaped {
                quote = None;
            }
            escaped = open == '"' && c == '\\' && !escaped;
        } else if c == sep && depth <= 0 {
            parts.push(text[start..at].trim());
            start = at + c.len_utf8();
        } else {
            match c {
                '"' | '\'' => quote = Some(c),
                '[' | '{' => depth += 1,
                ']' | '}' => depth -= 1,
                _ => {}
            }
        }
    }
    parts.push(text[start..].trim());
    parts
}

fn code(line: &str) -> &str {
    // A comment may follow an unclosed bracket, so do not count depth here.
    let mut quote = None;
    for (at, c) in line.char_indices() {
        match quote {
            Some(open) if c == open => quote = None,
            None if c == '#' => return line[..at].trim(),
            None if matches!(c, '"' | '\'') => quote = Some(c),
            _ => {}
        }
    }
    line.trim()
}

fn bare(text: &str) -> &str {
    text.trim().trim_matches(['"', '\''])
}

/// Whether one property of a dependency says that its source is in the project.
fn local(key: &str, value: &str) -> bool {
    match bare(key) {
        // The snapshot has nothing outside the project root.
        "path" => {
            let path = bare(value);
            !(path.starts_with("..") || path.starts_with(['/', '\\']) || path.contains(':'))
        }
        // Judged where [workspace.dependencies] defines it.
        "workspace" => bare(value) == "true",
        _ => false,
    }
}

fn is_list(name: &str) -> bool {
    matches!(
        bare(name).replace('_', "-").as_str(),
        "dependencies" | "dev-dependencies" | "build-dependencies"
    )
}

/// Whether Cargo.toml names a dependency from a registry, Git or outside the project.
pub(super) fn cargo_gap(manifest: &str) -> bool {
    // Each dependency by table and name, with whether a line made it local.
    let mut found = BTreeMap::<(String, String), bool>::new();
    let mut list = None;
    let mut entry = None;
    for line in manifest.lines().map(code) {
        if let Some(header) = line.strip_prefix('[') {
            (list, entry) = (None, None);
            let header = header.trim_end_matches(']');
            let names = split(header, '.');
            if !matches!(bare(names[0]), "target" | "workspace") && !is_list(names[0]) {
                continue;
            }
            if let Some(at) = names.iter().position(|name| is_list(name)) {
                let table = names[..=at].join(".");
                match names.get(at + 1) {
                    Some(name) => {
                        let key = (table, bare(name).to_owned());
                        found.entry(key.clone()).or_default();
                        entry = Some(key);
                    }
                    None => list = Some(table),
                }
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.starts_with([']', '}']) {
            continue;
        }
        if let Some(entry) = &entry {
            *found.entry(entry.clone()).or_default() |= local(key, value);
        } else if let Some(table) = &list {
            let names = split(key, '.');
            let is_local = match names.get(1) {
                Some(property) => local(property, value),
                None => split(value.trim().trim_matches(['{', '}']), ',')
                    .iter()
                    .filter_map(|part| part.split_once('='))
                    .any(|(key, value)| local(key, value)),
            };
            *found
                .entry((table.clone(), bare(names[0]).to_owned()))
                .or_default() |= is_local;
        }
    }
    found.values().any(|local| !local)
}

/// Whether pyproject.toml names packages to install or to build with.
pub(super) fn python_gap(manifest: &str) -> bool {
    manifest.lines().map(code).any(|line| {
        let empty = line
            .split_once('=')
            .is_some_and(|(_, value)| value.split_whitespace().collect::<String>() == "[]");
        !empty && (line.contains("dependencies") || line.contains("requires ="))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_cargo_dependencies_are_not_an_offline_gap() {
        for manifest in [
            "[package]\nname = 'a'\nversion = '1'\n[lib]\npath = 'x.rs'\n",
            "[dependencies]\n# serde = '1'\n",
            "[dependencies]\na = { path = 'libs/a', version = '1' }\n",
            "[dependencies.a]\npath = 'libs/a'\nfeatures = ['x']\n",
            "[dependencies.a] # local\r\nversion = '1'\r\npath = \"libs/a\"\r\n",
            "[target.'cfg(windows)'.dependencies.a]\ndefault-features = false\npath='libs/a'\n",
            "[dependencies]\na.path = 'libs/a'\na.version = '1'\n",
            "[dependencies]\na.workspace = true\nb = { workspace = true, features = ['x'] }\n[workspace.dependencies]\na = { path = 'a' }\nb = { path = 'b' }\n",
            "[dependencies]\na = { path = 'a', features = [\n 'x',\n] }\n",
            "[features]\ndependencies = ['x']\n",
        ] {
            assert!(!cargo_gap(manifest), "{manifest}");
        }
    }

    #[test]
    fn other_cargo_dependencies_are_an_offline_gap() {
        for manifest in [
            "[dependencies]\nserde='1'\n",
            "[dependencies]\nxpath = '1'\n",
            "[dependencies]\nserde = '1' # path = 'x'\n",
            "[dependencies.serde]\nversion = '1'\n[dependencies.a]\npath = 'a'\n",
            "[dependencies.a]\npath = 'a'\n[dependencies.serde]\nversion = '1'\n",
            "[dev-dependencies]\na = { git = 'https://example.com/path=a' }\n",
            "[target.'cfg(unix)'.build-dependencies]\ncc = '1'\n",
            "[dependencies]\na.workspace = true\n[workspace.dependencies]\na = '1'\n",
            "[dependencies]\na = { path = '../a' }\n",
            "[dependencies.a]\npath = 'C:/a'\n",
        ] {
            assert!(cargo_gap(manifest), "{manifest}");
        }
    }

    #[test]
    fn an_empty_python_dependency_list_is_not_an_offline_gap() {
        assert!(!python_gap("[project]\nname = 'a'\ndependencies = [ ]\n"));
        assert!(!python_gap("# dependencies\n[project]\nname = 'a'\n"));
        for manifest in [
            "[project]\ndependencies = ['requests']\n",
            "[project]\ndependencies = [\n 'requests',\n]\n",
            "[project]\ndependencies = []\n[project.optional-dependencies]\nx = ['y']\n",
            "[build-system]\nrequires = ['hatchling']\n",
        ] {
            assert!(python_gap(manifest), "{manifest}");
        }
    }
}
