# CLI and task lists

[Quick start](../README.md#quick-start) · [Sync and recovery](workspace.md) · [Runtime limits](runtime.md)

Commands apply to v0.8.1. See `onetool --help`, `onetool session --help` and `onetool run --help` for the installed binary.

## Prepare a development project

Run `onetool prepare <rust|python> [--deps ../INPUTS] [--expect HASH] [--output ../NEW_DIR]` in the source project, separately from any session. The default prints one SHA-256 on stdout, with profile and image details on stderr. `--expect` checks a previously reviewed fingerprint; `--output` requires it. Invalid syntax exits 2, input or export errors exit 1. Success (0) means the requested preparation step completed, **not** that tests passed.

See [pinned tools, offline dependency layouts and examples](runtime.md#reproducible-development-profiles). Preparation does not log in, start Docker, install packages, read approval from stdin or run project code. The single word `prepare` is now a subcommand; use `onetool session NAME 'prepare'` for that literal prompt.

## Machine output

Coding sessions support two machine-readable formats. The choice applies to this invocation, not the saved session. Text remains the default.

```powershell
onetool --json --publish verified 'Fix the failing tests' | ConvertFrom-Json
onetool session fixes --jsonl --publish never --file tasks.md
onetool --resume fixes --jsonl
```

- `--json` writes a single [v1 result](schemas/result-v1.schema.json) on answer delivery. Exactly one task must be due, counting pending answers, interrupted work and queued prompts. Use `--jsonl` for multiple tasks. No result is written if the task stops before delivery.
- `--jsonl` writes one flushed [v1 event](schemas/event-v1.schema.json) per line. Keep both schema files together. After startup, `session.started` or `session.resumed` precedes each invocation's `task.started` / `task.result` pairs. Each result contains the same object as `--json`. `session.finished` ends a successful invocation. An execution error emits `session.failed` when possible. Startup errors, cancellation and broken pipes may leave empty or incomplete output. Check the process exit code and keep stderr separate.
- `seq` starts at 1 per invocation. `task` is the one-based session task number, not an attempt number. An interrupted task starts again with the same number. If output or acknowledgement fails, resume can deliver that task again without re-running it. Deduplicate results by session and task within the same local session history.
- `verification` describes required suites for the saved project (`snapshot` is its Base64 SHA-256 digest). `checks` lists required suites only; missing current evidence has null outcome and counts. `changes` counts saved changes, not actual host writes. `usage` is per task: `reported` and `missing` count responses. Input/output are subtotals if reports are missing; cached and reasoning are reported subsets. Unknown counts are `null`, not zero. Older checkpoints can lack entire sections.
- Neither format enters the REPL, accepts `-i` or `--export`, or reads approval from stdin. Supply a prompt, task file or unfinished session. New synchronized sessions hold edits by default; explicit automatic policies and old checkpoints **can write to the project**. `--publish ask` holds edits without showing a diff; reopen in text mode with `--resume NAME --publish ask` to review. A successful exit alone does not mean tests passed or changes synced. Check `verification` and `publication` separately. Answers and stderr can contain private text.

## Export a saved task result

Use `--resume NAME --export-result FORMAT` to write the latest delivered task result to stdout. This reads the saved session under its lock, not the live project. It needs no model call or running Docker service. It never prompts, advances the queue, publishes held edits or acknowledges a pending answer.

```powershell
onetool --resume fixes --export-result json > ../fixes.json
onetool session fixes --resume --export-result markdown > ../fixes.md
```

JSON uses the same [v1 result](schemas/result-v1.schema.json) as `--json`. Markdown shows the same snapshot, required checks, changes and usage, with unknown counts marked `unknown` and the answer displayed as literal text. This is a view of the current checkpoint, not an archive: for example, approving a held change later updates the publication status. Both formats may include private answer text. Choose new output paths; shell redirection can overwrite files even on error.

A held result can be exported with later tasks still queued. An active task, pending delivery, sync conflict or project restore without a new task prevents export. Do not combine result export with a prompt, `--file`, `-i`, `--mode`, `--publish`, `--only`, `--json`, `--jsonl` or `--export`. Use `--export NEW_DIR` separately for project files.

## Exit codes and non-interactive sessions

Use `--non-interactive` for coding sessions, including `--resume`, with text, `--json` or `--jsonl`. It applies to this invocation only. Supply a prompt, `--file` or unfinished work. In text mode, `--resume NAME --non-interactive --publish POLICY` can also reconsider held edits without another task. The saved mode still limits the policy: `edit` rejects `always` and `verified`. The CLI never enters chat or reads approval from stdin. It rejects `-i`. **This does not disable host writes**: saved or explicitly selected automatic policies still apply.

| Code | Meaning |
| --- | --- |
| `0` | The command completed. A delivered answer can still have failed checks or edits held by `verified`, `never` or [protected files](#protected-files). Check `verification` and `publication` separately. |
| `1` | Execution or session validation failed, e.g. no pending task, Docker unavailable, conflicting local edits, interrupted transport, turn limit or a handled Ctrl+C. A checkpoint may be resumable. |
| `2` | Command-line parsing failed, e.g. incompatible flags or an invalid option value. |
| `3` | `user-action-required` on stderr: `--non-interactive` stopped for an `ask` publication hold, including the default in synchronized `edit` mode. |

```powershell
onetool --name fixes --non-interactive --publish ask --jsonl --file tasks.md
$code = $LASTEXITCODE
```

On code `3`, the current answer is delivered and the remaining queue stays saved. JSON reports `publication: held`; JSONL emits `task.result` followed by `session.failed` for the stopped invocation. Retrying an already delivered hold without changing policy returns `3` before emitting more output. If delivery was not acknowledged, resume can replay the result. A final `--export` does not run on this stop; `onetool --resume fixes --export ../copy` still exports a separate copy without continuing.

For a fresh preview and decision, run `onetool --resume fixes --publish ask` from the original directory in an interactive terminal. Local conflict checks still apply. This command also continues any remaining queue. Without `--non-interactive`, the existing behavior is unchanged: machine output can hold edits and continue the queue without a nonzero exit.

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
- In a [large project](workspace.md#large-projects), name the part to work on: `onetool --only services/api --only libs 'Fix the parser'`. The session keeps the selection. Available since v0.8.1.
- Answers go to stdout. The prompt, resume instructions, usage and timings go to stderr. Press Ctrl+C to cancel.

## Working modes

New synchronized sessions default to `edit`. Isolated sessions and new sessions with an explicit `--publish` policy default to `auto`. An explicit mode always takes precedence. Choose a mode when starting a session, for example `onetool --mode plan 'Refactor the parser'` or `onetool session fix --mode edit 'Fix the failing tests'`.

| `--mode` | Behavior |
| --- | --- |
| `auto` | Infer the workflow from each prompt and use the normal publication policy. |
| `ask` | Explain the answer using project evidence. |
| `plan` | Outline ordered steps, prerequisites and acceptance checks without implementing them. |
| `review` | Report findings by severity and location. |
| `edit` | Keep normal prompt permissions. Preview pending edits and ask before writing to the original project. |

`ask`, `plan` and `review` block model Bash and patch calls even for a prompt requesting edits. Search and file reads remain available. `--mode ask` is read-only; `--publish ask` controls approval, not tool access.

In synchronized `edit` sessions only `--publish ask` (default) and `--publish never` are allowed. The diff on stderr can contain private text. Decline or close stdin to keep changes in the session. Use `onetool --resume fix --publish ask` for a fresh preview and decision. Approval never bypasses conflict checks. After an interrupted write, already installed files may remain; review the [recovery rules](workspace.md#interrupted-publication).

The mode covers queued and follow-up prompts. Resume without `--mode` to retain it. To change modes start a new session. Older checkpoints use `auto`; non-auto sessions use checkpoint version 3, which releases before modes reject. Version 4 marks unsynced work under a [file protection](#protected-files); v0.7.7 and older reject it. `--isolated` works with every mode and never publishes to the original directory. Disposable `run` has no mode flag.

## Publish policies

Use `onetool --publish verified 'Fix the failing tests'` or `onetool session demo --publish ask`. Publication writes eligible edits to the original project, not to Git. In `auto` mode, new sessions and older checkpoints default to `always`. A session with an explicit policy remembers it on resume.

| Verification of the pending changes | `always` | `verified` | `ask` | `never` |
| --- | --- | --- | --- | --- |
| All required suites passed on this exact snapshot, apart from [long-standing skips](#planning-and-verification) | Sync | Sync | Confirm | Hold |
| Failed, including pre-existing failures | Sync | Hold | Confirm | Hold |
| Partial, stale, incomplete or truncated evidence | Sync | Hold | Confirm | Hold |
| New or unreadable skips, blocked, unavailable, zero tests or no suite | Sync | Hold | Confirm | Hold |
| Not run or missing a required report | Sync | Hold | Confirm | Hold |
| Inspection or disposable verification task | No edits | No edits | No edits | No edits |

- **Sync** still requires the original root, file checks, backup and conflict protection. A manual command or an old pass without a complete report cannot satisfy `verified`.
- **Confirm** shows a bounded diff on stderr, which may contain private text. Only `y` or `yes` on stdin approves this snapshot. Blank input, EOF or any other reply holds it. Another edit or retry needs fresh approval.
- **Hold** delivers the answer but keeps edits in the session. `never` still imports the project. Follow-up prompts and queued tasks continue on the saved copy until sync; `/diff` and `/changes` show the cumulative pending edits. Inspect `/status` or use `/export NEW_DIR` for a separate copy.
- Plain resume preserves a hold. To reconsider it, run `onetool --resume demo --publish ask` without another task. An explicit `always` retries guarded sync immediately, even for unverified changes. The selected policy applies to subsequent tasks. Restricted checkpoints require a policy-aware build; older binaries reject them rather than auto-syncing.
- [Protected files](#protected-files) that changed turn **Sync** into **Hold** under `always` and `verified`. An explicit retry with `always` holds them again.
- `--publish` is for synchronized sessions only. It cannot grant tool permissions, attach an isolated project, or be combined with `--isolated` or disposable `run`.

### Protected files

A request such as `Fix the parser. Do not change the tests.` or `Hatayı düzelt, testleri değiştirme` lets the task edit, but protects what it names. The `PROTECT` line shows what OneTool enforces:

| Named in the request | Protected |
| --- | --- |
| Tests | Existing files in directories such as `tests/`, `e2e/` or `App.Tests/`, files such as `test_a.py`, `a_test.go`, `a.test.ts`, `a.cy.ts` or `TestA.java`, and tests inside Rust and Python source files. New test files are allowed |
| Documentation | Existing files in `docs/` and `.md`, `.mdx`, `.markdown`, `.rst` and `.adoc` files |
| README, changelog | Existing files with these names |
| Dependencies | Existing manifests and lockfiles, such as `Cargo.toml`, `package.json`, `requirements.txt`, `App.csproj` or `pubspec.yaml` |
| A file with an extension | Every file whose path ends with that name, new ones included. Case does not matter |
| An API, behavior, interface, signature or formatting | Nothing. No file stands for these, so only the model sees the limit |

A patch to a protected file is refused at once. If a command changes one, the model is told to restore it. If it still differs at the end, OneTool lists the files and syncs nothing, unless the policy is `ask` and you approve what it shows. To release a held change, run `onetool --resume NAME --publish ask`, or take a copy with `--export`. The protection lasts until the session syncs, so a later task cannot release an earlier change. Until then the checkpoint uses version 4, which older builds reject. `Keep the tests unchanged`, `Never change the tests` and `without touching the tests` protect in the same way. Other wording may not be recognized: check the `PROTECT` line, which also marks a named file that does not exist.

File names decide what counts as a test. In a source file, inline Rust `#[cfg(test)]` modules must stay the same, and no test name or assertion may disappear and no skip may be added. An isolated session never syncs, so only patches are refused there. Disposable `run` has no such protection.

## Concurrent sessions

Start `onetool --name backend` in one terminal and `onetool --name frontend` in another, or omit `--name` to generate distinct names. Both can use the same sign-in. Close older versions first: v0.0.7 does not check the session locks.

Only one process can own a session name at a time. Use `/exit` in its terminal before opening that checkpoint elsewhere. Lock files may remain after exit; do not delete them. Signing out affects all sessions on their next account access, not requests already in flight.

Sessions can work in the same project. OneTool serializes the final sync checks and writes, not model calls or Docker work. If two edits conflict, sync pauses and retains the checkpoint for [recovery](workspace.md). Use separate worktrees to avoid overlapping edits.

## Task lists

Save a UTF-8 file named `tasks.md`. Put `---` on a line by itself between tasks; one after the last task is allowed. A task may span multiple lines.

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

OneTool queues up to 128 tasks locally (16 KiB per task, 1 MiB per file). It sends them in order, sharing the project and conversation. By default you review pending changes before sync. With `--mode auto`, each answer can trigger sync **even if the model reports a blocker**. Ask for test evidence; reaching the end is not proof that every test passed.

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
| `/resume NAME` | Switch to a session and continue any unfinished tasks. It must belong to this directory and have the mode of the open session, and match `--publish` and `--only` if you started with them. If it is refused, the prompt stays where it was. If input is piped, a failed `/resume` ends the run. |
| `/checkpoints` | List this session’s [pre-sync project backups](#restore-a-project). |
| `/restore N` | Check backup N against the current session and preview affected paths without writes. |
| `/undo N` | Preview reversing publication N, including any paths that would require deletion. |
| `/redo N` | After a completed restore, preview reapplying publication N. No writes. |
| `/restore N apply` | Repeat the preview and ask before replacing files and the saved project. |
| `/last` | Print the latest completed answer locally without calling the model. |
| `/plan` | Show the saved workflow, steps, criteria, milestone and check results. |
| `/checks` | Show the saved task card and baseline, required and manual checks. Command previews may contain private text. |
| `/context` | Show assembled bytes, the local budget, retained groups, compactions and [sourced notes](#structured-context). May show private text. |
| `/instructions` | Show [`AGENTS.md` guidance](#project-guidance) files, their scopes, overlaps and skipped files on stderr. Local only; says whether `--agents-md` sends them. |
| `/compact` | [Summarize earlier history](#manual-compaction) with the model between tasks. Uses session tokens. |
| `/map [WORDS]` | [Rank saved files](#project-map) by task or keywords. May show private paths. |
| `/memory` | Show [project memory](#project-memory) commands. Notes stay local by default. |
| `/verify [COMMAND]` | Rerun selected suites or run one Bash check against a disposable copy of the saved snapshot. |
| `/changes` | List the last task’s net sandbox changes (`A` added, `M` modified, `D` removed) without file contents. |
| `/diff [PATH]` | Preview changed lines on stderr. Use `/diff src/main.rs` to focus on one exact project-relative path. May display private text. |
| `/status` | Show model, sync mode, task counts, compactions and the local context meter. Also show the saved task outcome without a model call or checkpoint write. |
| `/only [PATH]` | Show or change the [part of the project](workspace.md#large-projects) that tasks work on. `/only PATH` replaces the selection, `/only + PATH` adds to it, `/only - PATH` removes from it and `/only .` selects the whole project. Takes one path. A change is saved, applies from the next task and gives the session [checkpoint version 5](compatibility.md#supported-contracts). Available since v0.8.1. |
| `/budget` | Show [task limits](#task-budgets), active time, reported tokens, missing usage and requested repairs on stderr. Local only. |
| `/usage` | Show tokens for the current or last task and the whole session on stderr. No model request or checkpoint write. |
| `/history [N]` | List the 10 most recent tool inputs, or preview input and output for one exchange (`/history 1` is newest). Includes all four tools. Exchanges that compaction moved to `history-N.json` are marked `archived`: they stay readable here but are no longer sent to the model. An archive that cannot be read is named. Local only; indices shift as tools run. |
| `/output list` | List the 10 most recent retained Bash results by exit code, without printing scripts or output. |
| `/output [N]` | Preview a retained Bash result on stderr. `/output` shows the newest; `/output 2` shows the previous one. Numbers shift as commands run. Previews may show private project data. |
| `/tasks FILE` | Run an ordered task list, then return to the prompt. |
| `/export DIR` | Copy saved project files without overwriting an existing directory. |
| `/exit` or EOF | Leave the prompt. Saved work remains available. |

`/changes` and `/diff` compare the last completed task’s starting snapshot with its final sandbox files, including in isolated sessions. They do not read the live project or Git history. Later host edits are not part of this comparison. The checkpoint retains changed originals and added paths until the next task; older sessions without a baseline need a new task first. Both commands limit each preview to 120 lines and 16 KiB, including any truncation notice. They replace terminal control characters with `�`. A `�` at the end of a line in `/diff` is a Windows line ending; it appears only when line endings are mixed or changed. `/diff` shows sizes instead of contents for binary files and text files larger than 256 KiB.

These are local controls, not tools for the model. Enter paths with spaces **without quotes** here. To send a prompt beginning with `/`, type `//` instead.

## Restore a project

**Preview only:** `/undo N` shows the reverse of publication N. If that publication added a file, the preview lists it as `removed` and blocks the entire operation rather than deleting it or silently undoing only some edits. For an interrupted restore use `/restore N` instead. After a successful restore, `/redo N` shows the original published changes only if both completed journals, both backups and the saved project agree. Both previews check affected host files under the same restrictions as restore. Neither accepts `apply`, prompts for approval, writes files or contacts the model. There is no redo write command.

Resume the synchronized session from its original directory. For example, to inspect and restore the project as it was before publication 3, enter one command at a time:

```text
/checkpoints
/restore 3
/restore 3 apply
```

`/checkpoints` lists up to 100 pre-sync backup IDs, newest first (scan limit: 16,384 entries). These are candidates, not a history of every tool call. `/restore N` validates the backup against the completed publication journal and saved project. It shows affected paths on stderr without file contents or writes. Paths may be private. If the full list exceeds 32 KiB, restore stops rather than asking you to approve an incomplete preview.

`apply` repeats the preview. Only `y` or `yes` approves it. Blank input, EOF or any other answer cancels. No model or Docker call is needed. A failed apply with redirected stdin stops the session so a queued confirmation cannot become a task.

- Use a writable four-tool session with `--publish always` or `ask`, no held work and no pending tasks. Isolated sessions, legacy backups without journals and `verified` or `never` policies cannot restore to the host.
- The saved project must match the publication’s output. Work backwards through matching points, not across intervening imports. If restoring would delete a file (including a published addition), rename it or truncate it to zero bytes, the entire operation is blocked.
- After confirmation OneTool rechecks the original directory, saved state and affected files under the publication lock. Conflicting edits stop the operation. Unrelated local files stay untouched; `/export` copies the restored snapshot, not later local edits.
- On success, the session keeps conversation history, `/last`, task counts and usage. The old plan, review and check results no longer apply. Start a new task for fresh evidence.

**Interrupted restore:** Writes are atomic per file, not per batch. Before starting another task, reopen the same session and retry `/restore N apply` with fresh approval. `prior-N.json` retains the pre-restore project and `restore-N.json` tracks progress separately from the original backup and journal. Completed files are checked, not overwritten. If a local edit conflicts, preserve it and compare a separate `/export` copy. Do not remove recovery files.

## Session storage

Use `/storage` to list logical bytes by session name, or `/storage demo` to see the checkpoint size and counts and sizes for histories, backups and publication journals for `demo`. The command works before the first prompt. It prints to stderr, reads metadata only and neither resumes nor locks another session. Active sessions may change during the scan. A listed checkpoint is not a guarantee that its contents are valid.

Only regular `state.json`, `history-N.json`, `before-N.json`, `prior-N.json`, `publish-N.json` and `restore-N.json` entries directly inside a session count. Sizes are per filename, not allocated disk blocks or unique physical bytes. Symbolic links, Windows reparse points, temporary files, locks, unknown names and subdirectories are excluded. The scan visits at most 16,384 directory entries and shows up to 100 sessions. A partial report totals only the rows and files shown; query a name directly for a separate scan.

**Retention:** Keep all checkpoints, archived histories, pre-sync backups and publication journals regardless of age. Exports are independent copies and are never searched or cleaned. The current format has no shared object store. The read-only cleanup preview reports **0 B eligible** because no artifact is known to be safe to reclaim. This command never deletes anything.

## Planning and verification

Four-tool sessions choose a workflow from the prompt without a planning request. The `PLAN` line shows that choice. Older Bash-only sessions and `run` keep their original behavior.

Put the request on the first line, as its first words: `Fix the login page` or `Add CSV export`. In Turkish the command may stand last, as in `Giriş hatasını düzelt`. A few other complete forms also count:

- a fix after its reason: `The login page crashes. Please fix it.`, `Giriş çöküyor. Bunu düzeltin.`
- `Help me fix the parser`, `I want you to add CSV export`, `CSV desteği eklemeni istiyorum`
- `Find the bug and fix it`, `Run the tests and fix the failures`, `Bunu düzelt ve testleri çalıştır`

Everything else defaults to inspection: questions, reviews, plans, quoted text, intentions such as `We need to update the changelog`, and other changes after a reason, such as `The cache is unused. Delete it.` `Could you fix this bug?` and `Bu hatayı düzeltebilir misin?` request a repair, despite the question mark. `Run the tests` and `Testleri çalıştır` request verification, not edits.

A ban such as `Do not change files` or `Hiçbir şeyi değiştirme` makes the whole task read-only, wherever it stands and also after `Edit:`. A ban that names only tests, documentation, an API, behavior, dependencies or files with an extension, such as `Do not change the tests` or `Testleri değiştirme`, limits the change instead, and OneTool [keeps those files out of the sync](#protected-files). If the ban contains any other word, or a later sentence could widen it, it covers everything.

A reason next to such a limit, as in `Fix the rounding. Totals are off by one cent. Do not change the tests.`, can look like a sentence that widens it. The task then stays read-only, and a `NOTE` line says so. Start the request with `Edit:` to allow the change: the named files stay protected and other sentences need not be recognized. General bans and requests to wait, such as `Wait for my approval`, still keep it read-only. Recognition of these is heuristic too, so with `Edit:` name everything that must not change.

Recognition is heuristic, in English and Turkish, and stays read-only when in doubt. Check the `PLAN` line, and use `Read-only:` to block writes or `Edit:` to request a change explicitly. Resuming a saved plan keeps its original mode.

- **Inspection** (questions and reviews): the engine rejects Bash and patches. Search and file reads remain available. **Verification** (`Verify this project`) rejects patches and discards Bash writes.
- **Edits** check changed projects before delivering an answer. **Bug fixes, features and refactors** also check the starting project and changed milestones. Ask for a regression test before the fix to capture a failing result. A matching baseline failure is reported separately; bug repair can target it.
- `/plan` shows the saved goal, steps, milestone, constraints, check results and last pause. Include `Constraints:` and `Acceptance:` lines in the task to highlight requirements. Only executable checks are scored, not arbitrary prose. For ordered work, add [dependent milestones](#dependent-milestones).

A root `Cargo.toml` selects `cargo test --offline --workspace`. Root `test*.py` files select Python `unittest` discovery. `tests/test*.py` also selects discovery in `tests/` unless root discovery already covers that package. Each check starts from the saved snapshot in a fresh offline container, not from live host files. Changes invalidate earlier results. An empty or incomplete suite, or one with new skipped tests, cannot establish a pass.

**Python packages.** If none of these match, OneTool looks for `test*.py` files that discovery reaches through packages, where every directory on the way has an `__init__.py`. Files such as `tests/unit/test_api.py` select discovery in `tests/`; files such as `app/tests/test_api.py` select root discovery, which is still labelled `root test*.py`. Only `unittest` runs: a project that imports `pytest` reads as `blocked: dependency`, and plain `test_…` functions as skipped. A selected suite stays required for the whole task. If you or the model add `tests/test_new.py` to a project selected through `app/tests/`, both suites run and `--publish verified` holds the changes for review.

**Rust in a subdirectory.** If there is still no suite and one directory directly below the root holds every `Cargo.toml`, such as `backend/`, OneTool runs `cd backend && cargo test --offline --workspace`. `/plan` and `doctor` still label it `Cargo.toml`. As with a root manifest, a pass covers only the Rust tests, but `--publish verified` then syncs every pending edit, for example in `frontend/`. Directory names may contain only ASCII letters, digits, `.`, `_` and `-`. With several separate Rust projects no suite is selected; use `/verify COMMAND`. If a second one appears during a task, the check reads as skipped. Every check is a cold build. If it exceeds `--command-seconds`, the task stops with an error; resume with a higher value, up to 600.

**Code in `src/`.** If a test file starts a line with an import of a module that exists only in `src/`, such as `from app import run` for `src/app/`, Python checks add `src/` to the end of the import path. Only `test*.py` files outside `src/` are read, not their helpers. Nothing is added if one of them mentions `sys.path`. This affects OneTool's own checks only; in Bash the model sets the path itself.

**Skipped tests.** A suite can pass with skipped tests (`#[ignore]`, ignored doc examples, `unittest` skips and expected failures) only if the same tests were already skipped before every unpublished edit. When such a suite would otherwise pass, OneTool runs it once more on the last published project (in an isolated session, on the project at the task start) and compares names; `unittest` suites also need a second run with `-v` to print them. A new or renamed skip, a skipped `unittest` case with a changed description, one caused by a changed helper, or a reference that cannot be read keeps the suite unverified, and at least one test must pass. The names cannot be read if tests print into the runner's rows, the suite fails to load or more than 256 tests are skipped. `SKIPS` reports the decision. Ignored doc examples are matched by file and item, not by position, so swapping which example on one item is ignored is not noticed. A read-only verification task changes nothing, so its skips are long-standing unless earlier edits are still held.

**Relative imports.** If `tests/` has an `__init__.py` and a test file there starts a line with a relative import that climbs to `tests` (`from .helper import` in `tests/`, `from ..helper import` in `tests/unit/`), the check adds `-t .` so the import resolves. Without a `tests/test*.py` file, helper modules and `__init__.py` files count as well. Case names then start with `tests.`, so a failure recorded before the first such import was added, or after the last was removed, counts as new, not existing. Test files that mix these imports with `import helper` for a file in `tests/` still fail.

```text
/plan
/verify
/verify python3 -B -m unittest tests.test_parser
```

`/plan` shows the check's exit status, command duration (excluding workspace setup and cleanup) and available test counts. OneTool matches Cargo target summaries on stdout and the final unittest report on stderr. A test name containing `skipped` is not a skip. Missing, inconsistent or truncated reports cannot prove a pass. A required check, a replay or `/verify` reads up to 1 MiB from each of stdout and stderr; beyond that the report counts as truncated. The model still receives only a short failure excerpt. With more than 256 failing tests, comparisons read as unknown. Older checkpoints retain their recorded outcomes without invented timings or counts.

For each required suite, `/plan` compares the latest check with the starting baseline. An **existing** failure matches the same runner, scope, test and diagnostic. A different diagnostic is **new**, even if the last 2 KiB look identical. **Resolved** requires the original test to pass; a missing or renamed test is **unknown**. Missing baselines, ambiguous identities and incomplete reports cannot prove a match. The checkpoint stores hashes for comparison, not longer failure logs.

`/verify` reruns selected suites and applicable preserved regressions. `/verify COMMAND` runs the supplied Bash command separately; success does not replace either kind of required evidence. Both record evidence in the checkpoint without inference, project writes or automatic repair. Failure previews can show private text.

### Dependent milestones

For an edit, bug fix, feature or refactor, write one `Milestone:` line per step, in order. Each line names the step, optionally lists earlier steps after `after`, and ends with the check that proves it:

```text
Add CSV export
Milestone: parser check: cargo test --offline parser
Milestone: writer after parser check: cargo test --offline writer
Milestone: docs after writer check: grep -q CSV README.md
```

- Up to 8 milestones are read. Names have 1 to 64 bytes without commas, must be unique, and `after` may name only earlier lines, so cycles cannot occur. At least one line must name a prerequisite. Otherwise OneTool prints `MILESTONE ignored: REASON; direct path` and runs the task without milestones. Prompts without `Milestone:` lines, inspections and verification tasks are unchanged.
- Only the check marks a milestone met. After each project change, OneTool runs, in a fresh offline copy of the saved snapshot, the check of each milestone whose prerequisites are met on that snapshot. A check that exits 0 marks its milestone met; the model's own account never does. A change makes earlier results stale, so the checks run again in order.
- The checkpoint keeps each milestone's prerequisites, check, attempt count and last result. On resume, OneTool prints the first unmet milestone and starts there. The instructions sent to the model contain only counts and the line number of the next milestone, not your text.
- Verification passes only when the required suites pass and every milestone is met on the final snapshot. A failing check goes through the same repair rounds and budgets as a failing suite; attempts are records and never add repair rounds. An `Edit:` task with milestones is checked even when it changed nothing. Without a supported suite, verification stays `unavailable` even when every milestone is met. `/plan` lists each milestone with its state, attempts and check.
- v0.1.0 ignores saved milestones: rolled back to that build, such a task resumes without them.

### Preserved regressions

Verification also checks **the original tests against the current implementation**. For example, replacing `assertEqual` with an unconditional pass can make the current suite green. The original assertion can still fail, so `checks[0].outcome` can be `passed` while `preserved` and overall `verification` are `failed`.

Automatic checks at changed milestones and before answering share evidence for the same snapshot. `/plan` and `/checks` show the saved result and available target reports. `/changes`, `/diff` and the approval preview show the applicable result without running commands. See [target selection and limits](workspace.md#preserved-test-copies).

| `preserved` | Meaning |
| --- | --- |
| `passed` | All selected original targets ran, with matching named cases, counts and successful exits. The current suites must also pass. |
| `failed` | At least one compatible original target produced a confirmed test failure. The usual baseline comparison and repair limits apply. |
| `unavailable` | Without a confirmed failure, at least one target could not be restored, run or confirmed. This prevents a pass but does not request repair by itself. |
| `not applicable` | No original test target needed replay. Only current suites count. |

JSON, JSONL `task.result` and JSON result export share this optional v1 field. Absent or `null` means no recorded assessment, not success. The `checks` array and counts still describe current suites only. Markdown export includes a recorded assessment. Consumers validating against a closed schema should update to the [current result schema](schemas/result-v1.schema.json); it also accepts old records. No new approval prompt or exit code is introduced.

When a check fails for good, the answer is only `Not verified: …`, because the model may claim success. Its own text appears on stderr after `MODEL SAID`, at most 16 lines, under the same [`--tool-details`](#following-a-task) rules as tool previews: by default in a terminal only. A task stopped by a repair limit has no such text.

For repairable failures OneTool withholds the proposed answer and sends a bounded diagnostic, with the command of a failed required suite, back to the model. It reruns the selected suites after edits. The engine allows at most two rounds, one per distinct failing snapshot, with a shared budget of eight tool calls and ten minutes since the first repair request, checked between turns and preserved on resume. Missing tools or dependencies require local action; run `onetool doctor`. `TASK` reports verification, publication and delivery separately. **Even unverified edits can sync with `--publish always`.** Use `--isolated` to start empty or see [publish policies](#publish-policies) for a project copy.

## Manual compaction

Use `/context` to inspect the local budget without a model call. In a four-tool session, `/compact` can shorten history before the automatic 80% threshold. It keeps the original goal and two newest groups verbatim, including `/last`. A tool call and its result stay together. With no older groups, it makes no request and writes nothing.

Otherwise OneTool sends the earlier transcript (which may contain private text and tool output) and any previous summary to the session model without tools. Reported usage counts toward the session, not the last task. OneTool stores the text as untrusted assistant notes, separate from sourced decisions and check evidence. It archives the previous history as `history-N.json` in the session directory and reports the before and after byte counts on stderr.

If the request fails, asks to run a tool, returns blank text or does not yield a smaller request within budget, the previous checkpoint remains usable. Check `/last` or retry `/compact`. Attempts and reported usage from a rejected response remain in memory until a later checkpoint. Automatic compaction and publication policies are unchanged.

## Tool arguments and results

New four-tool sessions can use these optional arguments. Existing sessions keep the tool definitions saved in their checkpoint, and their calls still work.

| Tool | Option | Effect |
|---|---|---|
| `read_file` | `more_ranges` | Up to 7 more ranges, returned in request order. Each may name another file in `path`; then a `== path ==` line precedes the rows of each file, and a file that cannot be read gives a note instead of failing the call. The 200-line and 8 KiB limits cover the whole call. |
| `read_file` | `outline` | Only lines that look like declarations or headings within the ranges, which may span the whole file. This matches common line patterns by file extension; it does not parse the code. |
| `search` | `glob` | A file, directory or gitignore-style pattern. It narrows the eligible project files and never adds excluded ones. |
| `search` | empty `query` | List the eligible file paths instead of matching lines, 100 per page. `glob` and `after` work as usual. |
| `search` | `ignore_case` | Unicode case folding. The query is still a literal. |
| `search` | `after` | Continue after the `path:line` named by a `[truncated] after …` marker. |
| `apply_patch` | `more_edits` | Up to 15 more edits in the same or other files. |

### File list in the first request

The first request of a new four-tool session also carries the paths of all eligible project files, so the model need not ask for them. It holds names only, no contents, and is labelled as data; a fixed sentence in the instructions of that request tells the model not to list them again. It is not repeated in later requests or saved in the checkpoint. A project with more than 50 files, or whose block would exceed 2 KiB, sends no list and the model searches as before. [Import filters](workspace.md) decide which files are eligible. Start with `--isolated` to begin without project files.

### Grouped edits and result lines

Grouped edits are all matched against the files as saved in the checkpoint. If any file has changed, or any anchor is missing, ambiguous or overlapping, no file in the group changes.

`read_file` does not show the `\r` of Windows line endings. A line break in `old_text` therefore matches either ending, and new lines take the ending found at that place. Text that contains a `\r` is used exactly as given.

The sandbox image has `python3` but no `python`. Bash runs `python3` for `python`, also in resumed sessions, `/verify COMMAND` and `Milestone:` checks. Other programs do not know the name, so `timeout 60 python …`, `env X=1 python …`, `sh` scripts and Makefiles still need `python3`.

Programs in a script get empty input, never the rest of the script: `input()` raises `EOFError` at once, and the next line still runs. Pipe the input in or use a here-document, for example `printf '2 3\n' | python3 app.py`.

Bash results contain a JSON line below the exit status:

```text
exit status: 0
result: {"changed_paths":[{"change":"modified","path":"src/lib.rs"}],"duration_ms":412,"exit_code":0,"paths_omitted":0}
```

`changed_paths` is the net change to the saved project, at most 32 paths or 2 KiB of names. It is empty for disposable checks and excludes filtered files and build output. OneTool ignores the duration when it looks for repeated results.

When the model sends one of these tools a value outside its limits, such as a query with a line break or a path outside the project, nothing runs. The model gets the reason as a failed result and the task goes on; stderr shows `rejected, nothing ran`. Three identical refusals in a row stop the task, as with any repeated call. An unknown tool, several calls at once or arguments that are not valid JSON stop it at once.

## Verbose diagnostics

In four-tool coding requests, OneTool shortens Bash results of at least 2 KiB when they contain six or more consecutive lines of recognizable Cargo build progress or passing Rust or Python unittest cases. It keeps the first and last lines of each run and counts the omitted lines. This is separate from the `[truncated]` marker for bytes lost during capture.

Exit status, stream labels, captured diagnostics, failure locations, totals and truncation markers stay in the request. Unrecognized formats pass through unchanged. Verification, saved history and the context meter still use the original captured results.

## Repeated file reads

Every `read_file` still runs in Docker. After context assembly and any compaction, OneTool can replace duplicate numbered lines in the outgoing coding request with a shorter reference to an earlier call. The full result must be in that same request, with the same path, ranges and text. Outlines are never replaced. A new task, Bash or a patch starts a fresh comparison. Errors, truncation markers and repetition warnings stay visible.

Checkpoints, local history, the `/context` byte meter and compaction thresholds still use the original results. This reduces repeated request bytes, not tool calls.

## Project memory

Save a convention or name a built-in check after a task in a synchronized four-tool session. Nothing is learned automatically. At the prompt:

```text
/memory set style Keep public APIs backward compatible.
/memory show
/memory set style Keep public APIs and error codes backward compatible.
/memory forget style
```

- `/memory show` prints the entries, their freshness and the last user update (`session#task`) on stderr. It can reveal private text. `/memory set KEY TEXT` adds or replaces a note. Use up to 32 keys of 1–64 ASCII letters, digits, hyphens or underscores; each note is a single line of up to 512 UTF-8 bytes. Never save secrets.
- `/memory command KEY SUITE` stores a suite name, **not shell text**. Use `cargo`, `unittest` or `tests-dir` if detected. `/memory verify KEY` rechecks discovery and runs the built-in command as a manual `/verify` on a disposable offline copy. It does not publish or count as a required pass. Nothing runs on save or recall.
- An entry is current only when its saved digest matches both the session snapshot and a fresh scan of eligible project files. If the project changes, start a new task to import the changes. Review `/memory show`, then use `/memory refresh KEY` to reaffirm one entry or replace it. A suite must still be detected. `/memory forget KEY` removes one entry; `/memory clear` removes all entries for this project, not transcripts or previous outputs.

Notes stay local by default. **`onetool --resume demo --memory 'Explain this API'` sends current notes to the model** for this invocation only. OneTool includes whole notes in key order as untrusted history, within 4 KiB of spare request space. It does not insert them into saved prompts or summaries. The model may repeat shared text in answers or tools. Suite entries, local paths and source metadata are not added to requests. Without the flag, normal tasks do not read project memory.

The local store is `~/.onetool/sessions/memory-<root-hash>.json` (plaintext, format v1, 64 KiB maximum). It is shared by sessions using the same local storage and canonical project directory, not by repository name or Git remote. Moving a project changes its key. A separate lock serializes updates; retry a busy edit. Isolated and Bash-only sessions cannot use this store.

## Project guidance

OneTool reads `AGENTS.md` files only when you ask. **`onetool --agents-md 'Fix the parser'` sends them to the model** for this invocation only; the flag is not saved, so resume with it again to keep sending them. It needs a synchronized four-tool session: it cannot be combined with `--isolated`, and resuming an isolated or Bash-only session with it is an error. No configuration file can turn it on, including `.onetool.json`.

- OneTool sends every eligible file named exactly `AGENTS.md`, at the root and in subdirectories, from the snapshot taken when the task started. Edits made during the task, including the model's, are not sent until a later task rescans the project.
- A file applies to its directory and below. Files go shallowest first, then by path. Up to 16 files of at most 8 KiB each and 24 KiB in all are sent whole. Larger, extra or non-UTF-8 files are skipped whole. If the request has no room, the deepest files are left out first.
- The files go beside the conversation in one block, each as a quoted string. While the block is sent, OneTool's instructions gain a fixed text that tells the model to follow it, and to say in its answer when it leaves out something a file asks for. The file text itself never becomes system instructions, tool definitions, saved history or checkpoint fields, and compaction requests do not include them. The model may still repeat their text in answers, which are saved. The block says that application rules and your requests take precedence, and that a deeper file refines a shallower one. OneTool does not check whether the model follows that order, or the files at all: in [small live tests](outcomes.md#delegation-trial-2026-12-25) one model often ignored them before OneTool told it to follow them and followed them in every attempt afterwards. Put rules that matter in your request and check the result.

**Turn this on only for repositories you trust.** The model now acts on what these files say. They cannot change the sandbox, tools, limits, approval or publication policy, which OneTool enforces itself, but a harmful rule can shape the code it writes. With `--publish always` or `verified` that code can reach your project without a review; use `--publish ask` when unsure. In [nine small live attempts](outcomes.md#hostile-guidance-run-2026-12-26) one model skipped openly bad rules, but it never reported them, and disguised ones were not tested. OneTool now asks the model to report a skipped rule. In [fifteen more attempts](outcomes.md#skipped-rule-run-2026-12-26) it reported all twelve skipped rules and raised no false report. **OneTool does not check this, so an answer without a report does not mean that every rule was followed.** The report is the model's own description; it can carry content from the file into the saved answer and into `--json` output.

`/instructions` lists each file with its scope, size and status: included, refines another file, or skipped with the reason. It reads the saved snapshot, makes no model request and writes nothing. OneTool does not detect conflicting wording between files; overlapping scopes are shown so you can review them.

## Project map

After a task, use `/map` to rank eligible paths in the saved snapshot by the current or last plan goal. `/map parser tests` uses those words for this view only. File names take priority over directory matches. Joined names match by their parts: `user service` finds `UserService.ts`. Without a goal or keywords, common manifests, entry points and tests come first. Ties use path order.

Arrows suggest up to three local links per row from simple Rust `mod` declarations or Python imports in the first 512 lines. This is not a complete dependency graph. Output on stderr is limited to 24 rows and 4 KiB, and may reveal private paths. The command does not read live files, send model requests or write the checkpoint.

## Structured context

In four-tool sessions, `/context` displays retained notes on stderr without making a model request or writing a checkpoint. Notes can contain private text. The optional `structured` field in `state.json` is separate from generated summaries. Older checkpoints load without reconstructing missing history; Bash-only sessions keep their original behavior.

Use one item per line, for example `Requirement: keep UTF-8`, `Decision: use tabs` and `Open question: strict mode?`. Turkish labels include `Gereksinim:`, `Karar:` and `Açık soru:`. To close that question, include `Resolved: strict mode?` or `Çözüldü: strict mode?` in a later prompt. Matching is exact. Other user lines are requirements unless they end in a question mark. Label the constraints that matter (`Constraint:` or `Kısıt:` also work): when a list is full, assistant notes and then the oldest unlabelled lines are dropped before labelled ones. Once 32 labelled notes fill a list, later unlabelled lines are not recorded. A compacted request says when any of your notes are missing. Decisions and questions from final answers are attributed to the assistant, not the user. Source references identify the task and line. Tool output and generated summaries never supply these notes.

The checkpoint retains up to 32 entries per text category (whole lines up to 1,024 bytes each), up to 128 net sandbox paths, and current snapshot check outcomes by task and source. A changed snapshot invalidates paths and checks, not user constraints. See `/checks` for detailed reports. After compaction, up to 4 KiB of historical data fits into spare request space, prioritizing user notes and excluding manual checks. This transient block is separate from the assembled byte meter and grants no permissions or verification credit.

## Session configuration

OneTool accepts budget defaults for coding sessions. For each field, the first value wins:

1. An explicit CLI flag, such as `--tokens 20000`.
2. `.onetool.json` in the current synchronized project directory, **only with `--project-config`**. Review the file before each use: it can raise or lower user defaults. No parent directories are searched.
3. The optional user file `~/.onetool/config.json` (`$HOME\.onetool\config.json` in PowerShell).
4. Built-in defaults: no optional turn, time or token cap; up to two repair rounds.

Both files use the same UTF-8 JSON object (v1):

```json
{"version":1,"turns":12,"task_seconds":300,"tokens":40000,"repairs":1}
```

Only `version` is required. Omit a field to inherit it. `turns`, `task_seconds` and `tokens` are positive integers; `repairs` is an integer from 0 to 2. Unknown or duplicate keys, `null`, unsupported versions, links and files above 16 KiB are rejected. Neither file can set permissions, publication, memory sharing, commands or output options. A requested project file must exist. Isolated sessions cannot use project settings.

```powershell
onetool --project-config --tokens 20000    # Inspect effective settings with /budget
onetool --resume demo --no-config          # Ignore both files; repeat any CLI limits needed
```

Settings are read once per invocation, not saved in checkpoints. Repeat `--project-config` on resume to use the project file again. `--no-config` and `--project-config` are mutually exclusive. Invalid settings stop startup before work resumes. Standalone result and project exports and disposable `run` do not load settings.

## Task budgets

OneTool accepts optional limits for each coding prompt, including each item in a queue. Flags apply to this invocation only. Repeat them on resume or use [session configuration](#session-configuration). `/budget` prints those limits and the current or last task's recorded spending on stderr without a model call. It works before the first task too.

```powershell
onetool --name parser --task-seconds 300 --tokens 20000 --repairs 1 'Fix the failing parser test'
# If paused, raise the relevant limit while keeping the others:
onetool --resume parser --task-seconds 300 --tokens 40000 --repairs 1
```

- `--task-seconds N` limits active task time, including saved milliseconds from previous runs. It excludes time between runs, publication and delivery. The existing one-hour prompt deadline per invocation still applies. A timeout discards unfinished tool work, not the last saved exchange.
- `--tokens N` checks reported input plus output before another model request, including after automatic compaction. Cached and reasoning tokens are subsets. The current exchange can cross the threshold and a final answer can still complete; this is **not a billing ceiling**. A missing usage report stops further requests under this flag. Manual `/compact` is session work, not a task charge.
- `--repairs N` permits 0–2 automatic verification repair rounds. `0` pauses at the first repair request. The withheld answer counts toward usage; the saved diagnostic is ready for the next turn. The existing two-round, eight-call and ten-minute engine safeguards still apply.
- `--turns N` keeps its existing behavior: a fresh per-prompt allowance on each invocation, not a cumulative limit. Seconds, tokens and turns must be positive.

A budget pause exits with code `1` before publishing the unfinished task or starting the next one. Use `--resume NAME` with a higher limit or remove the limit. Missing task time or usage in an older checkpoint is unknown, not zero: omit that flag to proceed. If a file supplies the limit, edit the file or use `--no-config` and repeat any limits you want to keep. Counters reset only on the next prompt. Review the [publish policy](#publish-policies) separately; limits do not disable writes after a completed answer.

## Following a task

**Session verbosity.** Use one of these flags per invocation, including on resume. Neither changes stdout, the saved session format or the publication policy. Both work with `--json` and `--jsonl`.

- `-q`, `--quiet` hides timers, automatic tool previews (even with `--tool-details on`), routine checkpoint notices and detailed success cards. The task outcome, verification results, approvals, errors and recovery instructions remain visible. This is not unattended mode.
- `-v`, `--verbose` adds serialized model request sizes and check exit codes, durations and available test counts to stderr. It does not enable tool previews in redirected logs.

Type `/help`, `/status` or `/diff` and press Enter to inspect a session even in quiet mode. Enter alone declines publication at `[y/N]`. Use `/exit` or EOF to leave. If `COLUMNS` reports 14 or fewer columns, the timer uses separate lines rather than overwriting a wrapped line.

The task card, `/status` and `/checks` read the same saved result. `SAVED` lists the checkpoint, sandbox additions (`+`), modifications (`~`), removals (`-`), active task time and reported task tokens. Held changes are cumulative. Time covers task execution across resumes, not idle time between processes, publication or delivery. `NEXT` suggests a recovery or review action. `/checks` shows the recorded suite and latest manual command, exit, duration and snapshot without rerunning anything. Commands are stored locally; avoid secrets. `/checks` and `/context` write only to stderr, not the checkpoint.

`MODEL` counts session Responses attempts including compaction and interrupted requests. Retries are a subset, not extra attempts. Explicit resume is not a retry. Catalog queries are excluded. Counts survive checkpoints and normal four-tool pauses; a crash before saving can lose recent attempts. Legacy Bash-only sessions keep the last good project and transcript on failure; a task timeout also records elapsed time and completed response usage when available. Older checkpoints show counts since upgrade and no historical task duration; the next prompt starts a fresh timer.

Progress goes to stderr, leaving stdout for answers. Each model and tool step shows its turn and elapsed time. OneTool updates one timer line in a terminal; redirected logs and `TERM=dumb` use plain lines every five seconds. In an interactive terminal, added lines and passed steps are green, removed lines and failed steps red. The text says the same without colour; set `NO_COLOR` to turn it off. The Bash exit code comes from Docker. A failed command goes back to the model for repair; it does not by itself end the prompt. The Bash summary gives stdout and stderr byte counts and marks truncated streams. Use `/output` locally for the first 6 and last 14 lines of longer retained results, limited to 96 characters per line. Compaction may remove older results.

**Tool details.** In coding sessions, `IN` and `OUT` show the command, query, line range or patch and the result. One-line values stay on one line. A patch lists its `+`/`-` totals and at most 10 changed lines, a script its first 5 lines and last line, and a longer Bash result the first 2 and last 4 lines of each stream; `read_file` and `search` show 4 lines. Lines are limited to 96 characters and the rest is counted as omitted. Tool text always follows a `|`, so it cannot pass for a OneTool status line or prompt. The default `--tool-details auto` shows these on interactive stderr only. Use `--tool-details off` for screen sharing or `--tool-details on` to include them in redirected logs. Previews escape terminal controls but can reveal private text; they are not secret redaction. These settings do not change what the model sees or what is saved.

**`/usage`.** `TASK` counts the current or most recently answered prompt, including any repairs and compaction. It resets on the next prompt, not on resume. `SESSION` includes that task and all earlier recorded usage. Add only input and output: cached and reasoning tokens are already included. `partial` counts responses missing usage; `unavailable` means there is no reported total. Older checkpoints retain their session totals but show task usage as unavailable until the next prompt.

`CONTEXT` measures the assembled request in KiB against the local byte budget. The meter flags the 80% compaction threshold. `/context` shows exact serialized bytes before workflow instructions or compaction and uses the current `--context-kib` cap. Before model selection the budget is provisional (96 KiB by default). `TOKENS` shows only the counts reported for each response; cached input and reasoning output are subsets, not extra tokens.

**Results and totals.** `RESULT` reports the current task's tool calls and failures. `answered` means the answer was delivered, not that tests passed. A paused task retains its last checkpoint; `delivery pending` means a saved answer needs publication or output recovery. Disposable runs cannot be resumed. `TOTAL` and `/status` count reported input plus output across the session, including compaction. Cached and reasoning counts are subsets. Totals persist at checkpoints, exclude any usage not saved by older versions and exclude interrupted streams without a completion. They are not a billing estimate.
