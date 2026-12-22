//! `retention/v1`: context-retention detectors over saved evidence. Only the
//! model is scripted, so these tests show what OneTool keeps and what a reader
//! can detect, never whether a live model re-reads or forgets.
use super::*;

const NOTE: &str = "retention-note-body";

fn read(id: &str) -> Value {
    file_call(
        id,
        "read_file",
        json!({"path":"note.txt","start_line":1,"end_line":1}),
    )
}

fn saved(dir: &Path, file: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(dir.join(file))?)?)
}

// Read-file calls with their own outputs, in order, from turn groups.
fn reads(turns: &Value) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for group in turns.as_array().into_iter().flatten() {
        let items = group.as_array().map_or(&[][..], Vec::as_slice);
        for call in items.iter().filter(|i| i["name"] == "read_file") {
            if let Some(output) = items
                .iter()
                .find(|i| i["type"] == "function_call_output" && i["call_id"] == call["call_id"])
                .and_then(|i| i["output"].as_str())
            {
                found.push((call["arguments"].to_string(), output.to_owned()));
            }
        }
    }
    found
}

// Same arguments and same output: a repeated read of unchanged lines.
fn repeats(all: &[(String, String)]) -> usize {
    all.iter()
        .enumerate()
        .filter(|(i, r)| all[..*i].contains(r))
        .count()
}

fn user_prompts(request: &Value) -> Vec<&str> {
    request["input"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["role"] == "user")
        .filter_map(|i| i["content"].as_str())
        .collect()
}

// A completed prompt that a later request makes active again.
fn replays(requests: &[Value], completed: &[&str]) -> usize {
    requests
        .iter()
        .filter(|r| {
            user_prompts(r)
                .last()
                .is_some_and(|last| completed.contains(last))
        })
        .count()
}

#[test]
fn replays_count_only_a_completed_prompt_made_active_again() {
    let request = |prompts: &[&str]| json!({"input": prompts.iter().map(|p| json!({"role":"user","content":p})).collect::<Vec<_>>()});
    let requests = [request(&["goal", "next"]), request(&["goal", "goal"])];
    assert_eq!(replays(&requests, &["goal"]), 1);
    assert_eq!(replays(&requests, &["other"]), 0);
    assert_eq!(replays(&requests[..1], &["goal"]), 0);
}

fn record(case: &str, mode: &str, values: Value) {
    eprintln!(
        "RETENTION {}",
        json!({"fixture":"retention/v1","case":case,"mode":mode,"observed":values})
    );
}

// One read, a filler task, a manual compaction, then the same read again.
// The checkpoint and its archive prove the repeat, and `/history` lists both
// reads with their results. With `edit`, the host file changes before the
// second read, so it is not a repeat.
async fn read_across_compaction(
    mode: &str,
    args: &[&str],
    prompts: [&str; 3],
    edit: bool,
) -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    fs::write(root.join("project Ω/note.txt"), NOTE)?;
    let name = format!("keep-{mode}");
    let dir = root.join(format!(".onetool/sessions/session-{name}"));
    let mut first = vec!["--name", name.as_str()];
    first.extend_from_slice(args);
    first.extend(["-i", prompts[0]]);
    let filler = format!("{}\n/exit\n", prompts[1]);
    invoke(
        root,
        &first,
        &filler,
        &[read("first"), answer("seen"), answer("filler done")],
        true,
    )
    .await?;
    let before = saved(&dir, "state.json")?;
    assert_eq!(repeats(&reads(&before["agent"]["turns"])), 0);
    let compact = invoke(
        root,
        &["--resume", &name],
        "/compact\n/exit\n",
        &[answer("short notes")],
        true,
    )
    .await?;
    assert!(
        compact.stderr.contains("history-0.json"),
        "{}",
        compact.stderr
    );
    if edit {
        fs::write(root.join("project Ω/note.txt"), "edited on the host")?;
    }
    let next = invoke(
        root,
        &["--resume", &name, prompts[2]],
        "",
        &[read("again"), answer("seen again")],
        true,
    )
    .await?;
    let replayed = replays(&next.requests, &prompts[..2]);
    let after = saved(&dir, "state.json")?;
    let archive = saved(&dir, "history-0.json")?;
    let retained = reads(&after["agent"]["turns"]);
    let mut all = reads(&archive[1]);
    all.extend(retained.iter().cloned());
    let path = dir.join("state.json");
    let bytes = fs::read(&path)?;
    let view = invoke(
        root,
        &["--resume", &name],
        "/history\n/history 1\n/history 2\n/exit\n",
        &[],
        true,
    )
    .await?;
    assert!(view.requests.is_empty() && fs::read(&path)? == bytes);
    let index = |line: &&str| line.contains("  /history ") && line.contains("read_file");
    let listed = view.stderr.lines().filter(index).count();
    record(
        "read-across-compaction",
        mode,
        json!({"edited":edit,"reads":all.len(),"repeats":repeats(&all),"retained_repeats":repeats(&retained),"history_reads":listed,
               "replays":replayed,"completed":after["completed"],"compactions":after["compactions"]}),
    );
    assert_eq!(after["compactions"], 1);
    assert_eq!(after["completed"], 3);
    assert_eq!(replayed, 0);
    assert_eq!(next.requests.len(), 2);
    assert_eq!(user_prompts(&next.requests[0]).last(), Some(&prompts[2]));
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!(repeats(&all), usize::from(!edit), "{all:?}");
    // The checkpoint alone no longer shows the repeat; `/history` does.
    assert_eq!(repeats(&retained), 0, "{retained:?}");
    assert_eq!(listed, 2, "{}", view.stderr);
    assert!(view.stderr.contains("#2 (newest first, archived)"));
    // Both results are shown, so a reader can tell a repeat from a new read.
    let shown = view.stderr.matches(NOTE).count();
    assert_eq!(shown, if edit { 1 } else { 2 }, "{}", view.stderr);
    Ok(())
}

#[tokio::test]
async fn a_read_before_compaction_stays_in_history_read_only() -> Result<()> {
    read_across_compaction(
        "read-only",
        &[],
        [
            "Read-only: inspect note.txt",
            "Read-only: say hello",
            "Read-only: inspect note.txt again",
        ],
        false,
    )
    .await
}

#[tokio::test]
async fn a_read_before_compaction_stays_in_history_synchronized() -> Result<()> {
    read_across_compaction("synchronized", &["--mode", "auto"], SYNCHRONIZED, false).await
}

#[tokio::test]
async fn a_read_after_a_host_edit_is_not_a_repeat_synchronized() -> Result<()> {
    read_across_compaction(
        "synchronized-edited",
        &["--mode", "auto"],
        SYNCHRONIZED,
        true,
    )
    .await
}

const SYNCHRONIZED: [&str; 3] = [
    "Fix note.txt if it is wrong",
    "Tidy nothing else",
    "Fix note.txt again if needed",
];

// A constraint is kept verbatim until compaction drops its prompt. After that
// only structured recall carries it, in 32 requirement notes. Plain prompt
// lines are evicted before labelled ones, so only more than 32 labelled notes
// can drop the marker, and then the request says that notes are missing. The
// scripted summary never mentions the constraint; a live summarizer may.
async fn constraint_past_the_note_limit(
    mode: &str,
    args: &[&str],
    read_only: bool,
    count: usize,
    label: &str,
) -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path();
    let name = format!("rules-{mode}");
    let dir = root.join(format!(".onetool/sessions/session-{name}"));
    let prefix = if read_only { "Read-only: " } else { "" };
    let marker = "Constraint: keep-ascii-marker";
    let mut rules = format!("{prefix}record the rules\n{marker}");
    for n in 1..=count {
        rules.push_str(&format!("\n{label}rule-{n:02}"));
    }
    let mut first = vec!["--name", name.as_str()];
    first.extend_from_slice(args);
    let goal = format!("{prefix}inspect the project");
    first.extend(["-i", goal.as_str()]);
    let filler = format!("{prefix}say hello");
    invoke(root, &first, "/exit\n", &[answer("ok")], true).await?;
    // Interactive input is line-based, so the rules go in as one positional
    // prompt. Two fillers push that prompt out of the two retained groups.
    let control = invoke(
        root,
        &["--resume", &name, "-i", &rules],
        &format!("{filler}\n{filler} again\n/exit\n"),
        &[answer("noted"), answer("hello"), answer("hello again")],
        true,
    )
    .await?;
    let before = control.requests[0]["input"].to_string();
    let newest = format!("rule-{count:02}");
    assert!(before.contains("keep-ascii-marker") && before.contains(&newest));
    let compact = invoke(
        root,
        &["--resume", &name],
        "/compact\n/exit\n",
        &[answer("short notes")],
        true,
    )
    .await?;
    assert!(
        compact.stderr.contains("history-0.json"),
        "{}",
        compact.stderr
    );
    let archive = saved(&dir, "history-0.json")?;
    assert!(archive.to_string().contains("keep-ascii-marker"));
    let apply = format!("{prefix}apply the rules");
    let after = invoke(
        root,
        &["--resume", &name, &apply],
        "",
        &[answer("applied")],
        true,
    )
    .await?;
    let wire = after.requests[0]["input"].to_string();
    let state = saved(&dir, "state.json")?;
    let lost = !wire.contains("keep-ascii-marker");
    let reported = wire.contains("Some earlier user notes are not listed");
    record(
        "constraint-past-note-limit",
        mode,
        json!({"rules":count,"labelled":!label.is_empty(),"lost":lost,"reported":reported,"newest_kept":wire.contains(&newest),
               "requirements":state["structured"]["requirements"].as_array().map(Vec::len),
               "notes_omitted":state["structured"]["notes_omitted"],"compactions":state["compactions"]}),
    );
    assert_eq!(state["compactions"], 1);
    assert!(wire.contains(&newest) && wire.contains("short notes"));
    // Six notes besides the rules; of those only the marker is labelled.
    let over = count + 6 > 32;
    assert_eq!(lost, !label.is_empty() && count + 1 > 32, "{wire}");
    assert_eq!(reported, over, "{wire}");
    assert_eq!(state["structured"]["notes_omitted"], over);
    Ok(())
}

const LABEL: &str = "Requirement: ";

#[tokio::test]
async fn a_constraint_survives_newer_plain_lines_read_only() -> Result<()> {
    constraint_past_the_note_limit("read-only-plain", &[], true, 32, "").await
}

#[tokio::test]
async fn a_constraint_survives_newer_plain_lines_synchronized() -> Result<()> {
    constraint_past_the_note_limit("synchronized-plain", &["--mode", "auto"], false, 32, "").await
}

#[tokio::test]
async fn a_constraint_past_the_labelled_limit_is_reported_read_only() -> Result<()> {
    constraint_past_the_note_limit("read-only", &[], true, 32, LABEL).await
}

#[tokio::test]
async fn a_constraint_past_the_labelled_limit_is_reported_synchronized() -> Result<()> {
    constraint_past_the_note_limit("synchronized", &["--mode", "auto"], false, 32, LABEL).await
}

#[tokio::test]
async fn a_constraint_within_the_note_limit_is_kept_read_only() -> Result<()> {
    constraint_past_the_note_limit("read-only-control", &[], true, 20, LABEL).await
}
