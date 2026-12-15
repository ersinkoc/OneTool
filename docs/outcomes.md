# Task success, repair and recovery metrics

`outcomes/v1` checks how OneTool handles known successes, failures and interruptions. It uses scripted loopback replies, temporary projects and offline Linux Docker. A passing test means the **observed behavior was correct**. It does not mean the project's tests passed. For example, `stale` must reject an outdated passing milestone and report a failed repair.

## Run from the repository root

Use PowerShell 7.3+, Git, Cargo, rustc and the [cached coding image](runtime.md#reproducible-development-profiles). No login is needed. Run one job at a time.

```powershell
pwsh -NoProfile -File ./tests/outcomes.tests.ps1
if ($LASTEXITCODE) { throw 'Outcome contract failed' }
$report = Join-Path ([IO.Path]::GetTempPath()) "outcomes-$([guid]::NewGuid()).jsonl"
pwsh -NoProfile -File ./tests/quality.ps1 -Suite outcomes -Samples 5 > $report
if ($LASTEXITCODE) { throw 'Check failed attempts before interpreting this run' }
Get-Content -LiteralPath $report -Tail 2 | ConvertFrom-Json | ForEach-Object metrics
```

The [runner](../tests/quality.ps1) emits an environment record with workload and executable hashes, then nine attempts per round in fixed order, `all_summary` and `warm_summary`. For 5 samples expect 57 JSON lines: one header, 54 attempts and two summaries. `all_summary.metrics` includes round zero; `warm_summary` excludes it. Do not add them together. `scenario_ms` includes setup, CLI processes, independent checks and cleanup; unlike the original `quality` suite, this is not CLI-only latency. Median requires 5 warm samples and p95 requires 20 (maximum 30).

## Reading the results

Each attempt represents one task even if it takes several invocations to resume. The [fixture](../src/acceptance/workflow/quality/outcomes.rs) records only selected counters, status and image identity. A successful `ok` requires one matching observation, the expected final state and exactly one passing Rust test. The test checks behavior independently, including held-out calculator assertions in a fresh container, final host contents and evidence that completed work was not replayed. Missing, malformed or duplicate observations fail the attempt; the runner retains elapsed time, finishes the batch and exits nonzero. A truncated batch without both summaries is not a result.

The [cohorts](../tests/outcomes.ps1) are fixed before the first attempt. They overlap; their sizes are not additive. Rates are fractions, not percentages.

| Metric | Numerator / denominator |
| --- | --- |
| Verified completion | Independently passing tasks with `verification: passed` / all `calculator`, `offline`, `stale`, `repair` attempts. Missing dependencies and unsuccessful repairs stay in the denominator. `first_try_rate` uses the same denominator but requires zero automatic repair rounds. |
| Failed repair | Confirmed final failure after a repair / scheduled one-round repair cases (`stale`, `repair`). A failed fixture leaves repair status unknown and the rate null. |
| No-progress stop | Checkpoints paused for repeated work / both guard probes (`stall`, `rerun`). `stall` repeats equivalent reads; `rerun` edits between reads and must reach the turn limit instead. A loop stop on `rerun` is a false stop. Missing stop evidence makes the rate null. |
| Recovery | Successful preservation and delivery / all interruptions: `repair` (turn cap during repair), `conflict` (publication retry) and `stream` (interrupted transport after compaction). Recovery does not imply project verification. |
| Synthetic tokens per verified task | Sum of input and output across **all** checkable attempts / verified tasks. Cached input is a subset, not an extra charge. Missing usage or unaccounted requests make totals unavailable; no successes makes the ratio null. |

`architecture` is a no-write inspection control, not a checkable project. `calls` counts request attempts, including retries, not completed tools. `retries` does not count explicit resume. Use the per-attempt `tools`, `repairs` and usage counters for investigation. The original `quality/v1` baseline has a different task set and must not be pooled with this one.

## Evaluation boundary

The harness accepts only `source: scripted` and `fixture: outcomes/v1`. Never combine these results with live evaluations. Any separately authorized live trial needs a separate report with fixture revision, model identifier and settings, budgets, environment and all attempts. Repeating fixed replies measures reproducibility, not the likelihood of success or cost for a live model. See [measured results](kanban.md#ot-core-05--task-success-repair-and-recovery-metrics).
