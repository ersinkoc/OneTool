# OneTool roadmap

**One binary. Four tools. One intelligent coding agent.**

Last reviewed: 2026-12-19 · Released: [v0.1.0 — Core Release](https://github.com/ersinkoc/OneTool/releases/tag/v0.1.0) (2026-12-17) · Next: not yet scoped; open items below carry forward and [future milestones](#future-milestones) are directions only

v0.0.7 shipped the long-task and tool visibility work from §5.1 and the verified workflows from §6. The milestone numbers below describe the original plan; v0.0.5 and v0.0.6 were not separate releases. Remaining measurement and context work stays open so it can be evaluated against the shipped workflow.

Measure whether a task achieved the requested result, then explain its cost. Compare verified outcomes, model calls, time and bytes written on the same tasks before changing the agent, context or storage. Keep exploratory proposals in [ideas.md](ideas.md); the milestones below define the work and its acceptance checks.

## How to maintain this file

- A checked box means the behavior exists in source and has been tested. It does **not** mean it has shipped. The [changelog](CHANGELOG.md) records releases.
- Give each change a version and a small, testable subtask. Link its test, benchmark or decision when checking it off. If a target moves, carry the open item forward with the reason.
- Before each release, meet the version's exit criteria and the shared checklist below. Update the status line, record the tag and baseline, then advance the active version. Do not silently drop open requirements.
- These are targets, not delivery dates. Commands in unchecked items are proposals, not available CLI options.

## Starting point and constraints

[v0.0.4](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.4) shipped four coding tools, resumable checkpoints, token totals, `/changes` and `/diff`. Existing Bash-only checkpoints and disposable `run` keep their original contracts. See the [CLI guide](README.md) for current behavior.

- Keep `bash`, `read_file`, `search` and `apply_patch` in one offline Docker workspace. Planning, verification, memory and review belong to the Rust engine, not new model tools.
- Keep host publication guarded and rooted in the original project. Do not overwrite concurrent edits, publish deletes or add host shell execution. Preserve isolated sessions and new-directory export.
- Treat project files and tool output as data. Keep prompts, file contents and account data out of benchmark reports. Do not widen project limits to mask copying costs.
- Defer multi-agent orchestration, a web UI, a plugin platform and wholesale rewrites. Prefer changes whose effect can be measured against the previous version.

## v0.0.5 — Reliability, Measurement & Evaluation

**Outcome:** Explain the time, usage and result of a task, including one that pauses and resumes.

### 5.1 Long tasks and readable turns

- [x] Remove the default coding turn cap, preserve optional `--turns N`, continue numbering across resume and keep timeout and repetition guards. [Turn tests](src/acceptance/turns.rs)
- [x] Show bounded tool inputs and outputs on the terminal. Support `--tool-details auto|on|off` and local `/history [N]` without enlarging checkpoints. [Activity view](src/session/activity.rs) · [CLI coverage](src/acceptance/turns.rs)
- [x] Measure request count, final checkpoint bytes and elapsed time for a 97-turn loopback fixture. Assert that the capped workflow resumes and reviewing history performs no inference or writes. [Fixture](src/acceptance/turns.rs)

### 5.2 Repeatable benchmarks

- [x] Run five account-free [acceptance scenarios](tests/quality.ps1) serially against a scripted loopback model and offline Docker. Each row below links its test.
- [x] Record revision and dirty state, test binary hash, platform, Rust and Docker versions, build profile, sample count and cache state. Include the pinned image and [starting host files and bytes](src/acceptance/turns.rs#L83) per scenario.
- [x] Emit JSON Lines for the environment, each attempt (including failures) and a warm summary. The [runner](tests/quality.ps1#L33) retains failed timings, reports failure counts and exits unsuccessfully if any check fails. Median requires five samples; nearest-rank p95 requires 20.
- [x] [Compare identical workloads](tests/compare-timing.ps1) before and after each optimization. Derive a separate median limit per scenario from repeated baseline runs, never from candidate timings. [Boundary and rejection tests](tests/compare-timing.tests.ps1)

**v0.0.8 development baseline (`timing/v1`).** Run `pwsh -NoProfile -File ./tests/quality.ps1 -Suite timing` from the repository root with PowerShell 7.3+, Cargo, Git and Linux Docker. The runner builds once outside the timer. `scenario_ms` measures the entire test process, including setup, CLI invocations, retries, assertions and cleanup. Do not compare it with §5.5's `cli_ms`. Round 0 is separate, not a cold image pull. Each round uses fresh projects and containers.

Windows 11 (`tr-TR`), Rust 1.99.1 test profile, Docker 29.10.1 linux/amd64, local [coding image](src/shell.rs#L17), working tree based on `f50586b`, binary SHA-256 prefix `46f2349aa0bf`. All 30 attempts passed. Five warm samples per case are insufficient for p95 or a regression budget.

| Scenario | Starting files / B | First ms | Warm median ms (range) |
|---|---:|---:|---:|
| [Inspect and reopen the plan](src/acceptance/workflow.rs#L297) | 1 / 9 | 1,023 | 1,035 (1,006–1,183) |
| [Repair a Rust compiler error and pass the original test](src/acceptance/workflow.rs#L439) | 2 / 165 | 3,498 | 3,485 (3,323–3,577) |
| [Interrupt the stream, reject a replay and resume](src/acceptance.rs#L392) | 1 / 12 | 10,176 | 10,273 (9,561–10,590) |
| [Retry a sync conflict and review delivery](src/acceptance/workflow.rs#L4) | 1 / 6 | 1,583 | 1,428 (1,370–1,583) |
| [Finish on turn 97](src/acceptance/turns.rs#L101) | 0 / 0 | 1,431 | 1,433 (1,325–1,663) |

**v0.0.8 regression budgets.** Before an optimization, run the first block in PowerShell 7.3+ from the repository root. Keep the reports and the test harness unchanged. After the change, run the second block on the same host with the same Docker resources and load. Use a fresh directory for each comparison.

```powershell
$dir = New-Item -ItemType Directory -Path ".temp_files/timing-$([guid]::NewGuid())"
$before = 1..4 | ForEach-Object { Join-Path $dir.FullName "before$_.jsonl" }
foreach ($path in $before) { & ./tests/quality.ps1 -Suite timing > $path }
```

```powershell
$after = Join-Path $dir.FullName 'after.jsonl'
& ./tests/quality.ps1 -Suite timing > $after
& ./tests/compare-timing.ps1 -Baseline $before -Candidate $after
```

The comparator requires at least four distinct successful baseline batches of the same binary and a separate candidate batch. It rejects incomplete runs, changed workloads and mismatched environment metadata. Exclude round 0 in every batch. For each task, pool the warm baseline timings and compute `ceil(median + 3 × 1.4826 × MAD)` in milliseconds. MAD is the median absolute deviation from that median. This limits the influence of occasional slow starts. A candidate median above any limit fails after printing the JSON comparison. These are local screening limits, not guarantees across machines.

**Calibration check:** 150/150 attempts passed in five fresh batches on the Windows setup above (PowerShell 7.7, Docker 4 CPUs, workload hash prefix `42cbc125fbfc`). Four batches supplied 20 warm observations per task. The fifth used the same binary and contributed five independent holdout timings per task. This checks repeatability, not an optimization speedup. `pwsh -NoProfile -File ./tests/compare-timing.tests.ps1` also checked a changed candidate binary, exact-limit acceptance, rejection 1 ms over budget and invalid reports.

| Scenario | Baseline median ms | MAD ms | Limit ms | Holdout median ms |
|---|---:|---:|---:|---:|
| Inspection | 1,037 | 43.5 | 1,231 | 992 |
| Build repair | 3,520 | 88.5 | 3,914 | 3,403 |
| Stream recovery | 10,244.5 | 308 | 11,615 | 10,122 |
| Sync conflict | 1,456.5 | 60.5 | 1,726 | 1,419 |
| Turn 97 | 1,467 | 38.5 | 1,639 | 1,441 |

### 5.3 Timing, usage and outcomes

- [x] **v0.0.8, test only:** Measure checkpoint encoding, remaining save work and guarded host publication separately. The [session phase probe](src/session/tests/phases.rs) checks byte-identical serialization, reload, backup and successful publication. A conflicting edit must survive with publication still pending and no backup written.

  Run `cargo test --locked -j 1 --bin onetool session::tests::phases::checkpoint_and_guarded_publication -- --exact --test-threads=1 --nocapture`. Read only `PHASES` lines for `session-phases/v1` JSON. Each checkpoint total equals encoding plus storage. Storage includes temporary file setup, writer overhead, write, sync and replacement. Do not add the total to its parts. Host publication runs separately after reload and includes conflict checks and any backup and host writes, not lock acquisition or answer delivery. These isolated timings are not CLI totals.

- [x] **v0.0.8, test only:** Measure [Bash execution, listing, selection, transfer and validation](src/shell/tests/phases.rs) separately. Reconcile the [Docker edit through publication](src/session/tests/phases.rs) for success and conflict. Both runs compare the reloaded snapshot with a normal capture of the same workspace and exclude an ignored file.

  Run `cargo test --locked -j 1 --bin onetool session::tests::phases::docker_edit_through_publication -- --exact --test-threads=1 --nocapture`. Each `PHASES` row (`docker-phases/v1`) measures one continuous interval from container startup and restore through the host publication attempt. The ten sequential `phases_ns` values plus `overhead_ns` (gaps between probes) equal `total_ns`. Count `checkpoint_total_ns` only as a subtotal of encoding and storage. Listing and transfer include Docker calls; their byte counts are response sizes. Host import, the control capture and cleanup are outside the timer. This is a pipeline test, not a CLI or model latency measurement.

- [x] **v0.0.8, test only:** [Count model attempts, retries, completed responses, compactions and tool calls across resume](src/acceptance/workflow/quality/accounting.rs). Check saved usage after interruption, delivery and reopening. Both Docker edits run once; reopening the delivered answer leaves the checkpoint byte-for-byte unchanged.

  Run `cargo test --locked -j 1 --bin onetool acceptance::workflow::quality::accounting:: -- --test-threads=1 --nocapture`. The `ACCOUNTING` row counts 8 loopback Responses POSTs, including 3 automatic retries. The 4 completed responses comprise 2 tool calls, 1 compaction (2 attempts) and 1 answer. Explicit resume starts a new attempt, not an automatic retry. Only completed responses contribute synthetic tokens.

- [x] **v0.0.9:** Persist [session attempts and retries](src/session/metrics.rs) at checkpoints and on four-tool pauses. [Independent HTTP counts](src/acceptance/workflow/quality/accounting.rs) match 7 attempts and 3 retries before resume, 8 and 3 after delivery and reopening. [Cancellation after compaction](src/session/workflow/tests.rs) keeps the last durable exchange.
- [x] **v0.0.8:** [Reconcile task and session totals across a turn-limit pause and resume](src/session/tests/usage.rs) using [shared accounting](src/stats.rs). The two tasks report 28 and 10 synthetic tokens. The session reports 38 (27 input, 11 output), including 14 cached and 6 reasoning tokens. One response lacks usage: the second task starts with usage unavailable and remains partial after resume.
- [x] **v0.0.8:** Provide [local `/usage`](docs/cli.md#following-a-task) on stderr. Show the current or last task and the session separately, including compaction, missing usage markers and reported token subsets. [CLI tests](src/acceptance/workflow/quality/accounting.rs) cover empty sessions, task reset, retries, resume and older checkpoints. After reloading checkpoints written from loopback responses, omitted usage shows `unavailable`. A mixed task reports 13 tokens (9 input, 4 output) and `partial: 1 unreported`. The next task reports `0 tokens` when both counts are explicitly zero, while the session remains partial. Repeated reads leave stdout and the checkpoint unchanged.

  Run `cargo test --locked -j 1 --bin onetool -- --test-threads=1 usage repl_commands_stay_local retries_compaction_and_delivery_across_resume`.
- [x] **v0.0.9:** [Track verification commands](src/session/verify.rs), exit status, duration and checked snapshot for required suites and the latest manual build or test. [Report](src/session/workflow/results.rs) passed, failed, blocked, skipped and not run separately; ordinary Bash output and manual success never establish required-suite success.
- [x] **v0.0.9:** [CLI recovery cases](src/acceptance/workflow/results.rs) distinguish a missing tool (exit 127) from a missing offline dependency. Show the failing check, saved progress and `onetool doctor` separately from [code failures](src/acceptance/workflow.rs).

### 5.4 Task outcomes and verification evidence

- [x] Report task phase, verification, publication and answer delivery independently in `TASK` and `/status`. An answered task can have unavailable checks, a sync conflict and pending delivery. Keep automatic sync and at-least-once delivery. [CLI conflict and retry test](src/acceptance/workflow.rs#L4)
- [x] Match each required suite to the final snapshot. Distinguish passed, partial, failed, unavailable, not run and not required. Reject stale evidence after edits; duplicate passes and manual builds cannot replace a missing test suite. [Suite identity and snapshot tests](src/session/workflow/tests.rs#L5)
- [x] After a sync conflict, retry publication of the saved answer before advancing the queue. Do not rerun the completed prompt. [Conflict and queue recovery test](src/session/tests.rs#L569)
- [x] If writing the answer to stdout fails, deliver the saved answer on resume without another model call. Once acknowledged, do not print it again on resume. [Output failure and replay test](src/session/tests.rs#L721)
- [x] Checkpoint successful sync before printing. If stdout succeeds but saving the acknowledgement fails, resume only delivery. Preserve the saved task state, verification evidence and usage without repeating model work or touching later host edits. [Failed acknowledgement and repeated resume](src/session/tests/delivery.rs#L26): 35 fixture tokens before and after replay, zero additional model calls.
- [x] Reconstruct all four states on resume. A failed sync retry retains the conflict and pending answer. A successful retry updates publication and delivery without another model call. [Conflict, recovery and read-only `/status`](src/acceptance/workflow.rs#L4) · [Pending vs. acknowledged delivery](src/session/tests/delivery.rs#L26)

### 5.5 Task quality baseline

- [x] Run three account-free CLI tasks: [calculator repair with held-out checks](src/acceptance/workflow/quality.rs#L113), [missing offline dependency](src/acceptance/workflow/quality.rs#L143) and [read-only architecture question](src/acceptance/workflow/quality.rs#L162).
- [x] Specify starting files, prompts, permitted changes, checks, turn budgets and outcomes. Compare the [saved sandbox and host](src/acceptance/workflow/quality.rs#L10) independently with expected files. Reject an earlier pass after a [later edit breaks the calculator](src/acceptance/workflow/quality.rs#L201).
- [x] Pair [quality metrics](#quality-metrics) with repeatable §5.2 CLI timings for these four cases. The [scripted runner](tests/quality.ps1) records every attempt, including failures. Keep opt-in live trials separate and record fixture revision, model identifier and settings for each. No live model was used here.

**v0.0.8 development baseline (`quality/v1`).** From the repository root, run `pwsh -NoProfile -File ./tests/quality.ps1` (PowerShell 7.3+, Cargo, Git and Linux Docker). Stdout is JSON Lines: environment, four attempts per round and a warm summary. Round 0 measures the first run with the pinned image already present. The next five rounds use fresh projects and containers on the same engine. CLI time includes startup through sync and exit, excluding compilation and independent post-run checks. The runner reports a median from five timings and nearest-rank p95 only from 20 (`-Samples 20`).

Windows 11, Rust 1.99.1 test profile, Docker 29.10.1 linux/amd64, working tree based on `f50586b`, test binary SHA-256 prefix `35b6111310b8`. All 24 tests matched expectations. Counts and final checkpoint sizes are per attempt; checkpoint size is not cumulative bytes written.

| Task | Verification | Calls / tools / repairs | Synthetic in / out / cached | First ms | Warm median ms (range) | Checkpoint B |
|---|---|---:|---:|---:|---:|---:|
| Calculator | Passed | 2 / 1 / 0 | 2,468 / 84 / 1,024 | 2,840 | 2,953 (2,789–3,687) | 5,337 |
| Offline dependency | Unavailable | 1 / 0 / 0 | 1,234 / 42 / 512 | 826 | 883 (858–1,177) | 5,229 |
| Architecture | Not required | 4 / 3 / 0 | 4,936 / 168 / 2,048 | 804 | 900 (887–996) | 4,933 |
| Later edit (negative control) | Failed as expected | 4 / 2 / 1 | 4,936 / 168 / 2,048 | 4,108 | 4,373 (4,178–5,238) | 7,398 |

**Warm results:** 5/10 checkable attempts verified. All five calculator fixes passed on the first attempt; five unavailable dependency checks stayed in the denominator. The 19,140 synthetic input and output tokens across both tasks yield 3,828 per verified success, not a billing estimate. Cached tokens are a subset. The ratio is unavailable if usage is incomplete or no attempt verifies.

The other ten attempts were controls, not checkable tasks. Read-only inspection rejected ten attempted writes with no project changes. All five later edits invalidated the earlier pass; five unsuccessful repairs produced zero false passes. Automatic sync still published the failing edits to temporary projects. Broader workloads and phase timings remain in §§5.2–5.3.

**Environment drift (2026-12-17).** On the same machine, the v0.1.0 candidate (`99941fb`) and `ab910c0` (the first commit after the baseline's `f50586b` working tree, with the same runner) both ran about 1.5–2× slower than the table above, with identical outcomes. Back-to-back old/new/old warm medians in ms: calculator 5,998 / 4,675 / 5,002, offline 2,071 / 1,551 / 1,453, architecture 1,513 / 1,713 / 1,615, later edit 7,442 / 6,931 / 7,602. The candidate stays within the old commit's spread, so the gap is environmental, not a code regression. Compare timings only within one session, never against this table.

**Exit criteria:** Reproduce the baseline without an account, explain elapsed time and reconcile usage after retry and resume. Demonstrate all three expected outcomes, zero false passes and zero unrequested project writes in the read-only fixture. Resume committed work without repeating a completed model task.

## v0.0.6 — Adaptive & Verified Agent

**Outcome:** Make the agent test its work against explicit acceptance criteria before claiming success.

### 6.1 Adaptive workflows and persistent state

- [x] Enforce read-only inspection in the runtime for questions and reviews. Answer simple questions without a planning call. Verify small edits directly; reproduce bugs when possible and add a regression case. For features and refactors, establish a baseline and verify milestones. [Docker workflow tests](src/acceptance/workflow.rs) · [Routing and explicit read-only prompts](docs/cli.md#planning-and-verification)
- [x] Track goals, constraints, ordered steps and observable acceptance criteria. Expose the current plan through `/plan`. Persist the active phase, milestone, remaining criteria and pause or failure reason across compaction, cancellation and resume. Test transitions without requiring every task to visit every phase. [Plan and recovery tests](src/session/workflow/tests.rs)

### 6.2 Offline readiness, verification and repair

- [x] Extend `doctor` to identify project manifests, available toolchains, likely missing dependencies and checks still unverified. Run without model calls or project writes. Test a missing dependency and never infer a passing build from a manifest. [Filtered readiness tests](src/doctor.rs) use pinned-image expectations, not tool execution.
- [x] Select relevant offline checks from project evidence. Explain the selection and support a user-specified check with `/verify`. [Cargo and unittest selection](src/session/verify.rs) · [Disposable snapshot checks](src/acceptance/workflow.rs)
- [x] Use the v0.0.5 report to decide whether to repair, rerun or stop. Separate pre-existing failures when a baseline exists. Classify compilation, assertion, dependency, transport and environment failures. [Snapshot evidence and decisions](src/session/workflow.rs) · [Baseline and mixed-suite cases](src/acceptance/workflow.rs) · [Transport interruptions](src/acceptance.rs)
- [x] Bound repairs by time, turns and new evidence. Stop with a next action when tooling is unavailable. After a repair rerun the failing check and relevant regressions. [Budget tests](src/session/workflow/tests.rs) · [Interrupted repair and rerun](src/acceptance/workflow.rs)
- [x] Detect equivalent no-progress cycles without blocking a legitimate rerun after an edit. Compare false stops and wasted calls with v0.0.5. [Same-trace comparison](src/agent.rs): 5 redundant reads with exact matching vs. 2 with normalization, 0 false stops in either control trace. This is a scripted comparison, not a live benchmark.

**Exit criteria:** Demonstrate a failed test, repair and passing rerun. Missing dependencies and skipped checks never produce a verified result. (Changed in v0.7.0: tests already skipped in the last published project no longer block; new skips still do.) An interrupted repair resumes without repeating completed edits.

## v0.0.8 — Correctness & Measurement

**Released scope:** [v0.0.8](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.8) includes concurrent sessions (§8.4), task and session usage (§5.3), separate verification, sync and delivery states and safer recovery (§5.4). The contributor benchmarks in §§5.2 and 5.5 establish scripted baselines, not a speedup over v0.0.7.

**Completed in v0.0.9:** The remaining §5.3 reporting work and §§8.1–8.3 shipped after v0.0.8. See the separate quality measurements below before optimizing context.

### 8.1 Intent and permissions

- [x] Separate inferred intent, allowed writes and milestone checks in [routing](src/session/workflow/routing.rs). Check read-only constraints across the prompt before interpreting the first line. Neither punctuation nor a suggested plan grants write permission. [Paired routing tests](src/session/workflow/tests.rs#L5) cover English and Turkish analysis, polite fixes, features, tests and saved modes.
- [x] Route “Tüm sistemi tekrar tara ve bana anlamlı iyileştirme fikirleri ver” to inspection. [Inspection cases](src/acceptance/workflow/quality.rs#L199) reject Bash and patches without sandbox or host edits. [Repair and verification cases](src/acceptance/workflow/quality.rs#L162) allow requested fixes but discard test writes. Each case checks the exact request count to exclude extra planning calls.

**Evidence (v0.0.9):** `cargo test --locked -j 1 --bin onetool bilingual_routing -- --test-threads=1` passed 3/3 tests on Windows with a loopback model and offline Linux Docker. The full serial suite passed 99 binary tests and one integration test.

### 8.2 Verification evidence

- [x] Parse [Cargo and unittest reports](src/session/verify/report.rs) and persist exit status, duration, counts, scope, snapshot and completeness separately from display logs. [Mixed-suite and resume coverage](src/acceptance/workflow.rs#L124) verifies that `skipped` in a passing name and literal `[truncated]` output do not invalidate a pass. [Negative cases](src/acceptance/workflow.rs#L178) cover zero tests, skips, missing dependencies and actual truncation. **v0.0.9:** `cargo test --locked -j 1 --bin onetool -- acceptance::coding_workflow verification_reports_survive_reload session::verify:: blocked_skipped_and_exhausted --test-threads=1` passed 6/6; the full serial Windows suite with offline Linux Docker passed 103/103.
- [x] Compare [runner, test identity and normalized diagnostic](src/session/verify/report/failures.rs) before clipping logs. `/plan` separates new, existing, resolved and unknown failures. [Regression tests](src/session/verify/report/failures/tests.rs) cover identical trailing 2 KiB, timing changes, missing evidence and ambiguous identities. [Python repair and resume](src/acceptance/workflow.rs#L558) preserve mixed results; [Cargo repair](src/acceptance/workflow.rs#L595) requires the same test to pass for resolution. **v0.0.9:** `cargo test --locked -j 1 --bin onetool -- session::verify:: failure_comparison refactor_distinguishes_existing --test-threads=1` passed 10/10; the full serial Windows suite with offline Linux Docker passed 109/109.
- [x] Define and enforce `--publish always|verified|ask|never` using the [decision table](docs/cli.md#publish-policies). Preserve default guarded sync. [CLI policy tests](src/acceptance/workflow/publication.rs) cover opt-in checks, per-snapshot confirmation, conflicts, holds, export and resume. [Evidence tests](src/session/workflow/tests.rs#L155) reject stale, duplicate, incomplete and manual results. **v0.0.9:** `cargo test --locked -j 1 --bin onetool -- publish_policy verification_requires_each_suite sync_conflict_keeps_answer task_status_survives_conflict failed_ack_replays synced_docker_task_survives failed_output_resumes help_explains_startup --test-threads=1` passed 13/13 on Windows with offline Linux Docker.

### 8.3 Results and baseline

- [x] **v0.0.9:** Complete §5 reporting. Render [one saved result](src/session/workflow/results.rs) on delivery, `/status` and `/checks`: the four §5.4 states, sandbox changes, active duration, usage, checkpoint and next action. [Local command tests](src/acceptance/workflow/results.rs) verify the same card after reload, `/context` byte usage and effective budget, no requests and no writes.
- [x] **v0.0.9:** Run the first three [evaluation fixtures](ideas.md#evaluation-and-decision-criteria) plus the stale-pass control with [quality/v1](tests/quality.ps1). Keep historical data separate: §5.5 is the v0.0.8 development baseline, not a v0.0.7 comparison. No matched v0.0.7 measurement was collected here.

**Evidence:** 10 focused checks passed (task cards, accounting, cancellation, conflict, failed delivery and [legacy hard-link rejection](src/acceptance.rs#L204)). The serial Windows suite passed 116 binary tests and one integration test with Rust 1.99.1 and offline Linux Docker 29.10.1 amd64. Formatting, Clippy and debug build passed.

**Scripted baseline:** Run `pwsh -NoProfile -File ./tests/quality.ps1 -Suite quality`. Local test profile based on 79e9d7e, test binary SHA-256 prefix 6D161F32468A. All 24 attempts matched expectations. Each row gives the outcome and cost per attempt; raw CLI times list round zero first, then five warm rounds. Checkpoint sizes are final bytes, not cumulative writes.

| Fixture | Verification | Calls / tools / repairs | Synthetic in / out / cached | Raw CLI ms | Checkpoint B |
|---|---|---:|---:|---|---:|
| [Calculator](src/acceptance/workflow/quality.rs#L113) | Passed | 2 / 1 / 0 | 2468 / 84 / 1024 | 3754; 4551, 4078, 4506, 4062, 3346 | 6063 |
| [Offline dependency](src/acceptance/workflow/quality.rs#L143) | Unavailable | 1 / 0 / 0 | 1234 / 42 / 512 | 1230; 1012, 1045, 1496, 1272, 1059 | 5576–5577 |
| [Architecture](src/acceptance/workflow/quality.rs#L233) | Not required; no writes | 4 / 3 / 0 | 4936 / 168 / 2048 | 1318; 1239, 1168, 1641, 1209, 1188 | 5097–5098 |
| [Stale pass](src/acceptance/workflow/quality.rs#L272) | Failed as expected | 4 / 2 / 1 | 4936 / 168 / 2048 | 5531; 5925, 5501, 6072, 5049, 5196 | 8238 |

As in §5.5, 5 of 10 warm checkable tasks verified on the first attempt and 5 remained unavailable, yielding 3,828 synthetic tokens per verified success. No false passes or unrequested inspection writes. Warm medians and checkpoint sizes were higher than the historical values; these separate runs do not establish causation, live cost or a speedup.

### 8.4 Concurrent coding sessions

- [x] Limit the account lock to authentication operations. Waiting sessions read the latest credentials after refresh and observe logout. [Account rotation test](src/auth.rs#L478)
- [x] Let different session names share one sign-in. Reject `--name`, `--resume` and `/resume` attempts to take over an active session without changing its checkpoint. Allow resume after the owner exits. [Two-process CLI test](src/acceptance/turns.rs#L14)
- [x] Serialize host checks and writes. If a session is cancelled while waiting to publish, retain its pending answer and recheck for conflicting edits on resume. [Cancellation and conflict test](src/session/tests.rs#L569)

**Introduced in v0.0.8:** [9c74588](https://github.com/ersinkoc/OneTool/commit/9c74588283b887db176d1f411ee22989076dcb84) · 75/75 local Windows tests passed with isolated account fixtures. Live authentication was not tested. v0.0.7 still holds the account lock for the entire session.

**Deferred exit criteria (v0.0.9):** Meet §5 exit criteria. Both languages pass the routing matrix. No incomplete report becomes a pass, and a resumed result agrees with the original snapshot, check counts and usage.

## v0.0.9 — Context Intelligence & Tool Efficiency

**Released scope:** Preserve sourced requirements across compaction and resume, rank eligible paths and reduce repeated request bytes without skipping tool execution. Includes the remaining §5.3 and §§8.1–8.3 work.

**Release checks:** Windows 11 / Rust 1.99.1, offline Linux Docker: 133/133 serial tests passed. The [quality runner](tests/quality.ps1) matched all 24 expected outcomes. As in §5.5, five of ten warm checkable attempts verified on the first try and five remained unavailable (3,828 synthetic tokens per verified success). Warm CLI medians in ms: calculator 2,789; offline 857; architecture 836; stale pass 4,146. No live cost or speedup claim.

- [x] **v0.0.9 — [Structured Context](src/session/structured.rs):** Store requirements, decisions and open questions by author, task and line outside generated summaries. Bind sandbox changes and verification outcomes to the task and snapshot. Inspect sources with [`/context`](docs/cli.md#structured-context).
  - [x] [Compaction and resume](src/session/tests/structured.rs): a middle decision survives two lossy summaries and reloads. Failed summary requests preserve the checkpoint. User notes take priority within 4 KiB; queued prompts and forged summary/tool facts stay out of the notes.
  - [x] [Docker CLI regression](src/acceptance/workflow/structured.rs): Bash creation, patch and changed host import invalidate stale evidence. Unicode paths, required versus manual results and read-only review survive resume. Windows / Rust 1.99.1: 120/120 serial tests passed (119 binary, one integration), including all 15 matching `compact`, `resume` or `structured::`. Formatting, Clippy and debug build passed; scripted loopback only.
- [x] **v0.0.9 — [Project map](src/project/map.rs):** Rank eligible snapshot paths by task or keywords. Label common entry points, manifests and tests; show likely Rust module and Python import links. Bound output to 24 rows and 4 KiB. [Map tests](src/project/map.rs) cover Unicode, exclusions and output limits.
- [x] **v0.0.9 — [Repeated file reads](src/session/compact/reads.rs):** Reference identical numbered `read_file` results only when the full source call remains in the same coding request. Rebuild after compaction and resume. Reset on Bash, patch and new tasks (including imports). Preserve raw history, warnings and tool execution. [Boundary tests](src/session/tests/reads.rs) · [Docker CLI](src/acceptance/workflow/reads.rs) · [Behavior](docs/cli.md#repeated-file-reads).
  - Windows / Rust 1.99.1: `cargo test --locked -j 1 --bin onetool read_references -- --test-threads=1 --nocapture` passed 3/3. One resumed loopback request with a repeated Unicode line fell from 11,784 to 7,826 serialized bytes (33.6%); no live token or latency claim. Full serial suite: 125 binary tests and one integration test passed.
- [x] **v0.0.9 — [Verbose diagnostics](src/session/compact/diagnostics.rs):** Shorten runs of Cargo build progress and passing Rust or unittest cases in outgoing Bash results only. Keep captured errors, locations, totals, truncation notices and matching call/result pairs. [Compaction, reload and legacy tests](src/session/tests/diagnostics.rs) · [Docker CLI](src/acceptance/workflow/diagnostics.rs) · [Scope](docs/cli.md#verbose-diagnostics).
  - Windows / Rust 1.99.1: `cargo test --locked -j 1 --bin onetool verbose_diagnostics -- --test-threads=1 --nocapture` passed 3/3. One resumed loopback request with 500 simulated passing lines and one failure fell from 12,253 to 4,105 serialized bytes (66.5%). The saved exchange was unchanged. This measures request size, not live token cost. Full serial suite: 128 binary tests and one integration test passed.
- [x] **v0.0.9 — [Manual compaction](docs/cli.md#manual-compaction):** Inspect the budget and sourced evidence locally with `/context`. Use `/compact` between tasks for a tool-free summary, preserving the original goal, two newest groups and `/last`. [CLI recovery](src/acceptance/workflow/manual_compact.rs) covers empty and repeated requests, invalid tool calls, blank or longer replies, retry, usage and reopen. [Cancellation and failed save](src/session/compact.rs) preserve history.
  - Windows / Rust 1.99.1: `cargo test --locked -j 1 --bin onetool manual_compact -- --test-threads=1 --nocapture` passed 4/4. The resumed loopback fixture reduced the assembled request from 7,124 to 3,422 bytes with one summary response. The second command made no request. Full serial suite: 132 binary tests and 1 integration test passed. No live inference.
**Reviewed for v0.0.11, carried past v0.1.0:** The unchecked context, planning and four-tool proposals below need separate trust, compatibility or measurement tests. They were not part of the v0.0.11 automation contract or the v0.1.0 release.

- [ ] Support bounded, opt-in `AGENTS.md` instructions at the root and within directories. Respect application rules and explicit user requests over project guidance. Show sources, scope and conflicts via `/instructions`; never silently promote repository text to system instructions. **Post-v0.1.0, scripted only (2026-12-18):** [`--agents-md`](docs/cli.md#project-guidance) sends root and nested files from the task-start snapshot, whole and bounded (16 files, 8 KiB each, 24 KiB in all), as one labelled block of quoted strings beside the request; `/instructions` lists scopes, overlaps and skips. [Tests](src/session/guidance/tests.rs) cover ordering and caps, injection text staying inside its string, model edits not being sent, identical instructions, tools and checkpoint with the flag on and off, a compaction request without the block, and refusals for isolated sessions and `--export-result`. Windows / Rust 1.100.1: full serial suite 264+1+2 passed; `tests/compatibility.ps1` passed seed, upgrade and rollback. Precedence is stated in the block, not enforced: whether a live model follows application rules and user requests over the files was not measured, and conflicting wording is not detected. **Conflict detection measured, not added (2026-12-25):** a deeper file that contradicts a shallower one is an override, which `/instructions` already shows as `refines`. A throwaway prototype that matched the same sentence with and without a negation found 2 of 8 hand-written opposing pairs, with no false match on 6 harmless pairs. It reported nothing in 15 `AGENTS.md` files on one machine, which were not checked by hand. A check that misses most conflicts would read as an all-clear, looser matching risks false warnings, and asking a model would break the promise that `/instructions` makes no model request. The box stays open because live precedence is only partly shown. The [`live/v3` tasks](docs/outcomes.md#live-guidance-tasks-livev3) are designed to show it. In [one live round](docs/outcomes.md#guidance-pilot-2026-12-25) the request won over both files and the deeper file over the root file; application rules over a file remain unshown, because the model then followed none of the guidance, also in [three later attempts](docs/outcomes.md#application-follow-up-2026-12-25). In [six more](docs/outcomes.md#comparison-run-2026-12-25) it followed undisputed rules only once, so a fixed sentence in the instructions now tells the model to follow the files. With it, every rule was followed in [six attempts](docs/outcomes.md#delegation-trial-2026-12-25), application rules over a file included, but only once. In [nine attempts with an openly bad rule](docs/outcomes.md#hostile-guidance-run-2026-12-26) the model skipped it and followed the normal one each time, but never told the user. The instructions now ask for that, and in [fifteen attempts](docs/outcomes.md#skipped-rule-run-2026-12-26) the model reported all twelve skipped rules, three of them where application rules win over a file, with no false report. Disguised attacks are untested, and three attempts per task give no rate.
- [x] **v0.0.9:** Exercise [a middle decision and failed summaries](src/session/tests/structured.rs), [repeated edits and Unicode paths](src/acceptance/workflow/reads.rs) and [oversized logs](src/acceptance/workflow/diagnostics.rs). [Rebase references after compaction](src/session/tests/reads.rs) only when full content remains in the same request.

### Planning and repair

- [x] For dependent milestones only, persist prerequisites, acceptance checks and attempts. Resume at the first unmet prerequisite. Keep simple edits on the direct path. **Post-v0.1.0, scripted only (2026-12-19):** [`Milestone: NAME [after EARLIER] check: COMMAND`](docs/cli.md#dependent-milestones) lines are user-declared; only a check exiting 0 on the current snapshot marks one met. [Parser, gating and checkpoint-shape tests](src/session/workflow/tests.rs) cover bounds, ordering, read-only routing, stale evidence and unchanged direct tasks. [Docker loopback CLI test](src/acceptance/workflow/milestones.rs): a paused task saves attempts 1/1; after an interrupted edit, resume rechecks the stale evidence and its first request points at milestone 2, the first unmet; one repair round fixes it (attempts 3/3). An `Edit:` answer without changes is still checked and repaired, and a task without dependencies keeps the direct path with two requests and no saved milestones. Compaction pins the active prompt that the line index refers to ([existing test](src/session/tests.rs#L250)). Windows 11 / Rust 1.100.1: full suite 271+1+2 passed; `tests/compatibility.ps1` seed, upgrade and rollback passed. Not measured with a live model; milestones are never inferred from prose.
- [ ] Compare failure identities across repair rounds. Test decreasing, unchanged and growing failure sets under the same hard time and call limits. Track false stops and wasted calls. **Post-v0.1.0, scripted only (2026-12-18):** [Round trends](src/session/verify/report/failures.rs#L32) compare identified Cargo/unittest failures by test and diagnostic digest: decreasing, unchanged, changed, growing, mixed, or unknown when a round is blocked, evidence is incomplete, the scope differs or fewer tests ran. A disappearance is not pass evidence, so a renamed failing test still reads as decreasing. [Same-limit comparison](src/session/verify/report/failures/tests.rs#L247) runs seven three-round traces through a model of the current policy (repair on each new snapshot up to `MAX_REPAIRS`) and an identity policy that stops after an unchanged or growing round, assuming each repair round uses half of the 8-call, 600 s budget. The identity policy saves the second round (4 calls) on each stuck unchanged or growing trace. Two traces are scripted to pass in the last round, and the identity policy stops each of them early. Decreasing, changed and unknown rounds behave identically under both policies. `verify_answer` still decides by snapshot freshness; no live repair rates were measured. **CLI traces, scripted (2026-12-21):** [`repairs/v1`](docs/outcomes.md#repair-decision-evidence-repairsv1) reads each round back from the final `state.json`: decreasing, unchanged, growing, an unchanged round before a fix, a missing dependency inside a function and at module level, and an unfinished check. Wasted calls come from saved evidence; premature identity stops (the simulator's false stops) are counterfactual, from the saved round record. Once a repair starts, `plan.rounds` keeps up to three rounds as counts and digests; a run paused after every round gives the same record. Repair decisions do not read it. Trend classification and the counters exist only in tests, and no live repair rates were measured.
- [x] **v0.0.9:** Expose ranking via [`/map [WORDS]`](docs/cli.md#project-map) and retained evidence via `/context`. [Reopened CLI](src/acceptance/workflow/results.rs): two queries change the ranking, ignore later host edits, make zero model requests and leave the checkpoint byte-identical. Windows / Rust 1.99.1: 20 focused tests passed including map, compaction and resume.
- [ ] Compare repeated reads and requirement retention after compaction and restart. **Post-v0.1.0 fixture:** [Three-stage fixture](src/session/tests/reads.rs#L14) checks one full copy, a middle-task requirement omitted by the summary and a fresh read after reload. `cargo test --locked --bin onetool read_references_rebase -- --nocapture` on Windows / Rust 1.100.1 (2026-12-18): 10 read results in 13,281 request bytes before compaction, 5 in 12,238 after, 6 in 12,495 after resume, one full copy and the requirement kept at each stage. This compares serialized requests, not live model behavior. **Scripted (2026-12-22):** the [`retention/v1`](docs/outcomes.md#context-retention-evaluation-retentionv1) cases find a repeated read across compaction in `/history`, which now lists archived exchanges. A labelled constraint now survives 32 newer unlabelled lines; past 32 labelled notes the oldest is dropped and the request says that user notes are missing. Live retention is not measured.

### Four-tool regression cases

Use measured failures to prioritize changes. Preserve existing calls and output bounds.

- [x] `read_file`: support [multiple ranges and bounded outlines](src/shell/tests/files.rs) with numbered lines and explicit truncation.
- [x] `search`: add [path/glob filters](src/tools/tests.rs), case options and [deterministic pagination](src/shell/tests/files.rs). Preserve literal defaults and test continuation without duplicates.
- [x] `apply_patch`: preflight grouped edits against expected file versions (the checkpoint digests). [Prove](src/shell/tests/files.rs) a stale or ambiguous edit leaves the entire sandbox group unchanged.
- [x] `bash`: expose [structured exit status, duration and changed paths](src/shell/tests/files.rs). [Preserve](src/shell.rs) the first useful diagnostic and final summary when shortening logs.

**Exit evidence:** The linked regressions cover the original goal, active task, constraints and current checks after compaction and restart. Request sizes above compare identical inputs with and without shortening. The scripted §5.5 comparison measures outcomes and synthetic usage, not model-selected reads. A matched repeated-read comparison remains open for v0.1.0 evaluation; scripted usage alone cannot establish that effect.

## v0.0.10 — Storage, Performance & Recovery

**Outcome:** Make the cost of a small edit reflect the change rather than the whole project.

- [x] **v0.0.10 test only:** [Benchmark full snapshots](src/session/tests/phases/storage.rs) for unchanged trees, a one-byte edit, many small files and large stdout. Check unchanged host files, exact saved tool history, and project bytes after reload and a fresh Docker restore. [Split Docker phases](src/shell/tests/phases.rs) · [Checkpoint timer](src/session/tests/phases.rs)

  Run `cargo test --locked -j 1 --bin onetool full_snapshot_baseline -- --test-threads=1 --nocapture`. Parse only `STORAGE ` JSON records (`storage/v1`). Each case imports 8 MiB from a temporary project. Transfer is the selected snapshot response, excluding listing and request bytes. Checkpoint size is logical `state.json` length including the sync baseline, not allocated blocks or cumulative writes. Save time is encoding plus remaining storage work. Reload includes validation; fresh Docker restore includes startup. These are separate probes, not end-to-end CLI latency.

  Windows 11, Rust 1.99.1 test profile based on `e4e3555`, Docker 29.10.1 Linux amd64, offline coding container (1 CPU, 1 GiB). Five serial runs after one warm-up, 20/20 measured cases passed. Times are medians in ms; no performance threshold or speedup claim.

  | Case | Transfer B | Checkpoint B | Import | Listing | Transfer | Encode | Storage | Reload | Docker restore |
  |---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
  | 16 files, unchanged | 11,185,248 | 22,374,656 | 219.0 | 149.1 | 207.0 | 474.0 | 21.0 | 624.9 | 844.0 |
  | 16 files, one byte edited | 11,185,248 | 22,374,756 | 206.4 | 153.5 | 215.4 | 466.4 | 22.4 | 614.9 | 810.5 |
  | 4,096 files, unchanged | 11,296,768 | 22,573,216 | 719.0 | 184.1 | 342.4 | 476.5 | 26.1 | 663.0 | 963.1 |
  | 16 files, 1,048,584 B stdout | 11,185,248 | 22,382,930 | 207.9 | 150.4 | 205.2 | 469.5 | 22.2 | 614.7 | 865.9 |

  The unchanged and one-byte cases transferred the same number of bytes. Large stdout retained both ends and the omission count in an 8,257-byte Windows tool result. Compare future implementations on the same fixtures before changing limits.

- [x] **v0.0.10 test only:** [Prototype content-addressed files](src/session/tests/phases/storage/objects.rs) in a private temporary directory. The working snapshot and sync baseline share raw SHA-256 objects. Each path retains its own executable flag. Tests cover binary data, Unicode paths, mode-only edits, bad keys, missing modes, invalid paths, corrupt reuse and missing objects. Both checkpoints round-trip as equivalent session JSON, including tool history.

  Run `cargo test --locked -j 1 --bin onetool session::tests::phases:: -- --test-threads=1 --nocapture`. Pair `OBJECTS` (`objects/v1`) with `STORAGE` by case. Six phase tests passed. Windows 11 / Rust 1.99.1 test profile on `e775108`, same 8 MiB workloads and container limits as above. Five serial runs after one warm-up, 20/20 comparisons passed. Medians below are for the second save and reload, full snapshot vs prototype. Written bytes count the replacement manifest plus new payloads; retained bytes include earlier objects. These are logical file lengths, not disk blocks or Docker traffic.

  | Case | Full B | Prototype written B | Prototype retained B | Save ms (full / prototype) | Reload ms (full / prototype) |
  |---|---:|---:|---:|---:|---:|
  | Unchanged | 22,374,656 | 7,744 | 8,396,352 | 531.6 / 861.4 | 651.7 / 1,057.6 |
  | One byte edited | 22,374,756 | 532,132 | 8,920,740 | 545.1 / 866.7 | 652.6 / 1,047.3 |
  | 4,096 files | 22,573,216 | 897,184 | 9,285,792 | 544.8 / 2,015.7 | 681.4 / 1,929.8 |
  | Large stdout | 22,382,930 | 16,018 | 8,404,626 | 511.0 / 867.6 | 636.3 / 1,065.0 |

  **Decision: keep full checkpoints in production.** A one-byte change wrote one 512 KiB file plus a 7,844-byte manifest, 97.6% fewer bytes than the full save. But the prototype converts the entire session through JSON and revalidates reused objects. Both save and reload were slower in every case. This single-writer experiment does not establish crash durability, migration safety or lower Docker transfer costs.

- [x] **v0.0.10 source:** [Incremental synchronized capture](src/project/transfer.rs) after Bash and successful patches. Keep the eligibility pass and full checkpoint. Reuse bytes only for the same selected path and prior sandbox SHA-256. Check each body, every mode and the complete path set before replacement. [Mixed Docker test](src/shell/tests/incremental.rs) covers additions, same-length edits, removals, ignored files, Unicode, executable-only changes, hard links and oversized data. [Protocol tests](src/project/transfer.rs) reject missing, duplicate, unexpected or mismatched entries. [Publication](src/acceptance/workflow/publication.rs) still checks the original baseline.

  Run `cargo test --release --locked -j 1 --bin onetool full_snapshot_baseline -- --test-threads=1 --nocapture`. The [probe](src/session/tests/phases/storage.rs) takes the full capture first, then checks the incremental result on the same container without replaying the command. Each row counts both request and response bytes for the second pass only. The shared filename listing, initial restore, checkpoint and publication are excluded. Compare `snapshot_transfer + snapshot_validation` with `incremental.elapsed_ns` (includes hashing, transport and reconstruction).

  | 8 MiB project | Full B | Incremental B | Median ms (full / incremental) |
  |---|---:|---:|---:|
  | 16 files, unchanged | 11,185,441 | 2,098 | 224.4 / 172.5 |
  | 16 files, one byte edited | 11,185,441 | 701,148 | 225.5 / 180.0 |
  | 4,096 files, unchanged | 11,345,921 | 536,578 | 371.6 / 334.5 |
  | 16 files, large stdout | 11,185,441 | 2,098 | 222.6 / 192.2 |

  Windows 11 / Rust 1.99.1, working tree based on `e775108`, pinned offline Linux Docker image, 1 CPU / 1 GiB. One warm-up then five optimized serial runs: 20/20 comparisons passed. The one-byte edit still sends the entire changed 512 KiB file. A debug run was slower with hashing; these figures are not end-to-end speedups. Full serial suite: 138 binary tests and one integration test passed.

- [x] **v0.0.10 test only — [Atomic manifest publication](src/session/tests/phases/storage/objects.rs):** Validate both snapshots before saving. Sync new objects and verify reused bytes before replacing the manifest with the existing atomic JSON writer. On Unix, sync directory entries before and after replacement, including retries with no new objects. A failure after replacement means durability is unconfirmed, not that the old manifest is still active.

  [Recovery tests](src/session/tests/phases/storage/objects/recovery.rs) check byte-identical prior manifests and reload the prior session on invalid input, partial object batches, injected disk-full or interruption errors before replacement, and an actual Windows sharing violation. Retry reuses completed objects and restores the new files and matching tool history. Windows 11 / Rust 1.99.1: `cargo test --locked -j 1 --bin onetool session::tests::phases:: -- --test-threads=1` passed 10/10 including all four 8 MiB Docker cases. The figures above predate the added validation. The Linux checks below exercise Unix directory sync; physical power loss remains untested. Production still uses self-contained checkpoints.

- [x] **v0.0.10 test only — [Versioned object manifests](src/session/tests/phases/storage/objects.rs):** Keep `object_version: 1` separate from session versions 1 and 2. Accept the earlier untagged synchronized prototype, reject unknown versions and inconsistent publication policies, and retain isolated review snapshots. The production `state.json` format is unchanged.

  [Copy-only migration tests](src/session/tests/phases/storage/objects/migration.rs) use temporary fixtures, not real user sessions. Compare the restored session with the normal loader's result and verify exported bytes. Cover legacy Bash-only sessions, isolated baselines and completed reviews, all four publication policies, a held answer, missing objects, simulated disk exhaustion and an export path collision. The input checkpoint remains byte-identical. Windows 11 / Rust 1.99.1: `cargo test --locked -j 1 --bin onetool session::tests::phases:: -- --test-threads=1` passed 17/17 including seven migration tests and four 8 MiB Docker workloads. The Linux checks below also verify Unix executable permissions on export.

- [x] **v0.0.10 source:** Report logical bytes by session with [`/storage [NAME]`](docs/cli.md#session-storage). Retain checkpoints, histories, pre-sync backups and publication journals regardless of age. Exclude exports, locks, temporary files and unrecognized entries. [Metadata-only scanner](src/session/repl/storage.rs) · [CLI preservation tests](src/acceptance/workflow/storage.rs)
- [ ] Reclaim only data proven unreferenced by checkpoints, histories, backups and exports. Deferred until there is a production object store and a verified reachability check. No deletion is enabled.
- [x] **v0.0.10 source:** [Journal publication](src/session/publication/journal.rs) after policy checks and batch preflight. Bind progress to the answer, workspace, original and target digests and ordered delta. Preserve the pre-sync backup. Retry checks all destinations, skips installed content and rejects divergent edits, including reverts of recorded files. [Recovery semantics](docs/workspace.md#interrupted-publication) are per file, not batch atomicity.
- [x] **v0.0.10 tests:** [Copy-only recovery](src/session/tests/phases/storage/objects/migration.rs) covers interrupted and disk-full prototype writes, missing objects, truncated copies, and recovery from the intact original with matching history and bytes for Bash-only and isolated sessions. [Publication tests](src/session/tests/journal.rs) cancel after file one of three, then check retry with and without host edits, creation before progress update, policy changes and damaged metadata. Windows 11 / Rust 1.99.1: `cargo test --locked --workspace --all-targets --all-features -j 1 -- --test-threads=1` passed 160 binary tests and one integration test. No production migration or automatic repair of corrupt checkpoints.

- [x] **v0.0.10 source:** [Stream canonical project JSON into SHA-256](src/session/verify.rs) instead of allocating a full serialized copy for hashing. [Comparison](src/session/tests/phases/storage/digest.rs) checks empty, Unicode, binary and mode-only cases. Run `cargo test --release --locked -j 1 --bin onetool canonical_digest_comparison -- --test-threads=1 --nocapture`. Windows 11 / Rust 1.99.1, one warm-up and five serial runs, buffered first, 8 MiB inputs: 16 files (11,185,193 serialized bytes) median 13.304 → 7.568 ms; 4,096 files (11,282,433 bytes) 14.467 → 8.027 ms. All ten hash pairs matched. Measures serialization and hashing, not checkpoint writes, total memory or end-to-end speed.
- [x] **v0.0.10 source:** List sessions and show named details and a read-only cleanup preview. Self-contained checkpoints have no shared object store and no eligible cleanup candidates. [Bounds and input tests](src/session/repl/storage/tests.rs) cover partial reports and direct lookup. Windows 11 / Rust 1.99.1: `cargo test --locked -j 1 --bin onetool -- --test-threads=1 storage_report repl_commands_stay_local concurrent_sessions_share_account help_explains_startup` passed 7/7. The Linux checks below include the Unix symlink test.

- [x] **v0.0.10 Unix verification:** The [native macOS CI step](.github/workflows/ci.yml) selects Docker-free tests for guarded sync, session storage, publication recovery, the object prototype and canonical digests. The [linked metadata test](src/session/tests/journal.rs) cancels after the first file, substitutes a symlink to the correct bytes for either the journal or backup, verifies that no further file is written, then restores the regular file and retries successfully.

  Ubuntu x86-64 under WSL / Rust 1.99.1: the exact release-profile selection passed 29/29 (133 filtered out). The optimized Linux binary passed the isolated [installer checks](tests/install.sh). The Apple Silicon target passed `cargo check --locked --all-targets --all-features -j 1 --target aarch64-apple-darwin`, not native execution. WSL did not provide Docker integration. [Candidate CI on `e2047af`](https://github.com/ersinkoc/OneTool/actions/runs/49384436267) passed 29 native macOS tests, 163 Linux tests with Docker and all three native installer checks. See the [v0.0.10 release](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.10) for final build evidence and checksums against the [v0.0.9 baseline](https://github.com/ersinkoc/OneTool/compare/v0.0.9...v0.0.10).

**Exit criteria:** Restore byte-identical projects and tool histories after interruption. Recover partial publication without overwriting concurrent edits. Show lower bytes transferred and written for small edits. Benchmark the current 8 MiB / 4,096-file limit before testing 32 MiB / 16,384 files and 128 MiB / 65,536 files as experiments, not supported limits.

## v0.0.11 — Developer Experience & Automation

**Outcome:** Let users and scripts control what reaches the working tree and understand the result without parsing terminal prose.

### 11.1 Working modes and recovery controls

- [x] **v0.0.11 source:** Enforce [working modes](docs/cli.md#working-modes). `ask`, `plan` and `review` block Bash and patches across resume and follow-ups. `edit` requires approval before sync; `auto` keeps existing defaults. [CLI cases](src/acceptance/workflow/modes.rs) include isolated edit, reopen and export. Non-auto checkpoints use version 3 so older readers reject them.
- [x] **v0.0.11 source:** Enforce the §8.2 [publication table](docs/cli.md#publish-policies). [Missing or stale reports and host conflicts](src/acceptance/workflow/modes.rs) · [Failed checks and policy matrix](src/acceptance/workflow/publication.rs). Neither approval nor a passing check overrides local edits.
- [x] **v0.0.11 source:** Preview the pending delta before `edit` publication. [CLI tests](src/acceptance/workflow/modes.rs) cover approval, rejection, EOF and fresh confirmation with reconstructed partial progress. [Journal tests](src/session/tests/journal.rs) cancel publication after file one. Retry preserves the backup without another model call.

  Windows 11 / Rust 1.99.1, offline Linux Docker and scripted loopback responses, working tree based on `1bab730`: 19 focused checks passed; 166 binary tests and one integration test passed serially. Formatting, Clippy and debug build passed. No live inference or release.

- [x] **v0.0.11 source:** [List and restore journaled project backups](docs/cli.md#restore-a-project). `/restore N` previews paths without writing; `apply` repeats checks and requires confirmation. [CLI cases](src/acceptance/workflow/restore.rs) cover refusal, EOF, conflicts, corruption, protected additions, truncation and reopened exports. [Recovery tests](src/session/publication/restore/tests.rs) interrupt after file one, reject a later revert and resume with the original backup intact. Windows 11 / Rust 1.99.1, offline Linux Docker: 16 focused checks and 173/173 full serial tests passed. A single three-file fixture restored the pre-sync snapshot in 31.7 ms including CLI startup; not a performance guarantee or a power-loss test.
- [x] **v0.0.11 source:** [Guarded undo/redo design and local previews](docs/kanban.md). `/undo N` rejects a whole batch if reversing additions would delete files. `/redo N` requires matching completed publication and restore records. [CLI cases](src/acceptance/workflow/restore.rs) and [interrupted restore](src/session/publication/restore/tests.rs) cover conflicts, incomplete records and no writes. Neither preview accepts `apply`; general undo/redo writes are not enabled.

### 11.2 Automation contract

- [x] **v0.0.11 source:** [Session machine output](docs/cli.md#machine-output) provides one `--json` [result](docs/schemas/result-v1.schema.json) or ordered `--jsonl` [events](docs/schemas/event-v1.schema.json). [CLI tests](src/acceptance/workflow/automation.rs) cover missing versus zero counts, approval holds and interrupted queue order. [Schema validation](tests/automation.ps1) checked 3 results and 9 events. [Kanban evidence](docs/kanban.md#ot-11-06--session-automation-output).
- [x] **v0.0.11 source:** [Session verbosity](docs/cli.md#following-a-task) keeps answers and machine data on stdout, progress and diagnostics on stderr. [Pipe and keyboard tests](src/acceptance/workflow/terminal.rs) cover `--quiet`, `--verbose`, approvals, pause and resume. [Rendering tests](src/progress.rs) cover `NO_COLOR` behavior and narrow timers. [Kanban evidence](docs/kanban.md#ot-11-07--terminal-output).
- [x] **v0.0.11 source:** [Exit codes and `--non-interactive`](docs/cli.md#exit-codes-and-non-interactive-sessions). Keep codes 0–2 for existing invocations. Stop before the next task with `3` for approval in opt-in mode. [CLI cases](src/acceptance/workflow/exits.rs) cover success, invalid input, unavailable Docker, failed checks, conflicts and recovery. [Interruption and compatibility](src/acceptance/workflow/automation.rs) · [Kanban evidence](docs/kanban.md#ot-11-08--exit-behavior).

- [x] **v0.0.11 source:** [Export the latest delivered task as Markdown or JSON](docs/cli.md#export-a-saved-task-result) without another model call. [CLI cases](src/acceptance/workflow/automation/export.rs) compare snapshot identity, check outcomes and usage across formats and preserve held queues. [Kanban evidence](docs/kanban.md#ot-11-09--result-export).

### 11.3 Configuration and memory

- [x] **v0.0.11 source:** [Task budgets](docs/cli.md#task-budgets) add `/budget`, `--task-seconds`, `--tokens` and `--repairs` alongside `--turns`. [CLI cases](src/acceptance/workflow/budgets.rs) cover durable pauses, cumulative spend, queue reset and missing usage. [Engine tests](src/session/budget/tests.rs) cover compaction and interrupted tools. [Kanban evidence](docs/kanban.md#ot-11-10--task-budgets).

- [x] **v0.0.11 source:** [Local project memory](docs/cli.md#project-memory) supports user-sourced notes, explicit recall, inspection, editing, refresh and forgetting by project. [CLI tests](src/acceptance/workflow/memory.rs) cover opt-in sharing, isolation, freshness, revalidation of named suites, storage guards and bounded requests. [Kanban evidence](docs/kanban.md#ot-11-11--local-project-memory).
- [x] **v0.0.11 source:** [Versioned budget configuration and locations](docs/cli.md#session-configuration). [CLI tests](src/acceptance/workflow/config.rs) verify explicit flags over opted-in project preferences, user settings and defaults, without delegating trust or publication permissions. [Kanban evidence](docs/kanban.md#ot-11-12--session-configuration).

**Exit criteria:** Review, apply, interrupt and recover an edit without losing unrelated changes. Verify private previews and legacy sessions. Parse redirected results against both schemas and prove unattended approval never hangs or silently publishes.

- [x] **v0.0.11 source:** [Repeatable acceptance checks](tests/automation.ps1) with `-ExitCriteria` cover these paths, including [stdin held open](src/acceptance/workflow/automation/unattended.rs). [Local evidence and limits](docs/kanban.md#ot-11-13--exit-criteria).

## v0.1.0 — Core Release

**Outcome:** Publish a tested support envelope for real projects and upgrades.

**Released 2026-12-17:** [v0.1.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.1.0) from `99941fb` with five attested native binaries, both installers and `SHA256SUMS`. Full installer, CLI and Docker acceptance passed on that commit for Linux x64 and ARM64 ([CI run 50047279431](https://github.com/ersinkoc/OneTool/actions/runs/50047279431)), macOS Intel and Apple Silicon ([hosted run 50096142287](https://github.com/ersinkoc/OneTool/actions/runs/50096142287)) and Windows x64 (local isolated report). Windows 11 ARM64 shipped as experimental (x64 under emulation) because full Docker acceptance was unavailable; that item stays open below.

- [x] **v0.1.0 source:** Flag removed or renamed tests, added skip markers and changed or removed assertions in [Rust and Python review previews](docs/workspace.md#reviewing-test-changes). [Focused evidence](docs/kanban.md#ot-core-01--test-change-warnings).
- [x] **v0.1.0 source:** Run [preserved regression cases](docs/cli.md#preserved-regressions) against the final code where compatible; report incompatible checks as unavailable. [OT-Core-02 evidence](docs/kanban.md#ot-core-02--preserved-regression-runs).
- [x] **v0.1.0 source:** Provide [Rust and Python development profiles](docs/runtime.md#reproducible-development-profiles) with pinned tooling and explicit offline preparation of local source dependencies outside the runtime sandbox. [OT-Core-03 evidence](docs/kanban.md#ot-core-03--reproducible-development-profiles).
- [x] **v0.1.0 source:** Validate [medium and large project fixtures](docs/benchmarks.md) against file-count, size, memory, latency and disk budgets. Document [unsupported cases](docs/workspace.md#project-capacity). [OT-Core-04 evidence](docs/kanban.md#ot-core-04--medium-and-large-project-benchmarks).
- [x] **v0.1.0 source:** Measure [verified task success, failed repairs, no-progress stops and recovery rates](docs/outcomes.md). Separate deterministic fixtures from opt-in live model evaluations. [OT-Core-05 evidence](docs/kanban.md#ot-core-05--task-success-repair-and-recovery-metrics).
- [ ] Run [native installer, CLI and Docker acceptance checks](docs/native-acceptance.md) across supported Windows, Linux and macOS environments. Record architecture and emulation coverage separately. [OT-Core-06 evidence and gaps](docs/kanban.md#ot-core-06--cross-platform-native-acceptance-matrix). **Carried past v0.1.0:** 5 of 6 environments passed on the release commit; Windows 11 ARM64 needs local Arm hardware with Linux Docker.
- [x] **v0.1.0 source:** Define [CLI and checkpoint contracts](docs/compatibility.md). Test upgrades from v0.0.11 fixtures, rejection of unsupported versions and rollback on a copy. [OT-Core-07 evidence](docs/kanban.md#ot-core-07--cli-and-checkpoint-compatibility).
- [x] **v0.1.0 source:** Provide [setup, configuration, privacy, troubleshooting, review, recovery, benchmark and upgrade documentation](README.md#documentation). [OT-Core-08 checks](docs/kanban.md#ot-core-08--core-guide). Publication remains part of release sign-off.

**[Exit criteria](docs/kanban.md#ot-core-09--release-evidence):** Reproduce performance targets on documented hardware, pass the supported platform matrix and recover prior sessions without silent data loss. Publish known limitations alongside the results.

## Future milestones

These are directions, not release commitments. Advance them only when representative tasks show a benefit.

| Target | Decision |
|---|---|
| v0.2.x to v0.8.x — Project intelligence | [v0.2.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.2.0), released 2026-12-21 from `aef849c`, adds dependent milestones and opt-in `AGENTS.md` guidance ([evidence](docs/kanban.md)). [v0.3.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.3.0), released 2026-12-22 from `831d3ba`, keeps labelled notes through compaction, lists archived tool calls in `/history` and records repair rounds. [v0.4.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.4.0), released 2026-12-23 from `d849289`, makes tool details and diffs easier to read in the terminal. [v0.5.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.5.0), released 2026-12-24 from `5a11b63`, verifies Python projects whose tests sit in packages. [v0.6.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.6.0), released 2026-12-24 from `26e2c2e`, verifies suites with long output and Rust projects in one subdirectory. [v0.7.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.0), released 2026-12-24 from `52cd8ac`, accepts long-standing skipped tests and finds Python code in `src/`. [v0.7.1](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.1), released 2026-12-25 from `68eff7c`, names `python3` for the model. [v0.7.2](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.2), released 2026-12-25 from `c8c2d41`, makes the sandbox facts reach the model and runs `python3` for `python`. [v0.7.3](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.3), released 2026-12-25 from `83b551d`, returns refused tool calls in four-tool sessions to the model instead of stopping the task. [v0.7.4](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.4), released 2026-12-25 from `64cc9ae`, tells the model to follow `--agents-md` guidance. [v0.7.5](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.5), released 2026-12-26 from `d5da17d`, fixes sandbox cleanup and names that differ only in case, and lists files for an empty search. [v0.7.6](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.6), released 2026-12-26 from `b6c6d2d`, reads several files in one call and asks the model to report `AGENTS.md` rules it skips. [v0.7.7](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.7), released 2026-12-26 from `6f0936c`, sends the file list of a small project with the first request. [v0.8.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.8.0), released 2026-12-27 from `25832db`, recognizes more requests for a change and holds a sync that changes files the prompt protects. [v0.8.1](https://github.com/ersinkoc/OneTool/releases/tag/v0.8.1), released 2026-12-30 from `803889e`, works on a part of a large project with `--only` and fixes patches in files with Windows line endings. Evaluate symbol indexing, richer project memory and larger workspaces against retrieval and recovery costs. |
| Later — Optional integrations | Evaluate IDE adapters, MCP and reusable skills without expanding the four-tool core by default. |
| v1.0.0 — Stable contracts | Publish long-term CLI and data compatibility guarantees, deprecation policy, migration paths and quality baselines. |

## Quality metrics

Use the §5 measurement design for the v0.0.8 baseline. Compare the same fixture revisions, budgets and environments. Report deterministic and live results separately. Count all attempts, including failed repairs. Break out unavailable environments and missing usage rather than silently dropping them.

| Metric | Decision rule |
|---|---|
| Verified completion | Divide independently verified successes by all tasks designated checkable before the run. Report unavailable checks separately within that denominator. |
| False passes and unrelated edits | Require zero false passes and zero unauthorized project writes in the deterministic regression suite. |
| Recovery | Every deterministic interruption case must preserve committed work without repeating completed model tasks. |
| First-attempt success | Report simple tasks solved on the first attempt, sample size and variability. Explore 95% as a live evaluation target. |
| Calls and repairs | Track failed repairs and false stops. Investigate repeated calls above 10% or single-file edits exceeding five tool calls; do not penalize necessary checks. |
| Tokens per verified success | Divide total provider tokens across all checkable attempts by verified successes. Report input, output and cached subsets. Mark the ratio unavailable for incomplete usage or zero successes. Test a 25–40% reduction without reducing success. |
| Latency and storage | Report bytes transferred and written, median and (with enough samples) p95 time to first action, completion, snapshot, checkpoint and resume. Test a 50% checkpoint-time reduction without weakening recovery. |

Percentage targets are experiments, not measured results or release gates. Set performance budgets only after measuring baseline variance.

**Live evaluation ([one full run](docs/outcomes.md#full-run-2026-12-25), one model).** The [`live/v1` design](docs/outcomes.md#live-evaluation-design-livev1) fixes the cohorts, starting snapshots, prompts, permissions, held-out and hidden-regression checks, budgets, token ceiling and report format, using the files in [`tests/live/v1`](tests/live/v1/manifest.json). [`live/v2`](docs/outcomes.md#live-repair-tasks-livev2) adds three tasks meant to start repair rounds; [one live round](docs/outcomes.md#repair-pilot-2026-12-25) showed the first two live repairs, both successful. [`live/v3`](docs/outcomes.md#live-guidance-tasks-livev3) adds three tasks on `AGENTS.md` precedence, run live for one round. Live results go in their own report and are never pooled with scripted ones. A run needs separate maintainer authorization naming the model, effort, rounds and ceiling.

## Definition of done

Apply to each change before marking it complete:

- [ ] Link acceptance and failure tests. Include a regression case for each bug fix.
- [ ] Check formatting, lint, build and applicable tests. Record blocked checks separately from passes.
- [ ] Check affected CLI, configuration and saved-session contracts, including cancellation, repeated resume and publication failures where relevant.
- [ ] Compare affected quality and performance metrics with the baseline. Record significant architecture trade-offs and the evidence behind the decision.
- [ ] Update affected help, user documentation, changelog and migration notes.

## Verification and release checklist

Run from the repository root with the documented Rust toolchain, Linux Docker and the pinned images. Run one expensive job at a time.

**Keep installations working during promotion.** The README install commands fetch both installer scripts from the latest published release, and each script installs only its own version. Publish a release only with both scripts attached. CI on a candidate branch proves the tree, but the [release workflow](.github/workflows/release.yml) runs only on the matching protected `vVERSION` tag and rejects every other ref. Qualify the exact candidate commit first, then create the annotated tag for it; the workflow checks the tag against Cargo, the change notes, README links and both installer version pins before building. Check the five binaries, both installers, `LICENSE` and `SHA256SUMS` before publishing. Test the draft first: publishing a release as latest switches the install commands at once. Then verify the public downloads, checksums and attestations before advancing `main`. If any download fails, mark the previous working release as latest again and leave `main` where it is.

```powershell
cargo fmt --all -- --check
cargo test --locked -j 1 acceptance::turns:: -- --test-threads=1 --nocapture
cargo test --locked -j 1 -- --test-threads=1
cargo clippy --locked -j 1 --all-targets --all-features -- -D warnings
cargo build --locked --release -j 1
```

For each candidate, record the commit, test counts, fixture results, platform coverage and unresolved risks. Check formatting, installer versions, release notes, native builds, checksums and public download links. Run the [Windows](tests/install.ps1) and [Unix](tests/install.sh) installer tests against native release artifacts. Never treat a local fixture as proof of live model behavior. Keep the prior release available until upgrade and rollback checks pass.
