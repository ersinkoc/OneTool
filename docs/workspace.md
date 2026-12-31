# Sync and recovery

[Quick start](../README.md#quick-start) · [CLI reference](cli.md) · [Privacy](../SECURITY.md)

`onetool` works in the current directory. `onetool --isolated` starts empty, not with a read-only project copy. For a disposable task with read-only input, use [`run --source`](cli.md#disposable-tasks).

## Automatic synchronization

New synchronized sessions ask for approval before step 3 by default. The steps below describe `--mode auto`, which can publish without asking. An explicit `--publish` without `--mode` also selects `auto` with the requested policy. [`--publish`](cli.md#publish-policies) can instead hold changes for verification, confirmation or export. Held changes retain the original baseline for conflict detection; they are not a failed sync or a pending answer.

1. Before each new prompt, Rust snapshots eligible files from the directory where you started OneTool, including uncommitted edits. This is not a Git checkout. A paused prompt keeps its original snapshot on resume.
2. The tools share a private copy in `/work` inside offline Docker. The host project is never mounted. Changes are not visible in your editor during a command.
3. After the final answer, Rust checks the entire change set against the original bytes and current files. It backs up the starting snapshot, then writes eligible additions and edits via temporary files in the destination directories. Unchanged files are not rewritten. The next prompt picks up edits you make between tasks.

## Which files are included?

Regular files with portable paths, up to 4,096 files and 8 MiB total. Project-local `.gitignore` and `.onetoolignore` files use Git-style patterns, including in subdirectories. An exclusion in either applies even to tracked files. Add private paths and large generated directories to `.onetoolignore` before starting. For example:

```text
local-data/
*.sqlite
/config/production.json
```

OneTool skips dotfiles and hidden directories (including `.git` and `.env`), symbolic links, Windows junctions, common build and dependency directories, and [sensitive filename patterns](../src/project/sync.rs). Hard-linked inputs are skipped on Unix and stop import on Windows; exclude them with `.onetoolignore`. These filters are not a secret scanner. Bash can print any imported file to the model. Never use a home directory, drive root or untrusted shared directory. Use version control and review edits before running them locally.

**Rust projects:** Inside the coding sandbox, `cargo init` and `cargo new` default to `--vcs none`. This keeps Cargo from generating a `.gitignore` that would block synchronization. Manage Git in your local project.

## Project capacity

Both limits apply **after filtering**. The [medium and large project benchmarks](benchmarks.md) cover a one-byte edit, checkpoint, fresh Docker restore and guarded write at 1,024 files / 2 MiB and 4,096 files / 8 MiB. At the limit, an additional eligible file or byte can prevent a new snapshot. Leave room for generated sources. The scanner also bounds traversed entries (32,768), path depth (64 components) and path length (1,024 UTF-8 bytes); long names can exhaust the separate transfer budget.

A 16,384-file / 32 MiB or 65,536-file / 128 MiB eligible project is **not supported**. See [large projects](#large-projects) for how to work on a part of one. `onetool doctor` checks the current filtered tree without executing the project. A successful scan does not guarantee a build fits the sandbox or a long session fits the 32 MiB checkpoint limit.

## Large projects

A repository with thousands of files works when the part a task needs fits the limits. When a project does not fit, OneTool stops before it saves a session or sends your request to the model, and lists the largest directories and files on stderr. `onetool doctor` shows the same list:

```text
[FAIL] Workspace: this project is too large. 8,302 eligible files, 2.5 MiB. The limit is 4,096 files and 8 MiB after filtering.
    4,001 files     2.0 MiB  "services/"
    4,000 files     0.5 MiB  "fixtures/"
    2,500 files     1.3 MiB  "services/web/"
    1,501 files     0.8 MiB  "services/api/"
      300 files     0.2 MiB  "libs/"
```

Each line includes the subdirectories, so `services/web/` is also counted in `services/`. `"./*"` stands for the files directly in the project root. A file of 1 MiB or more can get its own line. Counting stops after five seconds; the totals then say `At least`.

**Name what the task needs** with `--only`, from the project root. Repeat it for each file or directory. `--only` is available since v0.8.1; with an older version, use the `.onetoolignore` list below.

```sh
onetool doctor --only services/api --only libs --only pyproject.toml
onetool --only services/api --only libs --only pyproject.toml 'Fix the failing test'
```

- The model sees only these files, and the limits apply only to them. Include the build files, shared code and tests that the task needs; tests that need the rest fail in the sandbox. OneTool tells the model that the project has more files.
- Paths are exact, without patterns, and must exist. The `.gitignore` and `.onetoolignore` files of the whole project still apply: `--only` never includes a file they leave out.
- For Python tests in a nested package, also select the `__init__.py` files above it, for example `--only services/__init__.py`. After v0.8.1, `onetool doctor` and the start of a task name them if no test suite is found without them.
- If a check stops with `blocked: dependency`, the missing module may be a part you did not select. Add it with `/only + PATH`, after any held edits of the task are synced. With `--resume`, repeat every `--only` path, because the new list replaces the old one.
- New files outside the selection are neither saved nor synced.
- Checks run on the selected part only, also with `--publish verified`. A pass says nothing about code elsewhere that uses the changed files: run the full test suite before you commit.
- `--agents-md` sends only the `AGENTS.md` files inside the selection. Add `--only AGENTS.md` for the one at the root.
- The session keeps the selection. Between tasks, `onetool --resume NAME --only web 'Next task'` replaces it and `--only .` selects the whole project again. The conversation stays, including what earlier tasks showed the model. OneTool refuses the change while a task is unfinished or its edits are not synced; queued tasks that have not started run with the new selection. Once a task ran with another selection, [`/restore`](cli.md#restore-a-project) refuses earlier publications.
- At the prompt, `/only` shows the selection. `/only + libs` adds a path, for example one that the model says it needs; `/only - libs` removes one, `/only web` replaces them all and `/only .` selects the whole project. The rules above apply. Until the next task starts, `/map`, `/diff`, `/verify` and `/export` still use the saved files. If input is piped, a refused `/only` ends the run, so the next line cannot run on files you meant to leave out.
- A change to a part that is over the limits is refused, and the session keeps its selection.
- A session with a selection uses [checkpoint version 5](compatibility.md#supported-contracts), which v0.8.0 and older refuse to open.

**For a permanent choice**, put a list like this in `.onetoolignore` at the project root:

```text
/*
!/pyproject.toml
!/libs/
!/services/
/services/*
!/services/api/
```

`/*` leaves everything out and each `!` line brings one path back. For a nested directory, bring its parent back, leave the parent's contents out, then bring back the part you need. Files that `.gitignore` excludes stay excluded.

**Starting in a subdirectory** also works if it builds on its own, but OneTool then does not read `.gitignore` or `.onetoolignore` files **above** that directory. Files that the root rules keep private can be included. Prefer `--only`, or copy those rules into the subdirectory first.

The limits also apply to what a task creates. Keep generated output in `target/`, which is neither saved nor synced; a command that leaves more than 4,096 eligible files or 8 MiB elsewhere fails, and OneTool keeps the last checkpoint.

## Reviewing test changes

`/changes`, `/diff [PATH]` and the interactive publication preview show `TEST REVIEW` before the file list. Check the named files even if verification passed: replacing an equality check with `self.assertTrue(True)` can still produce a passing run. `/changes` lists paths and reasons without printing test code; `/diff PATH` can show private text.

These are hints from the saved snapshots, not a parser or a publication gate. OneTool compares common Rust `#[test]` and `#[tokio::test]` functions and Python `def test…` cases, skip markers and assertion lines. Renames and formatting changes can trigger warnings; multiline expressions, generated tests and repeated names across classes or modules can hide changes. Binary or oversized `.rs` and `.py` files (over 256 KiB) are marked unavailable. No original tests are rerun by this review.

## Preserved test copies

OneTool uses the task's saved workspace baseline (or isolated review snapshot), not Git or live host files. After sync the review delta retains changed originals for `/verify`. For each compatible changed or deleted test file, OneTool puts just that original file at its old path in a disposable copy of the **current** snapshot. A move is checked at the old path. Current tests, including any new files, still run normally. Unchanged files and additions have no separate replay; a changed file can rerun unchanged cases within that target.

- **Rust:** conventional `tests/NAME.rs` integration targets with imports and top-level `#[test]` functions, via `cargo test --offline --test NAME`, at the root or in the [one subdirectory](cli.md#planning-and-verification) that holds the Rust project. Changed inline tests in implementation files are not spliced or restored.
- **Python:** `test*.py` files in the root, `tests/` or [packages](cli.md#planning-and-verification) with imports and simple `unittest.TestCase` classes and `test…` methods. Discovery uses a literal filename pattern, verbose case IDs and the same [import root](cli.md#planning-and-verification) as the suite. Target names are restricted to simple ASCII identifiers. If another package has a test file with the same name, the replay is unavailable.
- **Limits:** selection is conservative and line-based, not a language parser. Mixed implementation and tests, custom layouts, generated cases, helpers, duplicate IDs, binary or oversized targets (over 256 KiB) and unfamiliar runner formats may be unsupported. A changed API, missing offline input, timeout, [new skipped case](cli.md#planning-and-verification), a failure beside a skipped case, incomplete or truncated report cannot prove a pass. Review code and build configuration too: this is not attestation against a project that forges runner output.

Each target uses the existing offline Linux Docker check runner, command timeout, resource and capture limits. Checks are sequential, with at most eight additional containers per checked snapshot per run; uncovered targets prevent a pass. Copies must fit the normal project limits. They never become the active workspace, a publication source or a project export. Cleanup follows the same timeout and cancellation path as ordinary verification.

Only bounded evidence is saved, not an extra snapshot. Resume can reuse a matching result; a subsequent edit invalidates it. Explicit `/verify` requests a fresh run. Legacy checkpoints can lack evidence; a known test change without replay is unavailable. See [result meanings](cli.md#preserved-regressions). `--publish verified` needs a verified result; default sync and explicit approval are still separate decisions.

## Sandbox versus host

**Sandbox changes.** When a coding command changes the `/work` snapshot, `SANDBOX` shows how many files it added, modified or removed, even if the command failed. These counts include executable-bit changes but exclude build directories such as `target/`. Only `Synced` confirms writes to your local project. Deletions are never published. In synced sessions, Rust checks new sandbox filenames against the same eligibility and nested ignore rules as host import before reading their contents. Excluded files stay in the current container only. Host publication still checks conflicts and protection rules. Isolated sessions keep their own export rules.

**Incremental transfer.** After Bash or a successful patch in a synchronized session, Docker reads all selected files but sends file contents back only for new or changed files. Rust checks SHA-256 digests against the preceding sandbox snapshot, keeps executable-bit changes separately and validates the complete result before replacing it. The original host baseline still governs publication. Initial restore, isolated sessions and on-disk checkpoints still use full snapshots.

**Checkpoints.** After each completed tool exchange, OneTool saves the result and file snapshot together. Only regular files under `/work` persist (8 MiB total, 4,096 files). Links, empty directories, `.git`, `target`, `node_modules`, `__pycache__` and `/tmp` are excluded. Put build artifacts in `target/`. Uncheckpointed edits from a cancelled command are lost.

**Unix permissions:** Sync preserves the ordinary permission bits of existing files. It reports but does not apply changes to their executable flags. New executable files use mode `0700`, other new files `0600`. Export uses the saved project’s executable flags, so an exported copy can differ from the host.

## Conflicts and recovery

**When sync stops:** conflicting edits, missing originals, protected destinations, deletion, rename or emptying a nonempty file block publication and pause the queue. Writes are atomic per file, not across the whole batch. A late I/O error can leave some files applied. Avoid simultaneous writers during publication. Backups are pre-edit snapshots in `~/.onetool/sessions/session-NAME/before-N.json` (Base64 contents and executable flag per path).

From the original directory, choose one of these paths:

- **Retry publication** after resolving the cause: `onetool --resume NAME`. OneTool retries saved changes without repeating the completed prompt. After sync, it prints the pending answer before the next task. A crash before the delivery marker is saved can cause a repeat print.
- **Preserve conflicting edits**: `onetool --resume NAME --export ../recovered`. Compare the exported sandbox with your project and merge manually. Use a new directory under an existing writable parent. Export does not advance the queue.

## Interrupted publication

Before writing the first changed file, OneTool saves the original snapshot in `before-N.json` and records the intended sync in `publish-N.json` next to the checkpoint. The journal binds the answer number, project root and both snapshot hashes to a count of confirmed files in sorted order. Keep both files. A journal is not permission to publish: the current policy still applies, including fresh confirmation for `ask`.

Resume from the original directory with `onetool --resume NAME`. OneTool checks all destinations before continuing. It skips files already matching the target and writes only pending files that still match their originals (or absent new files). A recorded file that was reverted, a conflicting edit, or inconsistent recovery metadata stops the retry. Preserve local changes and use `onetool --resume NAME --export NEW_DIR` to compare a separate copy. Do not delete the journal to bypass a conflict or use an older binary for a partial sync.

Cancellation can take effect between files. If the process exits after replacement but before recording progress, retry uses the current bytes for that file; a revert to the original during this gap is indistinguishable from an untouched file. This is not a batch rollback or a guarantee against power loss.

**Delivery recovery:** OneTool saves a checkpoint after sync and before printing. If printing or saving the delivery acknowledgement fails, `onetool --resume NAME` replays the saved answer without repeating sync, calling the model again for that answer or counting its tokens twice. Edits made after sync stay intact. If the post-sync checkpoint itself fails, resume still checks the original changes for conflicts.

Older unbound sessions and `--isolated` sessions never acquire a project binding.
