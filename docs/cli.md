# CLI and task lists

[Quick start](../README.md#quick-start) · [Sync and recovery](workspace.md) · [Runtime limits](runtime.md)

Commands apply to v0.0.10. See `onetool --help`, `onetool session --help` and `onetool run --help` for the installed binary.

## Start from the command line

```sh
onetool 'Build a Python word counter and test it with unittest.'
onetool --name calc -i 'Create and test a Rust calculator library.'
```

A quoted task prints the answer and exits. `-i` keeps the prompt open for follow-ups. After `/exit`, continue or export by name:

```sh
onetool --resume calc 'Add overflow checks and rerun the tests.'
onetool --resume calc --export ../calc-copy
onetool --resume calc
```

- Omit `--name` to generate one. Custom names accept 1–64 ASCII letters, digits, hyphens or underscores. The longer forms `onetool session calc` and `onetool session calc --resume` also work.
- Choose `--model` from `onetool models` or use the first listed model. `--effort` accepts `none`, `minimal`, `low`, `medium`, `high` or `xhigh`, depending on the model. A saved session keeps both settings.
- Answers go to stdout. The prompt, resume instructions, usage and timings go to stderr. Press Ctrl+C to cancel.

## Publish policies

Use `onetool --publish verified 'Fix the failing tests'` or `onetool session demo --publish ask`. Publication writes eligible edits to the original project, not to Git. New sessions and older checkpoints default to `always`. A session with an explicit policy remembers it on resume.

| Verification of the pending changes | `always` | `verified` | `ask` | `never` |
| --- | --- | --- | --- | --- |
| All required suites passed on this exact snapshot | Sync | Sync | Confirm | Hold |
| Failed, including pre-existing failures | Sync | Hold | Confirm | Hold |
| Partial, stale, incomplete or truncated evidence | Sync | Hold | Confirm | Hold |
| Skipped, blocked, unavailable, zero tests or no suite | Sync | Hold | Confirm | Hold |
| Not run or missing a required report | Sync | Hold | Confirm | Hold |
| Inspection or disposable verification task | No edits | No edits | No edits | No edits |

- **Sync** still requires the original root, file checks, backup and conflict protection. A manual command or an old pass without a complete report cannot satisfy `verified`.
- **Confirm** shows a bounded diff on stderr, which may contain private text. Only `y` or `yes` on stdin approves this snapshot. Blank input, EOF or any other reply holds it. Another edit or retry needs fresh approval.
- **Hold** delivers the answer but keeps edits in the session. `never` still imports the project. Follow-up prompts and queued tasks continue on the saved copy until sync; `/diff` and `/changes` show the cumulative pending edits. Inspect `/status` or use `/export NEW_DIR` for a separate copy.
- Plain resume preserves a hold. To reconsider it, run `onetool --resume demo --publish ask` without another task. An explicit `always` retries guarded sync immediately, even for unverified changes. The selected policy applies to subsequent tasks. Restricted checkpoints require a policy-aware build; older binaries reject them rather than auto-syncing.
- `--publish` is for synchronized sessions only. It cannot grant tool permissions, attach an isolated project, or be combined with `--isolated` or disposable `run`.

## Concurrent sessions

Start `onetool --name backend` in one terminal and `onetool --name frontend` in another, or omit `--name` to generate distinct names. Both can use the same sign-in. Close older binaries first: v0.0.7 holds the account lock for its whole session and does not check the new session locks.

Only one process can own a session name at a time. Use `/exit` in its terminal before opening that checkpoint elsewhere. Lock files may remain after exit; do not delete them. Signing out affects all sessions on their next account access, not requests already in flight.

Sessions can work in the same project. OneTool serializes the final sync checks and writes, not model calls or Docker work. If two edits conflict, sync pauses and retains the checkpoint for [recovery](workspace.md). Use separate worktrees to avoid overlapping edits.

## Task lists

Save a UTF-8 file named `tasks.md`. Put `---` on a line by itself between tasks. A task may span multiple lines.

```text
Create a Rust CLI that sums integers from stdin. Use only the standard library.
---
Test empty input, negative values and invalid numbers. Run cargo test and fix failures.
---
Write a README. Run each example and report the results.
```

```sh
onetool --name totals --file tasks.md
```

OneTool queues up to 128 tasks locally (16 KiB per task, 1 MiB per file). It sends them in order, sharing the project and conversation. By default, each final answer triggers synchronization before the next task, **even if the model reports a blocker**. Ask for test evidence; reaching the end is not proof that every test passed.

- **Stay interactive:** add `-i` to keep the prompt open after the queue finishes. From an open prompt, use `/tasks tasks.md`.
- **After interruption:** run `onetool --resume totals` without another prompt or file. It finishes the saved queue and exits. Add `-i` to keep chatting afterward.
- **Recover files only:** `onetool --resume totals --export ./recovered` copies the last checkpoint without calling the model or advancing the queue.

## Disposable tasks

Use `run` for a single answer without a saved conversation or automatic synchronization.

```sh
onetool run 'Use Bash to calculate 137 * 29. Return only the number.'
onetool run --source ./src 'Count Rust lines by file in /input.'
```

The first answer should be `3973`. The second shares a **read-only snapshot** of `./src` at `/input` (32 MiB, 4,096 entries; skips dotfiles and links). No host files are shared by default. `run` never applies changes back to the source directory.

## Prompt commands

| Type | Action |
| --- | --- |
| `/help` | Show available commands. |
| `/sessions` | List saved project names. |
| `/storage [NAME]` | [List saved session sizes or inspect one session](#session-storage) without resuming it. |
| `/resume NAME` | Switch to a project and continue any unfinished tasks. |
| `/last` | Print the latest completed answer locally without calling the model. |
| `/plan` | Show the saved workflow, steps, criteria, milestone and check results. |
| `/checks` | Show the saved task card and baseline, required and manual checks. Command previews may contain private text. |
| `/context` | Show assembled bytes, the local budget, retained groups, compactions and [sourced notes](#structured-context). May show private text. |
| `/compact` | [Summarize earlier history](#manual-compaction) with the model between tasks. Uses session tokens. |
| `/map [WORDS]` | [Rank saved files](#project-map) by task or keywords. May show private paths. |
| `/verify [COMMAND]` | Rerun selected suites or run one Bash check against a disposable copy of the saved snapshot. |
| `/changes` | List the last task’s net sandbox changes (`A` added, `M` modified, `D` removed) without file contents. |
| `/diff [PATH]` | Preview changed lines on stderr. Use `/diff src/main.rs` to focus on one exact project-relative path. May display private text. |
| `/status` | Show model, sync mode, task counts, compactions and the local context meter. Also show the saved task outcome without a model call or checkpoint write. |
| `/usage` | Show tokens for the current or last task and the whole session on stderr. No model request or checkpoint write. |
| `/history [N]` | List the 10 most recent retained tool inputs, or preview input and output for one exchange (`/history 1` is newest). Includes all four tools. Local only; indices shift and compaction can remove older exchanges. |
| `/output list` | List the 10 most recent retained Bash results by exit code, without printing scripts or output. |
| `/output [N]` | Preview a retained Bash result on stderr. `/output` shows the newest; `/output 2` shows the previous one. Numbers shift as commands run. Previews may show private project data. |
| `/tasks FILE` | Run an ordered task list, then return to the prompt. |
| `/export DIR` | Copy saved project files without overwriting an existing directory. |
| `/exit` or EOF | Leave the prompt. Saved work remains available. |

`/changes` and `/diff` compare the last completed task’s starting snapshot with its final sandbox files, including in isolated sessions. They do not read the live project or Git history. Later host edits are not part of this comparison. The checkpoint retains changed originals and added paths until the next task; older sessions without a baseline need a new task first. Both commands limit each preview to 120 lines and 16 KiB, including any truncation notice. They replace terminal control characters. `/diff` shows sizes instead of contents for binary files and text files larger than 256 KiB.

These are local controls, not tools for the model. Enter paths with spaces **without quotes** here. To send a prompt beginning with `/`, type `//` instead.

## Session storage

Use `/storage` to list logical bytes by session name, or `/storage demo` to see the checkpoint size and counts and sizes for histories, backups and publication journals for `demo`. The command works before the first prompt. It prints to stderr, reads metadata only and neither resumes nor locks another session. Active sessions may change during the scan. A listed checkpoint is not a guarantee that its contents are valid.

Only regular `state.json`, `history-N.json`, `before-N.json` and `publish-N.json` entries directly inside a session count. Sizes are per filename, not allocated disk blocks or unique physical bytes. Symbolic links, Windows reparse points, temporary files, locks, unknown names and subdirectories are excluded. The scan visits at most 16,384 directory entries and shows up to 100 sessions. A partial report totals only the rows and files shown; query a name directly for a separate scan.

**Retention:** Keep all checkpoints, archived histories, pre-sync backups and publication journals regardless of age. Exports are independent copies and are never searched or cleaned. The current format has no shared object store. The read-only cleanup preview reports **0 B eligible** because no artifact is known to be safe to reclaim. This command never deletes anything.

## Planning and verification

Four-tool sessions choose a workflow from the prompt without a planning request. The `PLAN` line shows that choice. Older Bash-only sessions and `run` keep their original behavior.

Put the request on the first line. Unrecognized requests and requests for a plan default to inspection. `Could you fix this bug?` and `Bu hatayı düzeltebilir misin?` request a repair, despite the question mark. `Run the tests` and `Testleri çalıştır` request verification, not edits. Recognition is heuristic: use `Read-only:` to block writes or `Edit:` to request a change explicitly. Read-only constraints anywhere in the prompt take precedence over `Edit:`. Resuming a saved plan keeps its original mode.

- **Inspection** (questions and reviews): the engine rejects Bash and patches. Search and file reads remain available. **Verification** (`Verify this project`) rejects patches and discards Bash writes.
- **Edits** check changed projects before delivering an answer. **Bug fixes, features and refactors** also check the starting project and changed milestones. Ask for a regression test before the fix to capture a failing result. A matching baseline failure is reported separately; bug repair can target it.
- `/plan` shows the saved goal, steps, milestone, constraints, check results and last pause. Include `Constraints:` and `Acceptance:` lines in the task to highlight requirements. Only executable checks are scored, not arbitrary prose.

A root `Cargo.toml` selects `cargo test --offline --workspace`. Root `test*.py` files select Python `unittest` discovery. `tests/test*.py` also selects discovery in `tests/` unless root discovery already covers that package. Each check starts from the saved snapshot in a fresh offline container, not from live host files. Changes invalidate earlier results. An empty, skipped or incomplete suite cannot establish a pass.

```text
/plan
/verify
/verify python3 -B -m unittest tests.test_parser
```

`/plan` shows the check's exit status, command duration (excluding workspace setup and cleanup) and available test counts. OneTool matches Cargo target summaries on stdout and the final unittest report on stderr. A test name containing `skipped` is not a skip. Missing, inconsistent or truncated reports cannot prove a pass. Older checkpoints retain their recorded outcomes without invented timings or counts.

For each required suite, `/plan` compares the latest check with the starting baseline. An **existing** failure matches the same runner, scope, test and diagnostic. A different diagnostic is **new**, even if the last 2 KiB look identical. **Resolved** requires the original test to pass; a missing or renamed test is **unknown**. Missing baselines, ambiguous identities and incomplete reports cannot prove a match. The checkpoint stores hashes for comparison, not longer failure logs.

`/verify` reruns selected suites. `/verify COMMAND` runs the supplied Bash command separately; success does not replace required suites. Both record evidence in the checkpoint without inference, project writes or automatic repair. Failure previews can show private text.

For repairable failures OneTool withholds the proposed answer and sends a bounded diagnostic back to the model. It reruns the selected suites after edits. The engine allows at most two rounds, one per distinct failing snapshot, with a shared budget of eight tool calls and ten minutes since the first repair request, checked between turns and preserved on resume. Missing tools or dependencies require local action; run `onetool doctor`. `TASK` reports verification, publication and delivery separately. **Even unverified edits can sync by default.** Use `--isolated` to start empty or see [publish policies](#publish-policies) for a project copy.

## Manual compaction

Use `/context` to inspect the local budget without a model call. In a four-tool session, `/compact` can shorten history before the automatic 80% threshold. It keeps the original goal and two newest groups verbatim, including `/last`. A tool call and its result stay together. With no older groups, it makes no request and writes nothing.

Otherwise OneTool sends the earlier transcript (which may contain private text and tool output) and any previous summary to the session model without tools. Reported usage counts toward the session, not the last task. OneTool stores the text as untrusted assistant notes, separate from sourced decisions and check evidence. It archives the previous history as `history-N.json` in the session directory and reports the before and after byte counts on stderr.

If the request fails, asks to run a tool, returns blank text or does not yield a smaller request within budget, the previous checkpoint remains usable. Check `/last` or retry `/compact`. Attempts and reported usage from a rejected response remain in memory until a later checkpoint. Automatic compaction and publication policies are unchanged.

## Verbose diagnostics

In four-tool coding requests, OneTool shortens Bash results of at least 2 KiB when they contain six or more consecutive lines of recognizable Cargo build progress or passing Rust or Python unittest cases. It keeps the first and last lines of each run and counts the omitted lines. This is separate from the `[truncated]` marker for bytes lost during capture.

Exit status, stream labels, captured diagnostics, failure locations, totals and truncation markers stay in the request. Unrecognized formats pass through unchanged. Verification, saved history and the context meter still use the original captured results.

## Repeated file reads

Every `read_file` still runs in Docker. After context assembly and any compaction, OneTool can replace duplicate numbered lines in the outgoing coding request with a shorter reference to an earlier call. The full result must be in that same request, with the same path, range and text. A new task, Bash or a patch starts a fresh comparison. Errors, truncation markers and repetition warnings stay visible.

Checkpoints, local history, the `/context` byte meter and compaction thresholds still use the original results. This reduces repeated request bytes, not tool calls.

## Project map

After a task, use `/map` to rank eligible paths in the saved snapshot by the current or last plan goal. `/map parser tests` uses those words for this view only. File names take priority over directory matches. Without a goal or keywords, common manifests, entry points and tests come first. Ties use path order.

Arrows suggest up to three local links per row from simple Rust `mod` declarations or Python imports in the first 512 lines. This is not a complete dependency graph. Output on stderr is limited to 24 rows and 4 KiB, and may reveal private paths. The command does not read live files, send model requests or write the checkpoint.

## Structured context

In four-tool sessions, `/context` displays retained notes on stderr without making a model request or writing a checkpoint. Notes can contain private text. The optional `structured` field in `state.json` is separate from generated summaries. Older checkpoints load without reconstructing missing history; Bash-only sessions keep their original behavior.

Use one item per line, for example `Requirement: keep UTF-8`, `Decision: use tabs` and `Open question: strict mode?`. Turkish labels include `Gereksinim:`, `Karar:` and `Açık soru:`. To close that question, include `Resolved: strict mode?` or `Çözüldü: strict mode?` in a later prompt. Matching is exact. Other user lines are requirements unless they end in a question mark. Decisions and questions from final answers are attributed to the assistant, not the user. Source references identify the task and line. Tool output and generated summaries never supply these notes.

The checkpoint retains up to 32 entries per text category (whole lines up to 1,024 bytes each), up to 128 net sandbox paths, and current snapshot check outcomes by task and source. A changed snapshot invalidates paths and checks, not user constraints. See `/checks` for detailed reports. After compaction, up to 4 KiB of historical data fits into spare request space, prioritizing user notes and excluding manual checks. This transient block is separate from the assembled byte meter and grants no permissions or verification credit.

## Following a task

The task card, `/status` and `/checks` read the same saved result. `SAVED` lists the checkpoint, sandbox additions (`+`), modifications (`~`), removals (`-`), active task time and reported task tokens. Held changes are cumulative. Time covers task execution across resumes, not idle time between processes, publication or delivery. `NEXT` suggests a recovery or review action. `/checks` shows the recorded suite and latest manual command, exit, duration and snapshot without rerunning anything. Commands are stored locally; avoid secrets. `/checks` and `/context` write only to stderr, not the checkpoint.

`MODEL` counts session Responses attempts including compaction and interrupted requests. Retries are a subset, not extra attempts. Explicit resume is not a retry. Catalog queries are excluded. Counts survive checkpoints and normal four-tool pauses; a crash before saving can lose recent attempts. Legacy Bash-only sessions keep the last good checkpoint on failure. Older checkpoints show counts since upgrade and no historical task duration; the next prompt starts a fresh timer.

Progress goes to stderr, leaving stdout for answers. Each model and tool step shows its turn and elapsed time. OneTool updates one timer line in a terminal; redirected logs and `TERM=dumb` use plain lines every five seconds. Set `NO_COLOR` to disable accents. The Bash exit code comes from Docker. A failed command goes back to the model for repair; it does not by itself end the prompt. The Bash summary gives stdout and stderr byte counts and marks truncated streams. Use `/output` locally for the first 6 and last 14 lines of longer retained results, limited to 96 characters per line. Compaction may remove older results.

**Tool details.** In coding sessions, short `IN` and `OUT` lines show the command, query, line range or patch and the result. The default `--tool-details auto` shows these on interactive stderr only. Use `--tool-details off` for screen sharing or `--tool-details on` to include them in redirected logs. Previews escape terminal controls but can reveal private text; they are not secret redaction. These settings do not change what the model sees or what is saved.

**`/usage`.** `TASK` counts the current or most recently answered prompt, including any repairs and compaction. It resets on the next prompt, not on resume. `SESSION` includes that task and all earlier recorded usage. Add only input and output: cached and reasoning tokens are already included. `partial` counts responses missing usage; `unavailable` means there is no reported total. Older checkpoints retain their session totals but show task usage as unavailable until the next prompt.

`CONTEXT` measures the assembled request in KiB against the local byte budget. The meter flags the 80% compaction threshold. `/context` shows exact serialized bytes before workflow instructions or compaction and uses the current `--context-kib` cap. Before model selection the budget is provisional (96 KiB by default). `TOKENS` shows only the counts reported for each response; cached input and reasoning output are subsets, not extra tokens.

**Results and totals.** `RESULT` reports the current task's tool calls and failures. `answered` means the answer was delivered, not that tests passed. A paused task retains its last checkpoint; `delivery pending` means a saved answer needs publication or output recovery. Disposable runs cannot be resumed. `TOTAL` and `/status` count reported input plus output across the session, including compaction. Cached and reasoning counts are subsets. Totals persist at checkpoints, exclude any usage not saved by older versions and exclude interrupted streams without a completion. They are not a billing estimate.
