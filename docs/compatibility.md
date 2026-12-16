# Upgrading from OneTool v0.0.11

This guide covers the upgrade from v0.0.11 to v0.1.0. **An upgrade does not switch existing sessions to approval before sync.** v0.0.11 defaults to automatic sync. The v0.1.0 CLI defaults to `edit` for new synchronized sessions unless a mode or publication policy is supplied. Explicit `--publish` alone selects `auto`. To require review on both builds, start a new synchronized session with `--mode edit`.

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

The reader validates the [version and mode](../src/session/mode.rs) and reuses saved tool definitions. Unsupported versions are rejected, not converted. Do not edit the version or delete the checkpoint to force a resume. A supported version number alone does not guarantee that another build understands its tool arguments.

## Roll back on a copy

Stop all clients. Keep the upgraded sessions separately. Restore a **fresh copy** of the pre-upgrade sessions into the original, now vacant sessions location; never merge directories or overwrite the only backup. Use the original build to export a known delivered result and compare the session, task, answer and snapshot with the pre-upgrade result. If they differ, stop. Do not point the old build at newer checkpoints or an encrypted account record it cannot read.

**Account recovery is separate.** Restoring `~/.onetool/sessions` does not restore `~/.onetool/session.json`, its OS keychain key or a revoked login. Never replace the current account record with an older copy. If the keychain is locked, unlock it and retry with the newer build. If the key is permanently lost, follow the [account recovery instructions](../SECURITY.md#what-stays-on-disk). Use a separate profile for the older build.

Restoring sessions does not undo project edits or recover work created after the backup. Compare project files separately and preserve newer changes. [Project restore](cli.md#restore-a-project) is a different operation and does not rewind session history.

## Reproduce the checks

Use PowerShell 7.4+, the pinned Rust toolchain, Git history containing [v0.0.11](https://github.com/ersinkoc/OneTool/commit/df4d445db47e7d702ce2edcf969dc43fe330ed3f), both locked dependency sets and [local Linux Docker](installation.md#check-local-readiness). Run from the repository root:

```powershell
pwsh -NoProfile -File ./tests/compatibility.ps1
if ($LASTEXITCODE) { throw 'Checkpoint round trip failed' }
pwsh -NoProfile -File ./tests/automation.ps1 -ExitCriteria
if ($LASTEXITCODE) { throw 'Automation or recovery checks failed' }
```

The [round trip](../tests/compatibility/roundtrip.rs) uses temporary source copies and the loopback test CLI. The release creates three synchronized sessions (`auto`, `auto` with `never`, `edit`). The checkout reads their results, advances copies to task 2 and refuses version 255 without rewriting the invalid bytes. The release then reads a separate copy of the pre-upgrade backup. This tests session compatibility, not account migration, in-place downgrades or every historical release.
