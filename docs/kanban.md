# OneTool · v0.0.11

| Ready | In progress (limit 1) | Done |
| --- | --- | --- |
| [§11.2 Terminal and exit behavior](../roadmap.md#112-automation-contract) | — | OT-11-06 · [JSON and JSONL](cli.md#machine-output) |
| | | OT-11-05 · [Undo and redo previews](cli.md#restore-a-project) |

## OT-11-06 · Session automation output

**Done in source.** [CLI fixtures](../src/acceptance/workflow/automation.rs) cover ordered resume, held approvals, missing versus zero counts and snapshot-specific checks. [Delivery test](../src/session/automation.rs) covers a failed flush and retry. [PowerShell schema check](../tests/automation.ps1) validated 3 redirected results and 9 events offline. Windows, Rust 1.99.1 and Linux Docker: 179 serial tests passed, none skipped. Formatting, Clippy, debug build, session help and empty-input rejection passed.

## OT-11-05 · Guarded undo and redo previews

**Done in source.** [Roadmap §11.1](../roadmap.md#111-working-modes-and-recovery-controls). `/undo N` and `/redo N` show affected paths without writes, approval prompts or model calls. Redo requires matching publication and restore records. Conflicts, partial restores and deletions block the operation. Only `/restore N apply` can request a write.

[CLI tests](../src/acceptance/workflow/restore.rs) and [interruption test](../src/session/publication/restore/tests.rs): 13 focused tests and all 174 serial tests passed on Windows with offline Linux Docker. Formatting, Clippy, debug build and REPL help passed.
