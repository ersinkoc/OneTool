//! Dependent milestones written by the user as `Milestone:` lines. Only a
//! check command that exits 0 on the current snapshot marks one met; the
//! model's own account never does. Tasks without such lines keep the direct
//! path and save no milestone state.
use super::super::verify::{Evidence, Outcome};
use serde::{Deserialize, Serialize};

pub(crate) const MAX: usize = 8;
pub(crate) const NAME_BYTES: usize = 64;
const PREFIX: &str = "milestone:";
const AFTER: &str = " after ";
const CHECK: &str = " check:";

#[derive(Serialize, Deserialize)]
pub(super) struct Milestone {
    pub(super) name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) after: Vec<String>,
    pub(super) check: String,
    #[serde(default)]
    pub(super) attempts: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) last: Option<Evidence>,
}

impl Milestone {
    pub(super) fn met(&self, hash: &str) -> bool {
        self.last
            .as_ref()
            .is_some_and(|e| e.snapshot == hash && e.outcome == Outcome::Passed)
    }

    pub(super) fn label(&self, index: usize) -> String {
        format!("milestone {}: {}", index + 1, self.name)
    }
}

fn find(text: &str, needle: &str) -> Option<usize> {
    text.to_ascii_lowercase().find(needle)
}

/// Read `Milestone: NAME [after A, B] check: COMMAND` lines in order.
/// No lines means the direct path. Malformed lines, or milestones that
/// depend on nothing, are reported instead of being half applied.
pub(super) fn parse(goal: &str) -> Result<Vec<Milestone>, String> {
    let mut list: Vec<Milestone> = Vec::new();
    for line in goal.lines() {
        let line = line.trim();
        if !line.to_ascii_lowercase().starts_with(PREFIX) {
            continue;
        }
        if list.len() == MAX {
            return Err(format!("more than {MAX} milestones"));
        }
        let rest = &line[PREFIX.len()..];
        let Some(at) = find(rest, CHECK) else {
            return Err(format!("line {} has no `check:` command", list.len() + 1));
        };
        let check = rest[at + CHECK.len()..].trim();
        if check.is_empty() || check.len() > crate::limits::COMMAND_BYTES {
            return Err(format!(
                "line {} has an empty or oversized check",
                list.len() + 1
            ));
        }
        let head = format!(" {}", rest[..at].trim());
        let (name, after) = match find(&head, AFTER) {
            Some(i) => (head[..i].trim(), Some(&head[i + AFTER.len()..])),
            None => (head.trim(), None),
        };
        let valid = |n: &str| {
            !n.is_empty()
                && n.len() <= NAME_BYTES
                && !n.contains(',')
                && !n.chars().any(char::is_control)
        };
        if !valid(name) {
            return Err(format!(
                "line {} needs a name of 1 to {NAME_BYTES} bytes without commas",
                list.len() + 1
            ));
        }
        if list.iter().any(|m| m.name == name) {
            return Err(format!("duplicate milestone `{name}`"));
        }
        let mut deps = Vec::new();
        for dep in after.into_iter().flat_map(|a| a.split(',')).map(str::trim) {
            // Only earlier lines qualify, which also rules out cycles.
            if !list.iter().any(|m| m.name == dep) {
                return Err(format!(
                    "`{name}` must come after an earlier milestone, not `{dep}`"
                ));
            }
            if !deps.iter().any(|d| d == dep) {
                deps.push(dep.to_owned());
            }
        }
        list.push(Milestone {
            name: name.into(),
            after: deps,
            check: check.into(),
            attempts: 0,
            last: None,
        });
    }
    if !list.is_empty() && list.iter().all(|m| m.after.is_empty()) {
        return Err("no milestone names a prerequisite with `after`".into());
    }
    Ok(list)
}

/// The next milestone whose prerequisites are met on this snapshot and whose
/// check has not yet run on it. Each run consumes this, so a loop is bounded.
pub(super) fn due(list: &[Milestone], hash: &str) -> Option<usize> {
    list.iter().position(|m| {
        m.last.as_ref().is_none_or(|e| e.snapshot != hash)
            && m.after
                .iter()
                .all(|d| list.iter().any(|p| &p.name == d && p.met(hash)))
    })
}

/// The first unmet milestone in written order. Its prerequisites are all
/// earlier and therefore met, so this is where work resumes.
pub(super) fn first_unmet(list: &[Milestone], hash: &str) -> Option<usize> {
    list.iter().position(|m| !m.met(hash))
}

pub(super) fn met(list: &[Milestone], hash: &str) -> usize {
    list.iter().filter(|m| m.met(hash)).count()
}
