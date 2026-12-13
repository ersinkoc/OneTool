# OneTool: engineering ideas and roadmap

**Baseline:** [OneTool 0.0.7](Cargo.toml) · **Status:** proposals, not a release commitment or a compliance claim.

OneTool should finish more real coding tasks correctly, with fewer unnecessary model calls and less work for the developer. Keep one Rust executable, four core tools, offline code execution and resumable local sessions. Start by measuring whether a task succeeded, not by adding more tools.

## Where to start

Build a small evaluation suite and a verification report before changing how the agent plans. Use three fixtures first: a broken calculator with a regression test, a project missing an offline dependency, and a read-only architecture question. They should produce three different outcomes: **verified**, **verification unavailable**, and **verification not required**. None should require another model call just to label the outcome.

The first release gate is simple: a passing test result must refer to the current code, a missing dependency must not count as a pass, and a question must not change the workspace.

## What the current system does well

| Area | Evidence in the current tree | Preserve when changing it |
|---|---|---|
| Agent and tools | [Agent](src/agent.rs), [tool contracts](src/tools.rs), [runtime](src/shell.rs) | New coding sessions use `bash`, `read_file`, `search` and `apply_patch`. Keep legacy Bash-only sessions and disposable `run` working. |
| Model communication | [API client](src/api.rs), [account lifecycle](src/auth.rs) | Keep streaming, bounded retries and model selection separate from task decisions. Account and model operations need connectivity; Docker code execution is offline. |
| Sessions | [Session lifecycle](src/session.rs), [REPL](src/session/repl.rs) | Save each completed tool exchange with its exact snapshot. Resume queues without redoing completed model work. Preserve at-least-once answer delivery: output can repeat after a failed acknowledgement. |
| Context | [Compaction](src/session/compact.rs) | Keep the goal and active task, retain complete call/result groups, archive history and keep summarization tool-free. |
| Project changes | [Snapshots](src/project.rs), [sync](src/project/sync.rs), [review](src/project/review.rs) | Preserve local edits, eligibility rules, conflict checks, pre-edit backups, isolated export and bounded `/changes` and `/diff` previews. |
| Feedback | [Doctor](src/doctor.rs), [progress](src/progress.rs), [statistics](src/stats.rs) | Keep readiness checks independent of model calls. Distinguish provider token counts, local byte budgets, sandbox edits and actual publication. |
| Regression coverage | [Acceptance](src/acceptance.rs), [session tests](src/session/tests.rs), [sync tests](src/project/sync/tests.rs), [installer tests](tests/) | Extend the existing interruption, retry, conflict, compatibility and installation scenarios rather than replacing them. |

### Constraints that shape the design

- A coding snapshot holds up to **8 MiB and 4,096 files**. A checkpoint is limited to **32 MiB**. Two 8 MiB snapshots encoded in Base64 take about 21.3 MiB before paths, JSON, conversation and queue data. This is a size estimate, not a measured bottleneck.
- `Session::save` serializes the whole session, syncs a temporary file and persists it after each tool exchange. `Shell::snapshot` captures project state after Bash and successful patches. Measure these costs separately, including read-only turns.
- Coding sessions have no default turn cap; `--turns N` is optional. Timeouts and repetition guards still apply. Keep disposable `run` separate and explain how to resume paused work.
- Context is measured in serialized bytes, **not tokens**. Compaction normally starts near 80% of the local budget. The fallback is 96 KiB without model metadata or an explicit cap. Summarizer input can lose middle sections when oversized.
- Publication preflights all changes but applies them atomically **per file**, not as a batch. A late I/O failure can leave a partially updated directory. Review currently describes the last task's sandbox changes, not subsequent host edits.
- `--isolated` starts with an empty project. It is not a read-only view of the current repository. New synced sessions currently publish eligible changes automatically.

See the [README](README.md) for current commands and limits. New commands, schemas, profiles and thresholds below are design proposals.

## P0: establish evidence and improve task quality

### 1. Separate answering, verification and publication

The [v0.0.7 workflow](src/session/workflow.rs) already runs selected checks and bounded repairs. Failed or unavailable checks do not block automatic sync. Derive a single task result from persisted evidence, not the wording of the answer. Show it as a terminal card, `/status`, `/checks` and an exportable Markdown or JSON report:

| Dimension | Example values | Question answered |
|---|---|---|
| Task | created, analyzing, planning, executing, verifying, repairing, reviewing, completed, blocked, paused, cancelled, failed | What work remains? |
| Verification | not required, not run, passed, partial, failed, unavailable | What evidence supports the answer? |
| Publication | not applicable, pending, applied, conflict, partial | What reached the user's directory? |
| Delivery | pending, acknowledged | Was the saved answer flushed and acknowledged? |

Record each check's scope, command, exit result, elapsed time, snapshot identity, relevant diagnostics and any skipped checks with reasons. Invalidate affected evidence after edits; use conservative invalidation until dependency tracking is reliable. A successful build is not proof that tests passed. Report pre-existing failures separately when a baseline is available.

For example, after a successful unit test run followed by an edit and an unavailable integration suite, show **verification incomplete**, identify the stale result and offer a targeted rerun. Do not silently change the existing publication policy when rolling out reports. In a future strict mode, require the requested checks before publishing.

#### Verification that survives noisy output

The [current classifier](src/session/verify.rs) scans the whole output for words such as `skipped`, while failure comparison uses only the last 2 KiB. A passing test named `skipped_items_are_reported_correctly` and two distinct failures with identical log tails are useful controls.

- Parse Cargo suite summaries and unittest totals before shortening output. Retain the process result separately. Unknown counts are not zero; a successful custom command does not establish how many tests ran.
- Match failures by runner, suite, test or compiler diagnostic ID and normalized message. Ignore timing, not meaningful assertion differences. Compare sets on equivalent scopes; missing identity or incomplete discovery means **unknown**, not resolved.
- Compare discovered tests and test edits with the starting snapshot. Flag deleted tests, new ignores and changed assertions for review, not automatic rejection. When compatible, run the original regression cases against the final implementation in a disposable copy.

#### Publication policy

| Proposed `--publish` | When eligible changes reach the host |
|---|---|
| `always` | Preserve current automatic sync, even if checks are unavailable or failed. |
| `verified` | Only after all required checks pass on the exact pending snapshot. Hold on missing, stale, partial, skipped or failed evidence, including no selected checks. |
| `ask` | After approval of the previewed snapshot. Invalidate approval after another edit. |
| `never` | Keep changes in the session for review or explicit export. |

Never override read-only or isolated operation, eligibility checks or conflicts. Reject contradictory flags rather than broadening permissions. For held work, show the reason and the next available action, such as `/diff`, `/verify` or `/export`.

### 2. Make task execution adaptive

Separate **intent** (what the user wants), **permission** (what may change) and **complexity** (how much planning helps). [Current routing](src/session/workflow.rs) treats a question mark as inspection and falls back to edit. Contrast “Bu hatayı düzeltebilir misin?” with “Projeyi analiz et”. Test equivalent English prompts, mixed requests and explicit no-edit instructions. A polite question can request a fix; an analysis request need not end in `?`. Prefer explicit constraints and clarify ambiguous write requests before editing.

- **Question:** discover relevant files and answer with evidence. No edits or mandatory planning call.
- **Small edit:** inspect, change, check the affected behavior and report.
- **Bug fix:** reproduce if possible, diagnose, add a regression case, repair and rerun.
- **Feature or refactor:** record acceptance criteria, plan milestones, implement and verify each, review the final diff against the goal.

Persist the active milestone and remaining criteria across compaction, cancellation and resume. Bound repair attempts by time, turns and new evidence. Extend `LoopGuard` rather than removing its exact-cycle checks: normalize repeated diagnostics across different commands, distinguish missing tools or dependencies from compilation failures, and stop with a useful next action when the environment cannot support the check. Test that genuinely new output or relevant edits permit progress.

For large tasks, link milestones by prerequisites and record relevant files, attempts and acceptance evidence. Resume the next eligible step, not the entire plan. Compare repair traces with 25 → 3 failures against 25 → 25 identical failures. Continue only within hard limits; change strategy or pause when the same failures recur. Fewer failures after fewer tests ran is not proof of progress.

### 3. Understand the project before spending model calls

Expose ranked paths via `/map`. For a verification change, distinguish directly edited files from likely callers and suggested regression suites. A read-only project review could group findings by architecture, performance, maintainability and tests, with source locations, confidence and estimated effort. Label predicted impact separately from observed failures.

Build a short, deterministic map from eligible files: languages, manifests, entry points, module names, test locations, build commands and available tools. Label inferred commands as suggestions, not successful runs. Cache by file identity; refresh changed entries between tasks. Start with manifests and paths. Only add symbol parsing, dependency graphs or a Tree-sitter index if retrieval benchmarks justify the cost. No vector database is required for the first version.

Support scoped [AGENTS.md](https://agents.md/) instructions. Application rules and the explicit user task take precedence over preferences and project guidance. Apply nested guidance only within its directory. Bound the total size, show sources and conflicts via `/instructions`, and treat ordinary project content as data. Keep authored guidance separate from learned memory.

### 4. Improve context selection before expanding limits

Keep these categories separate: goal, active task, acceptance criteria, scoped instructions, current plan, decisions, project map, working files, check evidence, recent exchanges and older notes. Pin requirements outside lossy summaries. Preserve whole tool exchanges, prefer current file versions and replace repeated unchanged output with references only when the model still has the referenced information. Keep error locations and failing test names when shortening logs.

Use a stable prompt prefix where possible. Measure actual provider usage separately from byte estimates. Add `/context` for category sizes and `/compact` for explicit compaction. Test long tasks with a critical decision in the middle, repeated file edits, Unicode, oversized logs and failed summary requests. Compare requirement retention and successful-task cost to the existing compactor.

Keep a task-local ledger separate from optional cross-session memory. Tag facts as user requirements, file observations, check results or agent decisions. Store the source and file digest or snapshot where relevant. On edit, invalidate affected observations but retain user constraints. Reuse an unchanged read only when path, digest, range and presence in the active context all match.

### 5. Make offline readiness actionable

Extend `doctor` to report project type, toolchain, formatters, likely missing dependencies and which checks remain unverified. Keep it non-mutating; a manifest scan cannot promise a successful build. A separate `onetool prepare` could validate available dependency bundles against lockfiles before a session. Consider `auto`, `base`, `rust`, `python`, `node` and `go` runtime profiles, one measured profile at a time.

Select checks from the task and project, not just the language. Examples include `cargo check --locked`, targeted Rust tests, existing Node scripts, TypeScript checking, project-defined Python tests and `go test` packages. Respect offline execution. Never report missing tooling as a test failure in the source code.

## Storage and recovery: measure first, migrate second

1. **Baseline.** Time Docker startup, snapshots, serialization, disk sync and resume separately. Count bytes written for a read-only turn, a one-file patch and a full rewrite. Start at the current 8 MiB / 4,096-file ceiling.
2. **Incremental storage.** Prototype immutable content-addressed objects and manifests mapping paths to content digests and executable flags. Reuse unchanged contents across baselines, checkpoints and backups. Keep tool results and their exact manifest in one committed state. Never trade recovery guarantees for throughput.
3. **Compatibility.** Version session, config and event formats independently. Test migration from real V1 fixtures, including Bash-only and isolated sessions. Preserve originals until the new state validates, support retry after interruption and explain unsupported future formats. Never attach a workspace to an old isolated checkpoint.
4. **Retention.** Report disk usage. Reclaim objects only when no live state, backup or retained checkpoint references them. Test interrupted writes, missing objects and recovery before enabling cleanup.
5. **Publication journal.** Persist the intended change set and per-file progress. On resume compare actual contents with both original and intended versions. Skip already-applied files, continue pending changes and stop on divergent local edits. Do not promise filesystem-wide atomicity.
6. **Review and restore.** Offer preview, apply, export or cancel before publication. Add `/checkpoints`, `/restore`, `/undo` and `/redo` only after recovery tests pass. Never silently overwrite edits made after the checkpoint. Preserve existing deletion, rename and truncation restrictions.

Only then benchmark experimental **32 MiB / 16,384-file** and **128 MiB / 65,536-file** profiles. These are test sizes, not new supported limits.

## P1: developer experience

### Improve the four core tools

| Tool | Proposed improvement | Acceptance check |
|---|---|---|
| `read_file` | Symbol lookup, outline, multiple ranges, context around matches | Return bounded, numbered text with clear truncation and ambiguous-symbol feedback. |
| `search` | Path and glob filters, case options, bounded regex, context and pagination | Keep literal search as the default. Make ordering and continuation deterministic. |
| `apply_patch` | Multiple related edits, expected file versions, preview and useful mismatch excerpts | Preflight every edit and test that a failed group leaves the sandbox unchanged. Keep single-patch compatibility. |
| `bash` | Structured exit status, duration, changed files, truncation and diagnostics | Retain the first useful error and final summary of long logs without losing exit status. |

### Make intent explicit

Proposed `--mode` values: `ask` for explanation, `plan` for a plan without implementation, `review` for findings, `edit` for changes awaiting approval, and `auto` for today's automatic workflow. Enforce each contract in the runtime, not only in the prompt. Keep `--isolated` orthogonal. Define cancellation and unattended behavior before adding interactive approval; an automation job should not hang at a prompt.

Display the active milestone, latest tool, elapsed time, changed files, verification, publication, context and last checkpoint without requiring a full-screen UI. Prioritize `/plan`, `/verify`, `/usage`, `/context` and `/cancel`. Add `/tree`, `/config` and `/model` as their underlying features mature.

### Configuration and memory

Prefer CLI arguments over user configuration over built-in defaults. Start with a small versioned TOML file for limits, verification policy, display, runtime profile and memory preferences. Document platform-specific locations, XDG conventions and migration from existing paths. Keep current defaults unless explicitly changed.

Make cross-session project memory optional, local, inspectable and editable. Store conventions, prior decisions, known environment limitations and commands with provenance and freshness information. Revalidate against the current project. Provide `/memory show`, `/memory refresh` and `/memory clear`. Do not turn stale guesses into instructions.

### Automation contract

- Keep final answers or machine-readable data on stdout and progress and diagnostics on stderr. Respect non-TTY output and `NO_COLOR`. Consider `--quiet`, `--verbose`, `--no-color`, `--config` and `--non-interactive`.
- Offer `--json` for one versioned result and `--jsonl` for ordered events. Publish JSON Schema definitions. Include session, task, turn, event sequence, status, duration, usage, verification and publication when applicable. Distinguish missing counts from zero.
- Document stable exit codes. A candidate mapping is 0 success, 1 general failure, 2 invalid arguments, 3 account, 4 environment, 5 model, 6 budget, 7 failed required checks, 8 workspace conflict, 9 user action required and 130 interruption. Review compatibility before adopting these project-specific codes.
- Track model latency, first meaningful action, tool time, snapshot and checkpoint cost, compactions and retries. Default to local metrics without prompt or file contents. Consider opt-in OpenTelemetry export only after event semantics stabilize.

Example proposed JSONL records:

```jsonl
{"schema_version":1,"sequence":1,"task":"t1","type":"task.started"}
{"schema_version":1,"sequence":2,"task":"t1","type":"verification.completed","status":"unavailable","reason":"Missing offline dependency"}
{"schema_version":1,"sequence":3,"task":"t1","type":"task.completed","verification":"unavailable","publication":"pending"}
```

## Engineering standards and release practice

Use standards where they define an actual contract. Treat design principles, product comparisons and benchmark targets as guidance, not certifications.

| Area | Reference | What to adopt |
|---|---|---|
| Compatibility | [SemVer](https://semver.org/), [Keep a Changelog](https://keepachangelog.com/), [Conventional Commits](https://www.conventionalcommits.org/) | Define the public CLI and data contracts, document pre-1.0 changes and publish migration notes. |
| Product quality | ISO/IEC 25010:2023, architecture decision records (ADRs) | Document reliability, performance, compatibility, usability and maintainability trade-offs with measurable acceptance criteria. |
| Rust | [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/), [Style Guide](https://doc.rust-lang.org/style-guide/) | Format consistently, prefer typed errors at decision boundaries and contextual errors at the CLI. Avoid panics for expected failures. Record toolchain requirements. |
| CLI | [CLI Guidelines](https://clig.dev/), POSIX and GNU conventions, [NO_COLOR](https://no-color.org/), XDG | Predictable help, pipes, exit codes, configuration and color handling across platforms. |
| Agent interfaces | AGENTS.md, [JSON Schema](https://json-schema.org/), provider tool calling and structured outputs | Validate requests and responses, version schemas and test unsupported capabilities. |
| Releases | SPDX or CycloneDX, [SLSA](https://slsa.dev/), reproducible builds | Publish platform binaries, checksums, license, notes, a component inventory and build provenance. Verify reproducibility before claiming it. |
| Documentation | [Diátaxis](https://diataxis.fr/) | Keep the README as an entry point. Separate tutorials, practical guides, reference and architecture explanations. |

**Architecture:** keep a modular single binary. Gradually separate session state, queue, checkpoint I/O and delivery from CLI coordination. Isolate workflow, verification and context decisions from model, Docker and filesystem operations for deterministic tests. Extract modules when responsibilities diverge, not to fill a directory tree. Avoid unnecessary traits, dependencies, services and model calls.

**Repository guidance:** add scoped `AGENTS.md`, contribution and reporting guidance, a code of conduct and ADRs for the four tools, offline execution, session compatibility and storage. Document CLI options, events, exit codes, recovery procedures and publication semantics alongside changes.

### CI and definition of done

Proposed checks in a prepared build environment:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo test --all-targets --locked
cargo build --release --locked
```

- [ ] Acceptance criteria and failure cases are covered. Bug fixes include regression tests. No unrelated refactoring.
- [ ] Formatting, linting, unit, integration and applicable acceptance tests pass. Add doc tests and feature combinations where relevant. Prioritize critical behavior over a coverage percentage.
- [ ] Check CLI, configuration and saved-session compatibility. Exercise cancellation, resource cleanup, repeated resume and failures during publication.
- [ ] Run native installer tests on supported platforms using release artifacts. Prioritize Linux x86_64, macOS ARM64 and Windows x86_64; evaluate Linux ARM64, macOS x86_64 and Windows ARM64 separately. Use runners with Linux-container support for Docker scenarios.
- [ ] Compare relevant performance results to a baseline. Update user docs, changelog and migration notes. Mark blocked checks explicitly, never as passed.

## Evaluation and decision criteria

Keep deterministic Rust tests and recorded model fixtures separate from live model evaluations. Use `evals/tasks`, `evals/fixtures`, `evals/runner`, `evals/baselines` and `evals/reports` when the suite grows. Each task needs a starting snapshot, prompt, permitted changes, independent success checks, budgets and an expected outcome. Verify the resulting files and behavior rather than grading only the final answer.

Expand the first three fixtures with multi-file features, behavior-preserving refactors, long-context requirements, interrupted queues, late sync failures, large repositories and stale tests. Pin the model identifier where possible, record model settings, runtime image and fixture revision, repeat trials and report sample sizes and variability. Compare against the same baseline. Report unavailable environments separately, without removing failed attempts from cost accounting.

| Candidate metric | Initial decision rule, not a measured result |
|---|---|
| Pass@1 and verified completion | Aim for at least 95% first-attempt success on simple tasks. Track verified successes separately across all checkable tasks. |
| False completion, regressions and unrelated edits | Zero unrequested writes in read-only fixtures and zero false passes in the required regression suite. |
| Recovery | All deterministic interruption cases preserve committed work and avoid rerunning a completed model task. |
| Calls and repetitions | Investigate single-file edits exceeding five tool calls or repeated-call rates above 10%. Do not discourage useful verification. |
| Tokens per success | Test a 25–40% reduction against baseline without lowering resolution quality. Report input, output and cached counts separately. |
| Latency and storage | Report median and p95 time to first action, completion, snapshot, checkpoint and resume. Test a 50% checkpoint-time reduction without weakening durability. |

Use SWE-bench Verified, Terminal-Bench and Aider Polyglot as references for repository, terminal and editing evaluations. HumanEval and MBPP are narrower function-level checks. For UX comparisons, study Codex CLI, Claude Code, Gemini CLI, Aider, OpenCode, Cursor and GitHub Copilot CLI alongside Cargo, Git and Docker. Validate current versions before making product comparisons. Do not equate feature count with quality.

## Proposed delivery order

| Milestone | What should be demonstrably better? |
|---|---|
| 0.0.8 — Correctness & Measurement | Establish the baseline, route bilingual requests, parse runner reports and distinguish verification from publication. |
| 0.0.9 — Context Intelligence & Tool Efficiency | Retain requirements, rank files and reduce repeated reads and ineffective repairs. |
| 0.0.10 — Storage, Performance & Recovery | Measure streaming digests, incremental checkpoints, session disk usage and interrupted publication recovery. |
| 0.0.11 — Developer Experience & Automation | Introduce publication policies, review controls, budgets, configuration, working modes, JSON/JSONL and tested restore operations. |
| 0.1.0 — Core release | Qualify offline profiles, platform builds, installers, documentation and compatibility against published gates. |
| 0.2.x — Project intelligence | Evaluate symbol indexing, project memory and larger workspaces on representative tasks. |
| 0.3.x — Optional integrations | Consider MCP, reusable skills, IDE adapters and parallel independent reads only with measurable benefits. |
| 1.0 — Stable contracts | Publish supported CLI, data formats, deprecation policy, migration paths and quality baselines. |

**Defer** multi-agent orchestration, A2A, mandatory external services, a web UI, a large tool catalog and a full rewrite. Revisit only when a named task consistently fails with the simpler design and a prototype improves the measured outcome.

## Limits of this review

The baseline comes from static inspection. In the review environment, Unix installer scripts passed shell syntax checks. `cargo test --offline --locked` stopped before compilation because `anyhow` was not cached. `rustfmt`, Docker CLI and PowerShell were unavailable. Rust tests, container behavior, native installer runs, live model quality and performance were not verified. The roadmap is not evidence that these capabilities have shipped.
