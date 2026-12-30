# Upgrading OneTool

**From v0.8.0 to v0.8.1**, a session started or resumed with [`--only`](workspace.md#large-projects), or changed with `/only`, keeps the selected paths in an `only` field and uses **checkpoint version 5, which v0.8.0 and older refuse to open** (`unsupported checkpoint version`), because they would import the whole project and could send it to the model. Checked by hand on Windows x64 on 2026-12-27 with the published v0.8.0 binary and a prepared copy of a session: it refused version 5 and left the file unchanged. `--resume NAME --only .` removes the selection and restores the earlier version. If input is piped, a `/resume` that names an unknown or active session now ends the run with exit code 1 instead of continuing in the open session. Other sessions, default modes, publication policies, exit codes and machine output are unchanged.

**From v0.7.7 to v0.8.0**, default modes, publication policies, exit codes and the fields of machine output are unchanged. [More prompts count as a request for a change](cli.md#planning-and-verification). A script that relied on a prompt such as `The build fails. Fix it.` running read-only should add `Read-only:`. This matters most with `--publish always`, which writes without asking. In the other direction, a sentence that starts with `You must not edit files`, `Never modify anything` or `Change nothing`, and the words `do not make edits` or `without touching the code`, now make a task read-only that could write before. Tasks already saved in a checkpoint keep their mode.

A prompt such as `Fix the parser. Do not change the tests.` now edits instead of running read-only. If it changes a [protected file](cli.md#protected-files), even an `always` session ends with `publication: held` and exit code 0. The same goes for `Keep the tests unchanged` and `Never change the tests`, which v0.7.7 only passed on to the model.

While such a task has unpublished work, its checkpoint has a `protected` field and **version 4, which v0.7.7 and older refuse to open** (`unsupported checkpoint version`), because they would sync the change. The next sync restores the earlier version. Finish, approve or export such a session before a downgrade. Other sessions keep their versions.

**From v0.7.6 to v0.7.7**, checkpoints, default modes, publication policies, exit codes and machine output are unchanged. The first request of a new session in a project of at most 50 files also [lists its file paths](cli.md#file-list-in-the-first-request) and tells the model not to list them again. Checkpoints do not store the list, and saved sessions that already have an answer or a tool call are unchanged. Back up sessions as described below; to roll back, restore a fresh pre-upgrade copy, as for any downgrade.

**From v0.7.5 to v0.7.6**, checkpoints, default modes, publication policies, exit codes and machine output are unchanged. With `--agents-md`, a longer fixed text in the instructions also asks the model to report rules it skips, so answers can gain a line. Task files may end with a `---` line. New sessions offer a `path` in the `more_ranges` of `read_file`; saved sessions keep their tool definitions. v0.7.5 still loads a session that contains such calls, but `/history` there labels them `(refused)` although they ran. Back up sessions as described below; to roll back, restore a fresh pre-upgrade copy, as for any downgrade.

**From v0.7.4 to v0.7.5**, checkpoints, default modes, publication policies, exit codes and machine output are unchanged. A sync is now blocked when a task creates a name that differs only in case from a directory, or a directory that differs only in case from another name, such as `SRC/` beside `src/`. This also applies on Linux, where v0.7.4 allowed it, so an unattended run can end blocked. Directories that already differed only in case before the task are kept.

An empty `search` query now lists file paths instead of being refused, in new and saved sessions. New sessions send a slightly longer tool description. Back up sessions as described below; to roll back, restore a fresh pre-upgrade copy, as for any downgrade.

**From v0.7.3 to v0.7.4**, checkpoints, default modes, publication policies, exit codes and machine output are unchanged. Only runs with `--agents-md` differ: a fixed sentence in the instructions now tells the model to follow the files, so rules that v0.7.3 often left without effect can now shape its changes. Check your `AGENTS.md` files before using the flag in unattended runs that publish. Back up sessions as described below; to roll back, restore a fresh pre-upgrade copy, as for any downgrade.

**From v0.7.2 to v0.7.3**, checkpoint versions, default modes, publication policies, exit codes and machine output are unchanged. A coding task no longer stops when the model sends a known tool a value OneTool refuses: the refusal is saved as a failed tool call and the task goes on, so a run that used to exit 1 can now finish and, depending on `--publish`, sync. Bash-only sessions and `onetool run` still stop. If a task stops right after a model response, the saved usage now includes that response, so `--tokens` counts it on resume. v0.7.2 should read such a checkpoint like any other, but that is not tested. Back up sessions as described below; to roll back, restore a fresh pre-upgrade copy, as for any downgrade.

**From v0.7.1 to v0.7.2**, checkpoint versions, default modes, publication policies, exit codes and machine output are unchanged. Two things differ. Back up sessions as described below; to roll back, restore a fresh pre-upgrade copy, as for any downgrade.

**Sandbox facts in v0.7.2:** new sessions carry them in the saved instructions instead of the tool description. Saved sessions keep both texts as they are, and the checkpoint format is unchanged.

**`python` in the sandbox from v0.7.2:** Bash now runs `python3` for `python`, in new and resumed sessions. A `/verify COMMAND` or `Milestone:` check written with `python` used to read as `blocked: environment`; it now runs, so it can pass or fail, and with `--publish verified` a task whose milestones pass can then sync. Sessions created by v0.7.1 keep a saved description that says `python` is missing. Checkpoints and machine output are unchanged.

**From v0.7.0 to v0.7.1**, checkpoints, default modes, publication policies, exit codes and machine output are unchanged. New sessions send the model a slightly longer tool description that names `python3`; saved sessions keep theirs. Back up sessions as described below; to roll back, restore a fresh pre-upgrade copy, as for any downgrade.

**From v0.6.0 to v0.7.0**, checkpoint versions, default modes, publication policies and exit codes are unchanged. Machine output keeps its format, but one combination of values is new, as described below. More projects can pass or fail where they used to read as unverified. With `--publish verified`, a pass syncs changes that were held before; use `--publish ask` or `never` to keep reviewing them. Back up sessions as described below; to roll back, restore a fresh pre-upgrade copy, as for any downgrade.

- **Code in `src/`:** Python projects whose tests import from `src/` used to read as `blocked: dependency`. Their tests now run, so they can pass, fail and start repair rounds, and with `--publish verified` a pass then syncs, including in unattended runs.
- **Skipped tests:** a suite whose only obstacle is tests that were already skipped in the last published project now passes, and `--publish verified` then syncs, including in unattended runs. JSON can report `outcome: passed` with a nonzero `skipped` count; it did not before. The checkpoint gains two optional fields for this evidence. v0.6.0 has no rule for them and should still hold such changes under `verified`, but opening an upgraded checkpoint with it is not tested; restore a pre-upgrade copy instead.

**From v0.5.0 to v0.6.0**, checkpoint versions and fields, default modes, publication policies, exit codes and machine output formats are unchanged. Two verification changes let more projects pass or fail where they used to read as unverified. With `--publish verified`, a pass syncs changes that were held before; use `--publish ask` or `never` to keep reviewing them. Back up sessions as described below; to roll back, restore a fresh pre-upgrade copy, as for any downgrade.

- **Long reports:** a check now reads up to 1 MiB per output stream instead of 8 KiB. A suite that was held as truncated can pass or gain test counts on its next run, the same applies to replays of edited tests, and with `--publish verified` a pass then syncs, including in unattended runs. Evidence already saved as truncated is not reinterpreted, and failures compared with it read as unknown.
- **Rust in a subdirectory:** a project without another suite now verifies the one directory below the root that holds its Rust project. A task saved without a suite gains it on its next project change, without a starting baseline, so older failures can count as new. These checks are cold builds: one that exceeds `--command-seconds` now stops a task that used to finish as unavailable, so resume with a higher value. A task that moves its root `Cargo.toml` into one directory is checked there instead of failing. Failures can start repair rounds, and with `--publish verified` a pass syncs changes that were held before, including in unattended runs.

**From v0.4.0 to v0.5.0**, checkpoint versions and fields, default modes, publication policies, exit codes and machine output formats are unchanged. Python checks differ. A project whose tests sit only in packages now has a [verification suite](cli.md#planning-and-verification). A task saved without one gains it on its next project change, without a starting baseline, so older failures can count as new. A check already saved for a snapshot stays until the next change or `/verify`. Edited tests in packages are also replayed in their original form, in every project with a Python suite, where they used to count as unavailable. Both changes can turn an unavailable result into a pass or a failure: a failure can start repair rounds, and with `--publish verified` a pass now syncs changes that were held before, including in unattended runs. Use `--publish ask` or `never` to keep reviewing them. Suite names and labels are unchanged. Back up sessions as described below; to roll back, restore a fresh pre-upgrade copy, as for any downgrade.

**From v0.3.0 to v0.4.0**, checkpoint versions and fields, default modes, publication policies, exit codes and machine output are unchanged. Only terminal text differs: tool details can span several lines, and diffs and step outcomes use colour on interactive terminals. Scripts that parse stderr should use [JSON or JSONL](cli.md#machine-output) instead. Back up sessions as described below; to roll back, restore a fresh pre-upgrade copy, as for any downgrade.

**From v0.2.0 to v0.3.0**, checkpoint versions, default modes, publication policies, exit codes and machine output are unchanged. Three optional checkpoint fields are new: a record of each round once a repair starts, a mark on notes that came from labelled lines, and a flag that some user notes no longer fit. Sessions without them load as before, and notes saved by an older build count as unlabelled. Back up sessions as described below. To roll back, restore a fresh pre-upgrade copy, as for any downgrade; v0.2.0 opening a checkpoint that has the new fields is not tested.

**From v0.1.0 to v0.2.0**, checkpoint versions, default modes, publication policies, exit codes and machine output are unchanged. New sessions and resumed v0.1.0 sessions behave as before unless a task uses the opt-in features. A task with dependent [`Milestone:` lines](cli.md#dependent-milestones) adds its milestones to the checkpoint; tasks without them keep the v0.1.0 shape. [`--agents-md`](cli.md#project-guidance) is per invocation and saves nothing. Back up sessions as described below. To roll back, restore a fresh pre-upgrade copy, as for any downgrade; v0.1.0 does not read saved milestones.

**From v0.0.11 to v0.1.0:** this guide covers the upgrade from v0.0.11 to v0.1.0. **An upgrade does not switch existing sessions to approval before sync.** v0.0.11 defaults to automatic sync. The v0.1.0 CLI defaults to `edit` for new synchronized sessions unless a mode or publication policy is supplied. Explicit `--publish` alone selects `auto`. To require review on both builds, start a new synchronized session with `--mode edit`.

## Before opening saved work

1. Finish any interrupted [publication](workspace.md#interrupted-publication) or [restore](cli.md#restore-a-project) with the original build. Stop all OneTool processes. Keep the original binary and a separate backup of your project, including uncommitted changes.
2. Copy the entire `~/.onetool/sessions` directory to a new private location outside the project. Include journals, archives and backups, not only `state.json`. Compare the copy against the original before proceeding. These files contain unencrypted project and conversation data. Do not copy account tokens into a project or use a saved login as a rollback mechanism. See [account migration](../SECURITY.md#what-stays-on-disk).
3. Install or [build](installation.md#build-from-source) the desired version. From the original project directory, inspect a delivered result with `onetool --resume NAME --export-result json`. For project files use `onetool --resume NAME --export ../recovered` with a **new** destination. These exports do not continue the queue. An unfinished task may have no exportable result.
4. Only when ready to continue work, run `onetool --resume NAME` from the original directory. This may run queued tasks and write files under the saved policy. Omit `--mode`; start a different session to change modes. Compare saved work with the project before approving changes.

## Supported contracts

The supported automation interface is [v1 JSON and JSONL](cli.md#machine-output), not terminal wording or checkpoint JSON. `--json` delivers a single result; `--jsonl` streams ordered events. Sequence numbers restart per invocation. Deduplicate deliveries by session and task within one history. Check [exit codes](cli.md#exit-codes-and-non-interactive-sessions): 0 completed, 1 execution or validation failure, 2 parsing failure, 3 unattended approval required. Exit 0 alone does not establish verification or publication. Keep stderr separate and treat missing counts as unknown.

| Checkpoint | Supported behavior on resume |
| --- | --- |
| 1 | Automatic mode, including legacy Bash-only sessions. Isolated sessions stay isolated. Synchronized sessions may write automatically. |
| 2 | Automatic mode with an explicit restricted publication policy (`ask`, `never` or `verified`). |
| 3 | Saved non-auto mode. Synchronized `edit` requires `ask` or `never`. Read-only modes retain their restrictions. |
| 4 | Any mode, with unsynced work under [protected files](cli.md#protected-files). The next sync restores version 1, 2 or 3. |
| 5 | Any mode, limited to the part of the project chosen with [`--only`](workspace.md#large-projects). |

The reader validates the [version and mode](../src/session/mode.rs) and reuses saved tool definitions. Unsupported versions are rejected, not converted. Do not edit the version or delete the checkpoint to force a resume. A supported version number alone does not guarantee that another build understands its tool arguments.

## Defaults, modes and exit codes

These tables show what a command chooses before any model call: the working mode, the publication policy, whether edits can reach this directory and whether the prompt stays open. A [startup test](../src/session/startup/tests.rs) runs every row through argument parsing and session startup. It compares the mode, policy, isolation, whether the prompt opens and each refusal's exit code with the code. The other two columns follow from those: the test restates the write-back for each policy, and the run-time exit 3 is covered by an [acceptance test](../src/acceptance/workflow/exits.rs). The [publish policies](cli.md#publish-policies) say when each policy syncs and the [exit codes](cli.md#exit-codes-and-non-interactive-sessions) what each code means.

**New sessions**, run in the project directory. A row without a mode was refused with the exit code shown.

| Command | Mode | Policy | Edits reach this directory | Afterwards | Exit |
| --- | --- | --- | --- | --- | --- |
| `onetool` | `edit` | `ask` | After approval | Opens the prompt | 0 |
| `onetool 'Fix the tests'` | `edit` | `ask` | After approval | Exits | 0; declining or closing stdin holds the edits |
| `onetool -i 'Fix the tests'` | `edit` | `ask` | After approval | Opens the prompt | 0 |
| `onetool --non-interactive 'Fix the tests'` | `edit` | `ask` | After approval | Exits | 0, or 3 when edits wait for approval |
| `onetool --jsonl 'Fix the tests'` | `edit` | `ask` | After approval | Exits | 0; edits stay held until a text-mode review |
| `onetool --mode auto 'Fix the tests'` | `auto` | `always` | Automatically, guarded | Exits | 0 |
| `onetool --publish verified 'Fix the tests'` | `auto` | `verified` | Only when verified | Exits | 0 |
| `onetool --publish ask 'Fix the tests'` | `auto` | `ask` | After approval | Exits | 0 |
| `onetool --publish never 'Fix the tests'` | `auto` | `never` | Held in the session | Exits | 0 |
| `onetool --non-interactive --publish always 'Fix the tests'` | `auto` | `always` | Automatically, guarded | Exits | 0 |
| `onetool --mode edit --publish never 'Fix the tests'` | `edit` | `never` | Held in the session | Exits | 0 |
| `onetool --mode plan 'Plan the parser refactor'` | `plan` | `always` | No edits | Exits | 0 |
| `onetool --only libs 'Fix the tests'` | `edit` | `ask` | After approval | Exits | 0 |
| `onetool --isolated 'Build a word counter'` | `auto` | `always` | Never, isolated | Exits | 0 |
| `onetool --isolated --mode edit 'Build a word counter'` | `edit` | `ask` | Never, isolated | Exits | 0 |
| `onetool --mode edit --publish always 'Fix the tests'` | — | — | — | — | 1: `edit` allows only `ask` or `never` |
| `onetool --isolated --publish ask 'Build a word counter'` | — | — | — | — | 2: `--publish` needs a synchronized session |
| `onetool --isolated --only libs 'Build a word counter'` | — | — | — | — | 2: `--only` needs a synchronized session |
| `onetool --json -i 'Fix the tests'` | — | — | — | — | 2: machine output never opens the prompt |
| `onetool --non-interactive -i 'Fix the tests'` | — | — | — | — | 2 |
| `onetool --jsonl` | — | — | — | — | 1: no pending task |

**Resumed sessions.** The saved state names the checkpoint version, mode and policy, and whether edits are held from an earlier task. No task is pending unless the command adds one. A session keeps its mode, isolation and policy unless `--publish` changes the policy.

| Saved state | Command | Mode | Policy | Edits reach this directory | Afterwards | Exit |
| --- | --- | --- | --- | --- | --- | --- |
| v1 `auto` `always` | `onetool --resume demo 'Add tests'` | `auto` | `always` | Automatically, guarded | Exits | 0 |
| v1 `auto` `always` isolated | `onetool --resume demo 'Add tests'` | `auto` | `always` | Never, isolated | Exits | 0 |
| v2 `auto` `verified` | `onetool --resume demo --jsonl 'Add tests'` | `auto` | `verified` | Only when verified | Exits | 0 |
| v3 `edit` `ask` | `onetool --resume demo` | `edit` | `ask` | After approval | Opens the prompt | 0 |
| v3 `edit` `ask` | `onetool --resume demo --publish never 'Add tests'` | `edit` | `never` | Held in the session | Exits | 0 |
| v3 `edit` `ask` | `onetool --resume demo --only libs 'Add tests'` | `edit` | `ask` | After approval | Exits | 0 |
| v3 `edit` `ask` held | `onetool --resume demo --only libs 'Add tests'` | — | — | — | — | 1: finish the held sync first |
| v3 `edit` `ask` held | `onetool --resume demo --publish ask` | `edit` | `ask` | After approval | Opens the prompt | 0; shows a fresh preview first |
| v3 `edit` `ask` held | `onetool --resume demo --non-interactive --publish never` | `edit` | `never` | Held in the session | Exits | 0 |
| v3 `edit` `ask` held | `onetool --resume demo --non-interactive` | — | — | — | — | 3 before any output |
| v3 `edit` `ask` held | `onetool --resume demo --json --publish ask 'Add tests'` | — | — | — | — | 1: retry the approval in text mode |
| v3 `edit` `ask` | `onetool --resume demo --mode auto` | — | — | — | — | 1: start a new session to change modes |
| v3 `edit` `ask` | `onetool --resume demo --publish always` | — | — | — | — | 1: `edit` allows only `ask` or `never` |
| v3 `edit` `ask` | `onetool --resume demo --jsonl` | — | — | — | — | 1: no pending task |
| v3 `edit` `ask` | `onetool --resume demo --isolated` | — | — | — | — | 2: isolation is chosen at the start |
| v1 `auto` `always` isolated | `onetool --resume demo --only libs` | — | — | — | — | 1: `--only` needs a synchronized session |
| v1 `auto` `always` isolated | `onetool --resume demo --publish ask` | — | — | — | — | 1: `--publish` needs a synchronized session |

A queue from `--file` behaves like a single task, except that `--json` refuses more than one due task (exit 1) and a stop with exit 3 keeps the remaining tasks saved. Without `-i`, a resumed queue runs to its end and exits.

## Roll back on a copy

Stop all clients. Keep the upgraded sessions separately. Restore a **fresh copy** of the pre-upgrade sessions into the original, now vacant sessions location; never merge directories or overwrite the only backup. Use the original build to export a known delivered result and compare the session, task, answer and snapshot with the pre-upgrade result. If they differ, stop. Do not point the old build at newer checkpoints or an encrypted account record it cannot read.

**Account recovery is separate.** Restoring `~/.onetool/sessions` does not restore `~/.onetool/session.json`, its OS keychain key or a revoked login. Never replace the current account record with an older copy. If the keychain is locked, unlock it and retry with the newer build. If the key is permanently lost, follow the [account recovery instructions](../SECURITY.md#what-stays-on-disk). Use a separate profile for the older build.

Restoring sessions does not undo project edits or recover work created after the backup. Compare project files separately and preserve newer changes. [Project restore](cli.md#restore-a-project) is a different operation and does not rewind session history.

## Reproduce the checks

Use PowerShell 7.4+, the pinned Rust toolchain, Git history containing [v0.8.1](https://github.com/ersinkoc/OneTool/commit/803889e246bfe532749bdec1418435ebdb909d51), [v0.8.0](https://github.com/ersinkoc/OneTool/commit/25832db2785662e9c4b6ad4762acff5d28f3bc55), [v0.7.7](https://github.com/ersinkoc/OneTool/commit/6f0936c552f61548cad2619a4dee5ba75525876f), [v0.7.6](https://github.com/ersinkoc/OneTool/commit/b6c6d2dcc4da44a9e0bfa87d168fb2c563ec579a), [v0.7.5](https://github.com/ersinkoc/OneTool/commit/d5da17de47a2ff00a69a6c3d576fad1a2812eecb), [v0.7.4](https://github.com/ersinkoc/OneTool/commit/64cc9ae55f814fed64037599aec1088d4b8b5276), [v0.7.3](https://github.com/ersinkoc/OneTool/commit/83b551d29e21c54e9dd4fb1a8c68525a8e1262ec), [v0.7.2](https://github.com/ersinkoc/OneTool/commit/c8c2d41aa49c9c5c3e6453c6c793e3924eb7ebf1), [v0.7.1](https://github.com/ersinkoc/OneTool/commit/68eff7c18f5e7bec7aff5cf6ce78427a23477c3a), [v0.7.0](https://github.com/ersinkoc/OneTool/commit/52cd8acbc8344e02d9fb122ff677e7e7bfd0530d), [v0.6.0](https://github.com/ersinkoc/OneTool/commit/26e2c2e7b9b9171a50d23b88c93871deba43d0a2), [v0.5.0](https://github.com/ersinkoc/OneTool/commit/5a11b639e068eb1af1f897f6a39f3a5e530ca16f), [v0.4.0](https://github.com/ersinkoc/OneTool/commit/d84928995aee83a91fdd59a52d48d087c2c3a063), [v0.3.0](https://github.com/ersinkoc/OneTool/commit/831d3ba4574f5741d46c80362b589b62f77f1ec4), [v0.2.0](https://github.com/ersinkoc/OneTool/commit/aef849c7bea5114a8f3c37b594a4f4900ea515a9), [v0.1.0](https://github.com/ersinkoc/OneTool/commit/99941fb679cec09151d10419cad5060e8a659ce1) and [v0.0.11](https://github.com/ersinkoc/OneTool/commit/df4d445db47e7d702ce2edcf969dc43fe330ed3f), their locked dependency sets and [local Linux Docker](installation.md#check-local-readiness). Run from the repository root:

```powershell
pwsh -NoProfile -File ./tests/compatibility.ps1 -Baseline v0.8.1
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/compatibility.ps1 -Baseline v0.8.0
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/compatibility.ps1 -Baseline v0.7.7
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/compatibility.ps1 -Baseline v0.7.6
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/compatibility.ps1 -Baseline v0.7.5
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/compatibility.ps1 -Baseline v0.7.4
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/compatibility.ps1 -Baseline v0.7.3
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/compatibility.ps1 -Baseline v0.7.2
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/compatibility.ps1 -Baseline v0.7.1
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/compatibility.ps1 -Baseline v0.7.0
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/compatibility.ps1 -Baseline v0.6.0
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/compatibility.ps1 -Baseline v0.5.0
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/compatibility.ps1 -Baseline v0.4.0
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/compatibility.ps1 -Baseline v0.3.0
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/compatibility.ps1 -Baseline v0.2.0
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/compatibility.ps1 -Baseline v0.1.0
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/compatibility.ps1 -Baseline v0.0.11
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/automation.ps1 -ExitCriteria
if ($LASTEXITCODE) { throw 'Automation or recovery checks failed' }
```

The [round trip](../tests/compatibility/roundtrip.rs) uses temporary source copies and the loopback test CLI. The selected release (`-Baseline`, default v0.8.1) creates three synchronized sessions (`auto`, `auto` with `never`, `edit`), and since v0.8.1 a fourth with `--only`. The checkout reads their results, advances copies to task 2 and refuses version 255 without rewriting the invalid bytes. The checkout also starts a session with `--only`. The release then reads a separate copy of the pre-upgrade backup. v0.8.1 continues the new `--only` session and keeps its selection; older releases refuse it without changing it. This tests session compatibility, not account migration, in-place downgrades or every historical release.
