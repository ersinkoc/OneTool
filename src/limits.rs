//! Documented resource limits. The README, CLI help and model tool schema quote
//! these values, so change them only together; the tests below keep them in step.

/// One prompt or queued task, from the command line or an interactive line.
pub const PROMPT_BYTES: usize = 16 * 1024;
/// One model-requested or manual verification Bash script.
pub const COMMAND_BYTES: usize = 16 * 1024;
/// Eligible files synchronized into, and snapshotted from, `/work`.
pub const PROJECT_FILES: usize = 4096;
/// Total size of the synchronized `/work` project.
pub const PROJECT_BYTES: usize = 8 * 1024 * 1024;
/// Directory entries copied from a `--source` snapshot into `/input`.
pub const SOURCE_ENTRIES: usize = 4096;
/// Total file size copied from a `--source` snapshot into `/input`.
pub const SOURCE_BYTES: u64 = 32 * 1024 * 1024;

#[cfg(test)]
mod tests {
    use super::*;

    fn grouped(n: usize) -> String {
        let digits = n.to_string();
        let mut out = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(c);
        }
        out
    }

    fn contains(doc: &str, name: &str, phrase: &str) {
        assert!(doc.contains(phrase), "{name} no longer says {phrase:?}");
    }

    #[test]
    fn documented_limits_match_enforcement() {
        let readme = include_str!("../README.md");
        let cli = include_str!("../docs/cli.md");
        let help = include_str!("main.rs");
        let (files, mib) = (grouped(PROJECT_FILES), PROJECT_BYTES >> 20);
        contains(
            readme,
            "README",
            &format!("**{files} files and {mib} MiB total**"),
        );
        contains(
            readme,
            "README",
            &format!("Execute a script (up to {} KiB)", COMMAND_BYTES >> 10),
        );
        contains(
            cli,
            "docs/cli.md",
            &format!(
                "({} MiB, {} entries;",
                SOURCE_BYTES >> 20,
                grouped(SOURCE_ENTRIES)
            ),
        );
        contains(
            help,
            "--source help",
            &format!(
                "/input ({} MiB, {SOURCE_ENTRIES} entries;",
                SOURCE_BYTES >> 20
            ),
        );
        contains(
            help,
            "prompt help",
            &format!("One quoted task, up to {PROMPT_BYTES} bytes."),
        );
        // The container-side snapshot script enforces the same project limits.
        contains(
            crate::project::SAVE,
            "snapshot script",
            &format!("if size > {PROJECT_BYTES} or len(files) >= {PROJECT_FILES}:"),
        );
        contains(
            crate::project::SAVE,
            "snapshot script",
            &format!("f.read({})", PROJECT_BYTES + 1),
        );
    }

    #[test]
    fn tool_schema_quotes_the_command_limit() {
        // Saved sessions replay this schema, so the text itself must not drift.
        let agent = crate::agent::Agent::new("m".into(), None, "p".into());
        let description = agent.base["tools"][0]["tools"][0]["description"]
            .as_str()
            .unwrap();
        assert!(
            description.starts_with(&format!(
                "Run one non-interactive Bash script (up to {COMMAND_BYTES} bytes)."
            )),
            "{description}"
        );
    }
}
