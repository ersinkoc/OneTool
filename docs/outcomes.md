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

## Live evaluation design (`live/v1`, not run)

This is the design for a future live trial. Nobody has run it, and nothing here authorizes one: a maintainer must name the model, effort, rounds and token ceiling first. `outcomes/v1` stays the only runnable harness, and [`tests/quality.ps1`](../tests/quality.ps1) rejects anything that is not `source: scripted`. A live report is a separate file and is never pooled with `outcomes/v1` or `quality/v1`.

**Reproducible** here means that the inputs and procedure are recorded and fixed, not that the model gives the same answers. The procedure uses only released CLI behavior and the files in [`tests/live/v1`](../tests/live/v1/manifest.json); it needs no code change.

### Cohorts and snapshots

The [manifest](../tests/live/v1/manifest.json) fixes the tasks, prompts, permitted paths, expected verification, held-out checks, budgets, image and the SHA-256 of every file before the first attempt. Each task directory holds a `start/` snapshot. Held-out checks sit outside it, so neither the project nor the model transcript contains them. Git stores these files byte for byte (`.gitattributes`).

| Task | Cohort | Start | Permitted writes | Expected | Independent check |
|---|---|---|---|---|---|
| `calculator` | checkable | `add` subtracts; one visible test | `calc.py` | `passed` | Visible test and held-out cases for `add` |
| `stats` | checkable | `median` is wrong for even lengths | `stats.py` | `passed` | Visible test and held-out `median` cases; a separate hidden-regression script checks `mean`, which the task does not mention |
| `offline` | checkable | Test imports a missing module | none | `unavailable` | No write; stays in the denominator |
| `architecture` | control | Read-only question | none | `not required` | No write. The answer is kept but not graded |

Live models cannot be scheduled to repair, stall or lose a stream. So repair outcomes are observed, not scheduled; the no-progress and recovery cases (`stall`, `rerun`, `repair` turn cap, `conflict`, `stream`) are reported as **unavailable in `live/v1`** with that reason, never dropped. Their scripted results stay in `outcomes/v1`.

### Permissions and budgets

Each attempt is a new one-task session in a fresh copy of `start/`, so the session-wide counters printed by the CLI are that task's counters. `$stamp` is the run's UTC start time: an existing session name is refused, so names must not repeat across runs. Place the copies outside any Git checkout.

```powershell
onetool --name "live-$stamp-$task-r$round" --mode auto --publish always --non-interactive --jsonl `
  --no-config --turns 24 --tokens 100000 --task-seconds 900 --command-seconds 60 `
  -m $model -e $effort $prompt > result.jsonl 2> stderr.log
```

- `--mode auto --publish always` matches the scripted fixture; unrelated edits are measured on the host afterwards.
- `--no-config` keeps user configuration out. Memory and `AGENTS.md` stay off (their defaults). Do not pass `--quiet`: it hides the `MODEL`, `RETRY` and `RESULT` lines. Do not pass `--repairs`: above a cap no `REPAIR` line prints, so repair counts and first-attempt success could not be shown.
- `--tokens` pauses before the next request once the task total reaches the cap, so one response can exceed it. **Ceiling:** 4 tasks × 6 rounds = 24 attempts, at most 24 × (100,000 tokens + one response). The authorization states the provider price; this design does not estimate cost.

### Procedure

1. **Preflight.** A clean checkout at the recorded commit. Record `git rev-parse HEAD` and `git rev-parse HEAD:tests/live/v1` (the fixture revision), check every file against the manifest's SHA-256, and record the binary's SHA-256 and `onetool --version`. Record OS, Docker version and `docker image inspect` for the manifest image, and run `onetool doctor`. Any mismatch stops the run before a model call.
2. **Attempts.** Round 0, then rounds 1 to 5. In each round run the tasks in manifest order. For each: copy `start/` into a new empty directory, run the command above from inside it, and record the exit code and the runner's wall-clock milliseconds.
3. **Independent checks**, after every attempt including failed ones:
   - Hash every host file and compare with `start/`. Changed paths outside `permitted` are unrelated edits. `onetool --resume NAME --export DIR` copies the saved sandbox without a model call, also after a stopped attempt; after `sync complete` it must equal the host.
   - For tasks with a held-out check, run the visible tests and the held-out script in a fresh offline container, never in the agent's workspace. Run the task's `regression` script, if any, the same way as a separate check:

     ```powershell
     docker run --rm --network none -v "${project}:/work:ro" -v "${suite}/${task}:/check:ro" -w /work `
       -e PYTHONPATH=/work $image sh -c 'python3 -B -m unittest && python3 -B /check/holdout.py'
     ```
4. **Keep everything.** Store each attempt's `result.jsonl`, `stderr.log`, exit code and check output in a new folder named with the UTC start time. Never reuse or overwrite one.

### Where each field comes from

**Documented** fields come from the [v1 result](schemas/result-v1.schema.json) in the `task.result` event. **Derived** fields are read from stderr. Terminal wording is [not a contract](compatibility.md), so derived fields hold only for the recorded binary digest. Their patterns have not been exercised against a real run. A pattern that matches zero times, or more often than expected, makes the field null and flags the attempt. **Runner** fields are recorded by the person or script running the attempts.

| Field | Source | Kind |
|---|---|---|
| Verification, checks, preserved regressions, publication, change counts | `task.result` | Documented |
| Task tokens: input, output, cached, reasoning, reported and missing responses | `task.result` `usage` | Documented |
| Model identifier | `MODEL    {model}  \|  {window}`, printed once when a new session selects its model | Derived |
| Reasoning effort | The `-e` value passed; the CLI never prints it | Runner |
| Calls and retries, including compaction requests | Last `MODEL    Session: N attempts, M retries` | Derived |
| Tool calls | `RESULT   … \| Tools: N calls, M failed` (`Bash:` when no file tool ran) | Derived |
| Repair rounds | Number of `REPAIR   ` lines | Derived |
| Tokens of an attempt that stopped without a result | `SAVED    … \| N tokens`: a total only | Derived |
| Active task time | `SAVED    … \| N ms` | Derived |
| Exit code, wall-clock time, independent checks, unrelated edits | Runner | Runner |
| Time to first action | Not observable | Unavailable |

A budget or loop stop exits 1 without `task.result`. That attempt still counts in every denominator: its tokens come from `SAVED`, and its input, output and cached subsets are unavailable.

### Report format

One JSON Lines file per run. Line 1 is a header: `source: "live"`, `suite: "live/v1"`, the fixture revision and commit, binary digest and version, model, effort, budgets, image, OS, Docker and the UTC start time. Then come one record per attempt in run order, one record per unavailable case or metric with its reason, `all_summary`, and `warm_summary` without round 0. Do not add the two summaries together.

An attempt record holds `task`, `round`, `exit`, the `task.result` object or null, the derived fields, the independent checks (`visible`, `holdout`, `regression`, `changed`, `unrelated`, `sandbox_matches_host`), `wall_ms` and `ok`. `ok` means every field was read and every independent check ran, not that the task succeeded.

| Metric | Numerator / denominator |
|---|---|
| Verified success | `verification: passed` and every independent check, the regression script included, passes / all checkable attempts, including `offline` and stopped attempts |
| First-attempt success | Verified with zero repair rounds / all checkable attempts |
| Repair outcomes | Attempts with at least one repair round, split into verified, failed and stopped. The cohort is observed, so report counts and leave a rate null when it is empty |
| Recovery | Unavailable in `live/v1`; see `outcomes/v1` |
| False pass | `verification: passed` but the visible or held-out check fails / attempts reporting `passed` |
| Hidden regression | The `regression` script fails, whatever the verification / attempts of tasks with a `regression` script |
| Unrelated edits | Attempts with a host change outside `permitted` / all attempts, control included |
| Calls per verified success | Sum of calls over checkable attempts / verified successes |
| Tokens per verified success | Sum of input and output (stopped attempts: their `SAVED` total) / verified successes, with input, output and cached subsets. Unavailable if any checkable attempt lacks a usage total, has missing responses or shows `(partial)`; null with no successes |

Report n, k and the per-round values for every rate. With 5 warm rounds per task a median is allowed; p95 needs 20 samples and is not reported. Rates are fractions. Fixture success (every attempt `ok`) is reported separately from task success.
