# CLI and task lists

[Quick start](../README.md#quick-start) · [Sync and recovery](workspace.md) · [Runtime limits](runtime.md)

Commands apply to v0.0.8. See `onetool --help`, `onetool session --help` and `onetool run --help` for the installed binary.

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

OneTool queues up to 128 tasks locally (16 KiB per task, 1 MiB per file). It sends them in order, sharing the project and conversation. Each final answer triggers synchronization before the next task, **even if the model reports a blocker**. Ask for test evidence; reaching the end is not proof that every test passed.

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
| `/resume NAME` | Switch to a project and continue any unfinished tasks. |
| `/last` | Print the latest completed answer locally without calling the model. |
| `/plan` | Show the saved workflow, steps, criteria, milestone and check results. |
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

## Planning and verification

Four-tool sessions choose a workflow from the prompt without a planning request. The `PLAN` line shows that choice. Older Bash-only sessions and `run` keep their original behavior.

**Source build:** Put the request on the first line. Unrecognized requests and requests for a plan default to inspection. `Could you fix this bug?` and `Bu hatayı düzeltebilir misin?` request a repair, despite the question mark. `Run the tests` and `Testleri çalıştır` request verification, not edits. Recognition is heuristic: use `Read-only:` to block writes or `Edit:` to request a change explicitly. Read-only constraints anywhere in the prompt take precedence over `Edit:`. Resuming a saved plan keeps its original mode.

- **Inspection** (questions and reviews): the engine rejects Bash and patches. Search and file reads remain available. **Verification** (`Verify this project`) rejects patches and discards Bash writes.
- **Edits** check changed projects before delivering an answer. **Bug fixes, features and refactors** also check the starting project and changed milestones. Ask for a regression test before the fix to capture a failing result. A matching baseline failure is reported separately; bug repair can target it.
- `/plan` shows the saved goal, steps, milestone, constraints, check results and last pause. Include `Constraints:` and `Acceptance:` lines in the task to highlight requirements. Only executable checks are scored, not arbitrary prose.

A root `Cargo.toml` selects `cargo test --offline --workspace`. Root `test*.py` files select Python `unittest` discovery. `tests/test*.py` also selects discovery in `tests/` unless root discovery already covers that package. Each check starts from the saved snapshot in a fresh offline container, not from live host files. Changes invalidate earlier results. An empty, skipped or incomplete suite cannot establish a pass.

```text
/plan
/verify
/verify python3 -B -m unittest tests.test_parser
```

`/verify` reruns selected suites. `/verify COMMAND` runs the supplied Bash command separately; success does not replace required suites. Both record evidence in the checkpoint without inference, project writes or automatic repair. Failure previews can show private text.

For repairable failures OneTool withholds the proposed answer and sends a bounded diagnostic back to the model. It reruns the selected suites after edits. The engine allows at most two rounds, one per distinct failing snapshot, with a shared budget of eight tool calls and ten minutes since the first repair request, checked between turns and preserved on resume. Missing tools or dependencies require local action; run `onetool doctor`. `TASK` reports verification, publication and delivery separately. **Even unverified edits can sync.** Use `--isolated` to prevent write-back.

## Following a task

Progress goes to stderr, leaving stdout for answers. Each model and tool step shows its turn and elapsed time. OneTool updates one timer line in a terminal; redirected logs and `TERM=dumb` use plain lines every five seconds. Set `NO_COLOR` to disable accents. The Bash exit code comes from Docker. A failed command goes back to the model for repair; it does not by itself end the prompt. The Bash summary gives stdout and stderr byte counts and marks truncated streams. Use `/output` locally for the first 6 and last 14 lines of longer retained results, limited to 96 characters per line. Compaction may remove older results.

**Tool details.** In coding sessions, short `IN` and `OUT` lines show the command, query, line range or patch and the result. The default `--tool-details auto` shows these on interactive stderr only. Use `--tool-details off` for screen sharing or `--tool-details on` to include them in redirected logs. Previews escape terminal controls but can reveal private text; they are not secret redaction. These settings do not change what the model sees or what is saved.

**`/usage`.** `TASK` counts the current or most recently answered prompt, including any repairs and compaction. It resets on the next prompt, not on resume. `SESSION` includes that task and all earlier recorded usage. Add only input and output: cached and reasoning tokens are already included. `partial` counts responses missing usage; `unavailable` means there is no reported total. Older checkpoints retain their session totals but show task usage as unavailable until the next prompt.

`CONTEXT` measures the assembled request in KiB against the local byte budget. The meter flags the 80% compaction threshold; a reopened session shows its size without a percentage until model selection. `TOKENS` shows only the counts reported for each response; cached input and reasoning output are subsets, not extra tokens.

**Results and totals.** `RESULT` reports the current task's tool calls and failures. `answered` means the answer was delivered, not that tests passed. A paused task retains its last checkpoint; `delivery pending` means a saved answer needs publication or output recovery. Disposable runs cannot be resumed. `TOTAL` and `/status` count reported input plus output across the session, including compaction. Cached and reasoning counts are subsets. Totals persist at checkpoints, exclude any usage not saved by older versions and exclude interrupted streams without a completion. They are not a billing estimate.
