# OneTool roadmap

**One binary. Four tools. One intelligent coding agent.**

Last reviewed: 2026-12-14 · Released: [v0.0.8](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.8) · Next: **v0.0.9 — Context Intelligence & Tool Efficiency**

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

- [ ] Persist model attempt and retry totals across CLI processes alongside the existing usage, compaction and tool counters. The test harness currently tracks attempts and retries outside the checkpoint.
- [x] **v0.0.8:** [Reconcile task and session totals across a turn-limit pause and resume](src/session/tests/usage.rs) using [shared accounting](src/stats.rs). The two tasks report 28 and 10 synthetic tokens. The session reports 38 (27 input, 11 output), including 14 cached and 6 reasoning tokens. One response lacks usage: the second task starts with usage unavailable and remains partial after resume.
- [x] **v0.0.8:** Provide [local `/usage`](docs/cli.md#following-a-task) on stderr. Show the current or last task and the session separately, including compaction, missing usage markers and reported token subsets. [CLI tests](src/acceptance/workflow/quality/accounting.rs) cover empty sessions, task reset, retries, resume and older checkpoints. After reloading checkpoints written from loopback responses, omitted usage shows `unavailable`. A mixed task reports 13 tokens (9 input, 4 output) and `partial: 1 unreported`. The next task reports `0 tokens` when both counts are explicitly zero, while the session remains partial. Repeated reads leave stdout and the checkpoint unchanged.

  Run `cargo test --locked -j 1 --bin onetool -- --test-threads=1 usage repl_commands_stay_local retries_compaction_and_delivery_across_resume`.
- [ ] Track build and test commands, exit status, duration and the snapshot checked. Distinguish passed, failed, blocked, skipped and not run; an answer alone is not verification.
- [ ] Report missing compilers, dependencies and offline constraints separately from code failures. Include the failing step, saved progress and a safe recovery command.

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

**Exit criteria:** Demonstrate a failed test, repair and passing rerun. Missing dependencies and skipped checks never produce a verified result. An interrupted repair resumes without repeating completed edits.

## v0.0.8 — Correctness & Measurement

**Released scope:** [v0.0.8](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.8) includes concurrent sessions (§8.4), task and session usage (§5.3), separate verification, sync and delivery states and safer recovery (§5.4). The contributor benchmarks in §§5.2 and 5.5 establish scripted baselines, not a speedup over v0.0.7.

**Carried forward to v0.0.9:** §8.1 is verified in source, not part of v0.0.8. The unchecked items in §5.3 and §§8.2–8.3 still need implementation or comparative evidence before context optimization.

### 8.1 Intent and permissions

- [x] Separate inferred intent, allowed writes and milestone checks in [routing](src/session/workflow/routing.rs). Check read-only constraints across the prompt before interpreting the first line. Neither punctuation nor a suggested plan grants write permission. [Paired routing tests](src/session/workflow/tests.rs#L5) cover English and Turkish analysis, polite fixes, features, tests and saved modes.
- [x] Route “Tüm sistemi tekrar tara ve bana anlamlı iyileştirme fikirleri ver” to inspection. [Inspection cases](src/acceptance/workflow/quality.rs#L199) reject Bash and patches without sandbox or host edits. [Repair and verification cases](src/acceptance/workflow/quality.rs#L162) allow requested fixes but discard test writes. Each case checks the exact request count to exclude extra planning calls.

**Evidence (v0.0.9 source):** `cargo test --locked -j 1 --bin onetool bilingual_routing -- --test-threads=1` passed 3/3 tests on Windows with a loopback model and offline Linux Docker. The full serial suite passed 99 binary tests and one integration test.

### 8.2 Verification evidence

- [ ] Replace broad keyword matching in [verification](src/session/verify.rs) with Cargo and unittest report parsers. Capture exit status, duration, counts, scope, snapshot and completeness separately from display logs. Test `skipped` in a passing test name, multiple suites, zero tests, missing dependencies and truncated output.
- [ ] Compare failures by runner, test identity and normalized diagnostic before shortening logs. Test different failures with identical trailing 2 KiB, timing changes and ambiguous matches. Report new, resolved, existing and unknown failures separately.
- [ ] Specify `--publish always|verified|ask|never` with a decision table for each verification outcome. Keep automatic sync unchanged until policy enforcement and recovery are tested.

### 8.3 Results and baseline

- [ ] Complete the open §5 benchmarks and reporting checks. Render one persisted result as a compact task card, `/status` and `/checks`. Include changes, duration, usage, checkpoint, next action and the four independent states from §5.4. Add `/context` for current byte usage and budget.
- [ ] Run the first three [evaluation fixtures](ideas.md#evaluation-and-decision-criteria) without an account. Record raw outcomes and costs; retain v0.0.7 comparison data separately from the new baseline.

### 8.4 Concurrent coding sessions

- [x] Limit the account lock to authentication operations. Waiting sessions read the latest credentials after refresh and observe logout. [Account rotation test](src/auth.rs#L478)
- [x] Let different session names share one sign-in. Reject `--name`, `--resume` and `/resume` attempts to take over an active session without changing its checkpoint. Allow resume after the owner exits. [Two-process CLI test](src/acceptance/turns.rs#L14)
- [x] Serialize host checks and writes. If a session is cancelled while waiting to publish, retain its pending answer and recheck for conflicting edits on resume. [Cancellation and conflict test](src/session/tests.rs#L569)

**Introduced in v0.0.8:** [9c74588](https://github.com/ersinkoc/OneTool/commit/9c74588283b887db176d1f411ee22989076dcb84) · 75/75 local Windows tests passed with isolated account fixtures. Live authentication was not tested. v0.0.7 still holds the account lock for the entire session.

**Deferred exit criteria (v0.0.9):** Meet §5 exit criteria. Both languages pass the routing matrix. No incomplete report becomes a pass, and a resumed result agrees with the original snapshot, check counts and usage.

## v0.0.9 — Context Intelligence & Tool Efficiency

**Outcome:** Preserve requirements over long sessions and reduce unnecessary reads.

- [ ] Store requirements, decisions, open questions, changed paths and check evidence separately from generated summaries. Record their sources and invalidate stale facts.
- [ ] Build a compact project map from eligible files only: entry points, manifests, tests and module relationships. Rank likely files by task relevance.
- [ ] Reuse unchanged file references instead of resending identical content. Refresh after Bash edits, patches and workspace imports.
- [ ] Summarize verbose diagnostics while retaining file locations, errors, totals and truncation markers. Keep complete recent call/result pairs together.
- [ ] Add `/context` for local budget and retained evidence, and `/compact` for explicit compaction with recovery on invalid summaries.
- [ ] Support bounded, opt-in `AGENTS.md` instructions at the root and within directories. Respect application rules and explicit user requests over project guidance. Show sources, scope and conflicts via `/instructions`; never silently promote repository text to system instructions.
- [ ] Exercise a critical decision in the middle of a long session, repeated edits, Unicode paths, oversized logs and failed summary requests. Only replace unchanged content with a reference when that content remains available in context.

### Planning and repair

- [ ] For dependent milestones only, persist prerequisites, acceptance checks and attempts. Resume at the first unmet prerequisite. Keep simple edits on the direct path.
- [ ] Compare failure identities across repair rounds. Test decreasing, unchanged and growing failure sets under the same hard time and call limits. Track false stops and wasted calls.
- [ ] Expose project ranking via `/map` and retained evidence via `/context`. Compare repeated reads and requirement retention after compaction and restart.

### Four-tool regression cases

Use measured failures to prioritize changes. Preserve existing calls and output bounds.

- [ ] `read_file`: support multiple ranges and bounded outlines with numbered lines and explicit truncation.
- [ ] `search`: add path/glob filters, case options and deterministic pagination. Preserve literal defaults and test continuation without duplicates.
- [ ] `apply_patch`: preflight grouped edits against expected file versions. Prove a stale or ambiguous edit leaves the entire sandbox group unchanged.
- [ ] `bash`: expose structured exit status, duration and changed paths. Preserve the first useful diagnostic and final summary when shortening logs.

**Exit criteria:** After repeated compactions and process restarts, recover the original goal, active task, constraints and current check results. Compare bytes, tokens, reads and task success with the v0.0.8 baseline.

## v0.0.10 — Storage, Performance & Recovery

**Outcome:** Make the cost of a small edit reflect the change rather than the whole project.

- [ ] Benchmark unchanged trees, one-file edits, many small files and large outputs. Separate scan, transfer, serialization, disk usage and restore costs.
- [ ] Prototype content-addressed file storage with digest validation and explicit executable metadata. Compare it to the full-snapshot baseline before adoption.
- [ ] Transfer changed content incrementally. Detect additions, removals and mode changes without weakening eligibility or conflict checks.
- [ ] Publish checkpoint manifests atomically only after referenced data is durable. Retain the last valid checkpoint on interruption or disk failure.
- [ ] Version persisted data, load previous formats and test migration on copies. Preserve the old checkpoint until restore and export are verified.
- [ ] Report disk usage by session and define retention rules. Reclaim only data unreferenced by checkpoints, histories, backups and exports.
- [ ] Journal publication intent and per-file progress before exposing review controls. On retry, skip already applied files, continue unchanged originals and stop on divergent host edits. Do not promise batch atomicity.
- [ ] Test restore on copies after interrupted migration, disk exhaustion, missing objects and corrupt checkpoints. Include Bash-only and isolated sessions. Test cancellation after the first file of a multi-file publication, then retry with and without a concurrent host edit.

- [ ] Compare streaming the current canonical JSON into the digest with allocating a full buffer. Require identical hashes, including executable mode changes.
- [ ] Add local session listing, details and cleanup preview. Distinguish shared storage from reclaimable bytes and preserve all referenced checkpoints.

**Exit criteria:** Restore byte-identical projects and tool histories after interruption. Recover partial publication without overwriting concurrent edits. Show lower bytes transferred and written for small edits. Benchmark the current 8 MiB / 4,096-file limit before testing 32 MiB / 16,384 files and 128 MiB / 65,536 files as experiments, not supported limits.

## v0.0.11 — Developer Experience & Automation

**Outcome:** Let users and scripts control what reaches the working tree and understand the result without parsing terminal prose.

### 11.1 Working modes and recovery controls

- [ ] Enforce `--mode` in the runtime: `ask`, `plan` and `review` produce explanations, plans and findings without edits; `edit` holds changes for approval; `auto` preserves current defaults. Keep `--isolated` independent of mode.
- [ ] Enforce the §8.2 publication table. Test held changes after missing, stale or failed checks. Neither approval nor a passing test overrides a host conflict.
- [ ] Preview the pending sandbox delta before publication in `edit` mode. Test accept, reject, cancel and resume against the v0.0.10 journal.
- [ ] Gate `/checkpoints` and `/restore` on passing recovery tests. Preview affected paths and stop on conflicting local edits.
- [ ] Design guarded undo/redo with preview and conflict detection. Resolve added-file handling under the no-delete policy before enabling it.

### 11.2 Automation contract

- [ ] Offer `--json` for one versioned result and `--jsonl` for ordered events. Publish schemas, preserve missing counts versus zero and test event order across resume.
- [ ] Keep answers or machine data on stdout and progress and diagnostics on stderr. Test pipes, `NO_COLOR`, quiet and verbose output, narrow terminals and keyboard navigation.
- [ ] Document exit codes after a compatibility review. Test success, invalid input, unavailable tools, failed required checks, conflicts and interruption. In `--non-interactive` mode return a documented user-action-required result instead of waiting for approval.

- [ ] Export the same task result as Markdown and JSON without another model call. Compare snapshot identity, check outcomes and usage across formats.

### 11.3 Configuration and memory

- [ ] Add `/budget` and optional time, token and repair limits alongside `--turns`. Pause with a checkpoint, retain spent totals across resume and report missing usage explicitly.

- [ ] Add opt-in local project memory with provenance, freshness checks, inspect/edit/forget operations and project isolation. Revalidate remembered commands before reuse.
- [ ] Version configuration and document locations. Test precedence: explicit CLI flags, approved project preferences, user settings, then defaults. Project files cannot override explicit user trust restrictions.

**Exit criteria:** Review, apply, interrupt and recover an edit without losing unrelated changes. Verify private previews and legacy sessions. Parse redirected results against both schemas and prove unattended approval never hangs or silently publishes.

## v0.1.0 — Core Release

**Outcome:** Publish a tested support envelope for real projects and upgrades.

- [ ] Flag removed or disabled tests and changed assertions for review. Run preserved regression cases against the final code where compatible; report incompatible checks as unavailable.
- [ ] Provide reproducible development profiles with pinned tooling and explicit offline dependency preparation outside the runtime sandbox.
- [ ] Validate medium and large project fixtures against documented file-count, size, memory, latency and disk budgets. Document unsupported cases.
- [ ] Measure verified task success, failed repairs, no-progress stops and recovery rates. Separate deterministic fixtures from opt-in live model evaluations.
- [ ] Run native installer, CLI and Docker acceptance checks across supported Windows, Linux and macOS environments. Record architecture and emulation coverage separately.
- [ ] Define the supported CLI and checkpoint contracts for this release. Test upgrades from released fixtures, safe rejection of unknown formats and rollback on a copy.
- [ ] Publish setup, configuration, privacy, troubleshooting, review, recovery, benchmark and upgrade documentation.

**Exit criteria:** Reproduce performance targets on documented hardware, pass the supported platform matrix and recover prior sessions without silent data loss. Publish known limitations alongside the results.

## Future milestones

These are directions, not release commitments. Advance them only when representative tasks show a benefit.

| Target | Decision |
|---|---|
| v0.2.x — Project intelligence | Evaluate symbol indexing, richer project memory and larger workspaces against retrieval and recovery costs. |
| v0.3.x — Optional integrations | Evaluate IDE adapters, MCP and reusable skills without expanding the four-tool core by default. |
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

## Definition of done

Apply to each change before marking it complete:

- [ ] Link acceptance and failure tests. Include a regression case for each bug fix.
- [ ] Check formatting, lint, build and applicable tests. Record blocked checks separately from passes.
- [ ] Check affected CLI, configuration and saved-session contracts, including cancellation, repeated resume and publication failures where relevant.
- [ ] Compare affected quality and performance metrics with the baseline. Record significant architecture trade-offs and the evidence behind the decision.
- [ ] Update affected help, user documentation, changelog and migration notes.

## Verification and release checklist

Run from the repository root with the documented Rust toolchain, Linux Docker and the pinned images. Run one expensive job at a time.

```powershell
cargo fmt --all -- --check
cargo test --locked -j 1 acceptance::turns:: -- --test-threads=1 --nocapture
cargo test --locked -j 1 -- --test-threads=1
cargo clippy --locked -j 1 --all-targets --all-features -- -D warnings
cargo build --locked --release -j 1
```

For each candidate, record the commit, test counts, fixture results, platform coverage and unresolved risks. Check formatting, installer versions, release notes, native builds, checksums and public download links. Run the [Windows](tests/install.ps1) and [Unix](tests/install.sh) installer tests against native release artifacts. Never treat a local fixture as proof of live model behavior. Keep the prior release available until upgrade and rollback checks pass.
