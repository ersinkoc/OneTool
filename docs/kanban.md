# OneTool · Core development

**v0.1.0 goal:** qualify one clean commit for six environments, recovery and capacity before distributing five binaries. [Roadmap](../roadmap.md#v010--core-release) · [Reliability and evaluation](#reliability-and-evaluation) · [Later decisions](#later-decisions)

**Released 2026-12-21:** [v0.2.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.2.0) was published from `aef849c` (signed tag `v0.2.0`) with dependent milestones and opt-in `AGENTS.md` guidance. Local Windows x64 qualification passed: the full serial suite (301+1+2), `cargo deny`, checkpoint round trips against v0.1.0 and v0.0.11, automation checks, the installer test and the website check. Candidate CI passed on Windows x64, Linux x64 and ARM64, and macOS Intel and Apple Silicon. Release run [50778654417](https://github.com/ersinkoc/OneTool/actions/runs/50778654417) built, installer-tested and attested the five binaries. The public files, `SHA256SUMS`, tag-pinned scripts and attestations were checked after publication. Not run: the native self-hosted matrix, the capacity budget check and live model runs.

**Released 2026-12-17:** [v0.1.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.1.0) was published from `99941fb` with Windows 11 ARM64 marked experimental. The board below shows the pre-release state and was not updated card by card; the [release notes](https://github.com/ersinkoc/OneTool/releases/tag/v0.1.0) and [roadmap](../roadmap.md#v010--core-release) are the record of what shipped. OT-Core-06 stays open for Windows 11 ARM64.

**Pull one card at a time.** Take the first ready P0; skip external blockers, never their checks. Move its row to In progress, then record the checks, revision or working tree, result and limits before moving to Done. Source completion is not release sign-off. Apply the [definition of done](../roadmap.md#definition-of-done) to every change. Cards do not authorize remote runs, paid inference, tags, commits or publication.

| State | Core card (P0) | Needs / unblock condition |
| --- | --- | --- |
| Done in working tree | [OT-Core-11 · Installer and release instructions](#ot-core-11) | Include with the candidate files |
| Done in working tree | [OT-Core-10 · Candidate toolchain and native drivers](#ot-core-10) | Local contracts and workflow lint only |
| Done in working tree | [OT-Core-12 · Defaults and account upgrades](#ot-core-12) | OT-Core-07 source fixtures |
| Blocked | [OT-Core-06 · Windows ARM64](#ot-core-06--cross-platform-native-acceptance-matrix) | Windows 11 Arm with local Linux Arm Docker; historical matrix 5/6 |
| Frozen locally | [OT-Core-13 · Freeze the candidate](#ot-core-13) | Done only with a passing OT-Core-13 note on this exact commit |
| Waiting | [OT-Core-16 · Candidate platforms](#ot-core-16) | OT-Core-13; run available rows while OT-Core-06 is blocked |
| Waiting | [OT-Core-17 · Recovery and automation](#ot-core-17) | OT-Core-13 |
| Waiting | [OT-Core-18 · Capacity and outcomes](#ot-core-18) | OT-Core-13 |
| Blocked | [OT-Core-09 · Release evidence](#ot-core-09--release-evidence) | OT-Core-06, OT-Core-16, OT-Core-17, OT-Core-18 |
| Gated | [OT-Core-14 · Verified release draft](#ot-core-14) | OT-Core-09 and explicit tag/build authorization |
| Gated | [OT-Core-15 · Publish and verify](#ot-core-15) | OT-Core-14 and explicit publication approval |
| Done in working tree | [OT-Core-07 · Compatibility](#ot-core-07--cli-and-checkpoint-compatibility), [OT-Core-08 · Guide](#ot-core-08--core-guide) | Include all files in OT-Core-13 |
| Done in source | [OT-Core-01](#ot-core-01--test-change-warnings), [OT-Core-02](#ot-core-02--preserved-regression-runs), [OT-Core-03](#ot-core-03--reproducible-development-profiles), [OT-Core-04](#ot-core-04--medium-and-large-project-benchmarks), [OT-Core-05](#ot-core-05--task-success-repair-and-recovery-metrics) | Earlier evidence below |

## Core release cards

### OT-Core-11

**Reconcile the installer and release instructions.** Make the [release checklist](../roadmap.md#verification-and-release-checklist) agree with the [installation guide](installation.md#prebuilt-binaries) and [release workflow](../.github/workflows/release.yml). This is a runbook change, not a version bump.

- [x] Verify both README installer URLs use the published tag. Explain why the development download path rejects unattested v0.0.11; keep verification mandatory.
- [x] Distinguish candidate-branch CI from the matching protected tag build. Check the version fields against the workflow and specify how to verify the exact nine files, stop promotion on mismatch and retain the prior release.

**Done in working tree, 2026-12-16.** The [release checklist](../roadmap.md#verification-and-release-checklist) now pins installer-script updates to authorized releases, states that the [release workflow](../.github/workflows/release.yml) runs only on the matching protected version tag and describes the workflow's pre-build reference checks. README install commands, the guide and both installer scripts stay pinned to v0.0.11; the development download path still requires attestation verification, so an unattested v0.0.11 download still fails with guidance toward the tag-pinned installer. Documentation only: no version fields, workflow or installer logic changed. Checked internal links and headings; tag dispatch and public download behavior stay unverified until the release gates run.

### OT-Core-10

**Separate historical reproduction from candidate validation.** Trace `native-hosted.yml`, `native-self-hosted.yml`, `tests/hosted.py`, `tests/self_hosted.py` and the [local guide](native-acceptance.md). Bind the candidate path to a reviewed full SHA and its `rust-toolchain.toml`, not a version reported by the binary under test. Keep runner and dispatch restrictions.

- [x] Reproduce `db9d966` with Rust 1.99.1 in contract fixtures; exercise a distinct candidate with its pinned compiler, including Windows x64 emulation. No per-release edits to multiple hard-coded pins.
- [x] `python -B tests/test_native.py` accepts matching pairs and rejects swapped SHA/compiler, dirty trees, wrong architectures, failed exits and host-only reports offered as full. Validate changed workflows and document both invocations. Contract tests give no platform credit.

**Done in working tree, 2026-12-16, based on `c53c626`.** [Candidate and historical invocations](native-acceptance.md#reviewed-candidate-or-historical-reproduction). Hosted runs compare the requested SHA with `ONETOOL_NATIVE_CANDIDATE_SHA` before checkout; self-hosted runs still require the protected main dispatch pinned by `ONETOOL_NATIVE_SHA`. The old validator rejected a matching Windows Arm x64-emulation fixture. The same fixture now passes using `c53c626`’s committed Rust 1.100.1 pin; only `db9d966` uses the 1.99.1 exception.

Windows x64, Python 3.15.2: `python -B tests/test_native.py` passed 37/37, including mismatched reviews, malformed pins, swapped compilers, dirty trees, architecture, process exit, digest and scope rejection. `actionlint -config-file .github/actionlint.yaml .github/workflows/native-hosted.yml .github/workflows/native-self-hosted.yml` passed with v1.7.12. Local contracts and static workflow validation only; no dispatch, Docker or new platform evidence. OT-Core-06 remains blocked.

### OT-Core-12

**Verify upgrade defaults and account migration separately.** Cover `startup::validate`, mode validation and the [account storage contract](../SECURITY.md#what-stays-on-disk) with temporary profiles and a controlled keychain, never a real login.

- [x] Test implicit synchronized edit/ask, explicit auto and publication policies, isolated sessions, saved v1–v3 modes and incompatible overrides. Verify unattended approval exits 3 without writing or draining the next prompt.
- [x] Test migration and reopening, unavailable keychain and warning frequency, missing key, failed persistence and logout ordering. Assert no lost prior record or private values in diagnostics. Document how account rollback differs from session rollback.

**Done in working tree, 2026-12-16, based on `c53c626`.** [Startup tests](../src/session/startup/tests.rs) check defaults, policies and unchanged v1–v3 checkpoints on invalid overrides. [Account tests](../src/auth/storage/tests.rs) reproduced three warnings instead of one and a leftover new key after a rejected migration. Reads and saves now share a single warning. A failed write attempts to discard only a fresh key; logout removes the previous key only after successful revocation and local replacement. [Account vs. session rollback](compatibility.md#roll-back-on-a-copy).

Windows x64, Rust 1.100.1: `cargo test --offline --locked -j 1 --bin onetool -- auth:: session::startup:: acceptance::workflow::modes:: exit_contract_approval_stops_queue_and_rechecks_on_resume open_stdin_holds_edit_until_review_and_preserves_unrelated_changes automation_jsonl_resume_keeps_task_order_and_holds_approval --test-threads=1` passed 18/18 (237 filtered), including exit 3 without publication or queue advance. Formatting, Clippy (all targets/features, warnings denied), locked debug build and `--version` passed. Temporary profiles, test vault, simulated revocation statuses, loopback CLI and offline Linux amd64 Docker (observed 1 CPU / 1 GiB). No live OAuth, OS keychain or release qualification.

### OT-Core-13

**Freeze a reproducible candidate.** On an authorized release branch, reconcile Cargo, lockfile, both installers, README, change notes and version links. Include the default mode, account migration, old-tool compatibility and known limits in the upgrade notice.

- **Source check:** A clean checkout contains the reviewed README, roadmap, Kanban, `docs/compatibility.md`, `tests/compatibility.ps1` and `tests/compatibility/roundtrip.rs`. No local-only inputs are needed to reproduce the checks.
- **Qualification check:** Record the full SHA, compiler, lockfile digest and image pins. Follow the [release checklist](../roadmap.md#verification-and-release-checklist); require formatting, locked serial tests, Clippy, dependency policy and release build to pass. A changed candidate needs fresh evidence.

**Local preflight only, 2026-12-16.** The [upgrade notice](../CHANGELOG.md#010---release-candidate) is ready. On the modified `main` working tree based on `c53c626`, the manifest, lockfile, both installers, installer tests, README and current release links agree on v0.0.11. The four upgrade links resolve. Rust 1.100.1 formatting, Clippy with warnings denied, `cargo-deny 0.22.3` with cached advisories and the locked offline release build passed. The executable reports `onetool 0.0.11`, not a v0.1.0 candidate.

**Local freeze, 2026-12-16.** `release/v0.1.0` includes the compatibility guide, both compatibility fixtures, [account](../src/auth/storage/tests.rs) and [startup](../src/session/startup/tests.rs) tests. Installer tests and scripts target v0.1.0; the upgrade baseline remains v0.0.11. To avoid changing the tested commit, read the final OT-Core-13 result and full revision with `git notes --ref=ot-core-13 show HEAD` on the local candidate. Missing or nonmatching evidence means not qualified. This does not sign off the platform matrix or publication.

### OT-Core-16

**Run the final native matrix.** Collect a separate full [native report](native-acceptance.md) per environment at OT-Core-13. The historical matrix is diagnostic only.

- [ ] Cover Linux x64/Arm64, Intel/Apple Silicon macOS, Windows x64 and Windows 11 Arm with the x64 binary under emulation. Record host, binary, engine and image architectures separately.
- [ ] All six reports match the clean SHA, toolchain, binary digest and successful installer, CLI and Docker checks with exit zero. Missing, simulated, partial and wrong-revision rows stay open.

### OT-Core-17

**Prove upgrade, interruption and rollback on the candidate.** Run the [compatibility checks](compatibility.md#reproduce-the-checks) on isolated copies, including `tests/automation.ps1 -ExitCriteria`.

- [ ] v0.0.11 v1/v2/v3 sessions resume to task 2 with saved policies and tools. Version 255 is refused byte-for-byte unchanged. v0.0.11 reads task 1 from an independent pre-upgrade backup, not upgraded state.
- [ ] Validate JSON/JSONL, pending delivery, approval holds, interrupted publication and conflict recovery. Record suite counts and prove completed work is not replayed and concurrent edits survive.

### OT-Core-18

**Reproduce capacity and task outcomes.** Run [scale](benchmarks.md#run-and-check) and [scripted outcomes](outcomes.md#run-from-the-repository-root) separately, with five warm samples each and no concurrent builds or Docker jobs.

- [ ] Archive environment and workload identities, raw measurements and budget verdict. Medium/large medians are at most 7/12 seconds on comparable hardware; every memory and disk check passes. Over-limit imports are rejected. Do not claim p95 from five samples.
- [ ] Record all nine scripted cases per round, including failures and unavailable checks. Require zero false passes or unauthorized writes and all interruption cases recovered. Report fixture success separately from task success and live performance.

### OT-Core-14

**Prepare an attested draft, not a public release.** After sign-off and authorization, verify the protected annotated version tag resolves to the qualified commit. Dispatch the release workflow on that tag only.

- [ ] Each of the five tested native binaries matches its build digest and verifies against the expected repository, workflow and tag. Use the exact outputs, not local rebuilds or matrix binaries.
- [ ] Download the draft's five binaries, two installers, `LICENSE` and `SHA256SUMS`. Compare scripts and license to committed bytes, validate checksums, test installers on matching platforms and record the manifest digest. Any discrepancy blocks publication. Verify committed bytes with `git cat-file blob` and `git hash-object --no-filters`; `git archive` once converted `LICENSE` line endings on Windows packaging.

### OT-Core-15

**Publish the approved draft and check the user path.** With explicit authorization, publish only the verified draft, support matrix, limitations and upgrade/rollback guide.

- [ ] Re-download all nine public files and compare with OT-Core-14. Verify attestations, both tag-pinned script URLs, fresh installation and `--version`. Keep the old tag and instructions usable if any check fails.
- [ ] Only after public verification and approval, promote the qualified revision, confirm README links and record the public tag, SHA, manifest and checks. Mark the milestone shipped and advance the board.

## Reliability and evaluation

### OT-Qual-01

**Produce dated, dispositioned quality audits.** Reconcile the previous [quality report](../QUALITY_REPORT.md) with the current tree: resolved items (Rust 1.100.1, `cargo deny`, `src/limits.rs`, bilingual routing, installer attestation guidance) are recorded, not re-claimed. Measure real coverage with `tests/coverage.sh`; attribute subprocess gaps before chasing them.

- [x] Every recommendation carries a disposition with dated evidence, including the `run_session`, `task`, `fit_history` and `verify_answer` findings and the `startup.rs` default decision. Superseded items stay discoverable.
- [x] Record unexercised startup, memory, budget/config and automation-export paths with in-process tests where practical. No percentage goal replaces the report's observable criteria.

**Done in source, 2026-12-19, based on `f9371c3`.** [Section 9 of the quality report](../QUALITY_REPORT.md#9-dispositions-2026-12-19) gives each issue, trace and remaining action-plan item a disposition with file evidence. Sections 1–8 are unchanged and not rescored.

- **Resolved:** issues 1, 2, 5, 7, 8, 9 and 10.
- **Partly resolved:** issue 4 (documented limits are named and tested; internal byte caps and the `apply_patch` limits are still inline) and issue 6 (no Windows ACL, no plaintext opt-in).
- **Open, in scope for [OT-Qual-03](#ot-qual-03):** the four long functions, now 213, 125, 147 and 149 lines. The three-place default policy is a candidate for the same card. The `edit`/`ask` default itself is kept and pinned by the OT-Qual-02 test.
- **Open, no card:** duplicated subprocess builders, the website upgrade spike, the github-setup Python floor and a library crate.
- **Not re-checked:** the currency table.

Issue 10 was a real gap: on Windows, acceptance child processes exited without writing coverage. `c53c626` fixed it with `flush_coverage`. Separately, today's `tests/coverage.sh` report listed 100 extra files at 0%. They came from a leftover 2026-12-16 instrumented test binary in `target/llvm-cov-target`, which `cargo llvm-cov clean --workspace` does not remove. Without it, production files measure 93.6% line coverage and the four files 92–99%. Four in-process tests cover the remaining practical refusal branches, and a focused coverage run confirms each named line:

- `startup_refusals_leave_checkpoints_unchanged`
- `project_config_resumes_only_from_the_bound_directory`
- `markdown_marks_missing_evidence_unavailable`
- `memory_refusals_and_unbound_sessions_send_nothing`

The report lists the lines still unexercised and why: `writeln!` error returns, a size cap other limits keep out of reach, and memory paths that need the process working directory inside a project. Windows / Rust 1.100.1 / cargo-llvm-cov 0.9.1: both coverage runs passed 272+1+2 tests; the script exits 1 only on its uncovered-line target. With the new tests: full serial suite 276+1+2 passed, formatting and Clippy with warnings denied clean.

### OT-Qual-02

**Document a behavior matrix for defaults and modes.** Cover synchronized/isolated, v1–v3 resume, explicit `--publish` without mode, non-interactive approval holds, exit codes and queue draining. Keep the [compatibility contract](compatibility.md) as the user-facing copy and cite it from the README.

- [x] CLI, help, README, guide and schema strings agree; limits, modes and codes are consistent with tests. A reviewer can predict behavior from the table without reading code.
- [x] Add regression coverage for newly pinned combinations, preserving exit code, schema and checkpoint contracts. Record the invariant the matrix protects.

**Done in source, 2026-12-19, based on `de7949b`.** [Defaults, modes and exit codes](compatibility.md#defaults-modes-and-exit-codes) lists 19 new-session and 14 resume rows: mode, policy, whether edits reach the directory, whether the prompt stays open and the exit code. The README cites it. [`documented_defaults_modes_and_exit_codes_match_startup`](../src/session/startup/tests.rs) parses both tables and runs each row through argument parsing, checkpoint opening, `startup::validate` and, for a policy change on an isolated checkpoint, `resume_work`, on v1–v3 checkpoints including held edits. Invariant checked against the code: each row's mode, policy, isolation and whether the prompt opens; refusals exit 2 only for a parser flag conflict, 3 for an unattended `ask` hold and 1 otherwise. The write-back column and the "0, or 3" exit are restated in the test from mode, policy and isolation, not observed; the run-time exit 3 is covered by [`exit_contract_approval_stops_queue_and_rechecks_on_resume`](../src/acceptance/workflow/exits.rs). Each refusal's message was checked once by hand against the table's reason; the test checks codes, not wording. Help text for `--mode`, `--publish` and `--non-interactive` and the result schema's `publication` values were read by hand and agree with the table; no test checks them. Windows / Rust 1.100.1: `cargo test --locked --bin onetool session::startup::` passed 3/3; full serial suite 272+1+2 passed, formatting and Clippy with warnings denied clean. Startup only: run-time holds, queue draining after delivery and JSONL events stay covered by the [mode](../src/acceptance/workflow/modes.rs) and [exit](../src/acceptance/workflow/exits.rs) acceptance tests. No behavior changed.

### OT-Qual-03

**Sequence orchestration decomposition.** Map callers and tests around `session.rs`, `workflow.rs`, `startup.rs` and their neighboring modules before moving code. Extract narrowly scoped units behavior-preserving; do not split for line counts.

- [x] Each step keeps build, serial locked tests, Clippy and the release build green, with a per-step check and rollback. Existing CLI, checkpoint and machine-output contracts are unchanged.
- [x] Record moved symbols, remaining coupling and follow-up extraction candidates with evidence.

**Done in source, 2026-12-20, based on `20f80cc`.** A caller and test map came first: `run_session` is called from `cli::run`, `task` from `Session::drain`, `verify_answer` from `task`, and `fit_history` from `request` and `manual_compact`. Acceptance tests reach all four through the CLI. Four extractions, one local commit each, so each step reverts on its own. Moved error and progress strings, and the sandbox tool description, match `20f80cc` byte for byte (compared with `grep -o` and a moved-line diff); each new unit has a direct test.

| Step | Moved to | From | Test |
|---|---|---|---|
| 1 | `summary_request` | `fit_history`: trimming the summarizer request to the budget | [`summary_request_cuts_the_middle_until_the_serialized_request_fits`](../src/session/compact.rs), the first test of `compaction request cannot fit` |
| 2 | `not_verified` | `verify_answer`: the answer for a failure that is not repaired | [`unrepaired_answers_name_the_failure_and_the_next_step`](../src/session/workflow/tests.rs) |
| 3 | `turn_label` | `task`: the turn label and the `--turns` refusal | [`turn_cap_counts_only_this_invocation`](../src/session/tests.rs) |
| 4 | `Session::start` in `startup.rs` | `run_session`: building a new checkpoint (version 3 for working modes, policy, baseline, sandbox description) | [`new_checkpoints_take_mode_policy_and_sandbox_from_startup`](../src/session/startup/tests.rs) |

Lengths by brace matching now: `run_session` 203, `task` 112, `fit_history` 134, `verify_answer` 136. They were not the goal.

Remaining coupling and follow-up candidates, none started:

- `verify_answer` failure selection (`src/session/workflow.rs:730-766`) borrows plan fields while repair bookkeeping later updates others (the "Field borrow" comment). An extraction must return owned evidence and keep the regression, ordinary, milestone order that `min_by_key` ties depend on.
- The model request in `task` (`src/session.rs:280`) joins workflow instructions, memory, `AGENTS.md` guidance and budget checks inside one progress watch.
- `run_session`'s two `repl::Event::Resume` arms (`src/session.rs:707`, `:807`) look alike but differ: the second also refuses a different `--publish` policy and mode. Merging them would change behavior.
- `fit_history` still chooses the kept suffix (`src/session/compact.rs:104`) and archives, swaps and restores history in one ordered block (`:189`); that order is the failed-save contract.
- The default policy lives in three places: `Policy`'s `#[default] Always` (`src/session/publication.rs:13`), which older checkpoints also read through serde, `Session::new` (`src/session.rs:143`) and `WorkingMode::default_policy` (`src/session/mode.rs:42`), which `startup::validate` applies. The OT-Qual-02 test pins the outcome. The two sandbox tool descriptions sit in `Session::new` and `Session::start`.

Two test-harness faults surfaced during the run, each fixed in its own commit. A port probe from the agent control plane running on this machine (a TLS hello, then an empty connection) took the fake model server's first connection, so 16 acceptance tests failed with `unexpected end of file`; `coding_workflow` failed the same way on unchanged `20f80cc`. The loopback servers in `src/acceptance.rs` and the `src/api.rs` tests now skip connections that send no HTTP request, tested by `loopback_provider_ignores_port_probes`. Separately, `tests/compatibility.ps1` had not copied `docs/compatibility.md`, which the OT-Qual-02 test reads, so its candidate tree failed to compile, presumably since `f9371c3` added that read (not rerun there).

Windows 11 / Rust 1.100.1 / Linux Docker 29.10.1, per step: formatting, Clippy with warnings denied, `cargo build --release --locked` and the full serial suite passed (step 4: 281+1+2). `tests/compatibility.ps1` passed seed, upgrade and rollback after the last step, in one run. Its v0.0.11 tree keeps the old loopback server, so the seed and rollback stages can still fail on a port probe; rerun before debugging an `unexpected end of file` there. No CLI, checkpoint or machine-output change.

### OT-Qual-04

**Finish the coupled orchestration splits that OT-Qual-03 left open.** Start from the [OT-Qual-03 candidates](#ot-qual-03): failure selection in `verify_answer`, the model request in `task`, the two resume arms in `run_session`, the kept-suffix choice in `fit_history`, and the three default-policy sources. Keep the same rule: extract only what reads better alone, and record why a candidate stays.

- [x] Each extraction keeps the build, the serial locked tests, Clippy, the release build and `tests/compatibility.ps1` green, one revertible step at a time. Failure ordering, the archive-then-save order in compaction and the second resume arm's `--publish` and mode refusals are unchanged and tested.
- [x] The default publication policy has one source, or the card records why each remaining place must stay. The OT-Qual-02 matrix test still passes unchanged.

**Done in source, 2026-12-20, based on `bbfffb6`.** Five steps, one local commit each, so each step reverts on its own. Moved code keeps its logic: in a coloured moved-line diff of each step commit, the only unmoved code lines are the new call sites, plan fields and captured locals turned into parameters, `Ok(..)` returns and the new tests. Tests that pin existing behavior came before or with each move.

| Step | Change | Test |
|---|---|---|
| 1 | `Session::new` takes `Policy::default()`; comments say why `WorkingMode::default_policy` stays apart | [`an_omitted_policy_reads_back_as_the_new_session_policy`](../src/session/tests.rs); [`compaction_archives_before_saving_and_rolls_back_a_failed_save`](../src/session/tests.rs) for the automatic path, beside the manual [`manual_compact_cancellation_and_failed_save_preserve_history`](../src/session/compact.rs) |
| 2 | `kept_suffix` from `fit_history` | [`kept_suffix_keeps_whole_newest_groups_and_stops_at_the_first_too_large`](../src/session/compact.rs) |
| 3 | `select_failure` from `verify_answer`, taking the plan fields it reads | [`failure_selection_puts_blockers_then_repairs_first_and_breaks_ties_in_order`](../src/session/workflow/tests.rs), including a new failure ahead of a pre-existing one (added in a later test commit; it fails when either pre-existing key is inverted) |
| 4 | `Session::check_switch` from the second `Resume` arm in `run_session` | [`resume_from_the_prompt_refuses_another_policy_then_another_mode`](../src/session/tests.rs), the first test of the `--publish` refusal; the `--mode` acceptance test goes through the first arm |
| 5 | `Session::model_request` from `task`; the caps check and send stay in the same progress watch | [`model_request_fits_history_to_the_budget_left_after_the_workflow`](../src/session/tests.rs), which fails when the reserved workflow bytes are not subtracted |

Lengths by the same brace matching: `run_session` 199 (was 203), `task` 99 (112), `fit_history` 124 (134), `verify_answer` 112 (136).

What stays, and why:

- **Two policy defaults, by design.** `Policy`'s `#[default] Always` (`src/session/publication.rs:16`) is the checkpoint format: saving omits `Always` and reading fills the default, so changing it would change what old checkpoints mean. `WorkingMode::default_policy` (`src/session/mode.rs:44`) is the CLI choice for a new session. Sharing one value would let a CLI change rewrite old checkpoints. `Session::new` now uses the first. `documented_defaults_modes_and_exit_codes_match_startup` passes unchanged.
- **The two `Resume` arms** (`src/session.rs:726`, `:826`). On the first, `--publish` may change the saved policy later in `resume_work`; on the second it is refused. Only the four assignments are shared.
- **The archive, swap and restore block** in `fit_history` (`src/session/compact.rs:181`). Its order is the failed-save contract, now tested on both paths.
- **The two sandbox tool descriptions** (`src/session.rs:138`, `src/session/startup.rs:115`) differ in text and are outside this card.

Found and left as is: among current suites, `select_failure` prefers the non-repairable outcome, so a skipped suite is reported ahead of an assertion in another current suite. The step 3 test records that; changing it is a behavior decision for the maintainer.

Windows 11 / Rust 1.100.1 / Linux Docker 29.10.1, per step: formatting, Clippy with warnings denied, `cargo build --release --locked` and the full serial suite passed (step 5: 287+1+2). `tests/compatibility.ps1` passed seed, upgrade and rollback on each of the five step commits (steps 2 to 4 from a scratch worktree at that commit). No CLI, checkpoint or machine-output change.

### OT-Eval-01

**Design, not yet run, the live evaluation suite.** Record the task cohorts, snapshots, prompts, permissions, independent checks, hidden regressions, budgets and report format in `docs/outcomes.md` and the [roadmap](../roadmap.md#quality-metrics). Scripted `outcomes/v1` remains the only runnable harness.

- [ ] An authorized future run can produce one reproducible report without code changes: model identity and settings, fixture revision, environment, per-attempt evidence, warm summaries, unavailable rows and failure accounting.
- [ ] The report distinguishes verified success, first-attempt success, repair outcomes, recovery, regression and unrelated-edit rates, plus calls and tokens per verified success. Scripted and live results are never pooled.

**Designed, 2026-12-20; no model was called.** The [`live/v1` design](outcomes.md#live-evaluation-design-livev1-not-run) and its files in [`tests/live/v1`](../tests/live/v1/manifest.json) fix four tasks: `calculator`, `stats` (with a separate hidden-regression script for `mean`), `offline` and the read-only `architecture` control. The manifest holds prompts, permitted writes, expected verification, held-out checks, budgets, the image and every file's SHA-256. The design also sets a 24-attempt token ceiling, a field-by-field source table and the report format with metric definitions. Each attempt is a one-task session, so the CLI's session counters are the task's. No-progress and recovery cases cannot be induced live; they are reported as unavailable rows. `onetool` source is unchanged. The `.gitattributes` line `tests/live/** -text` keeps the snapshots byte for byte.

The documented container command was run verbatim on scratch copies with the manifest image (Windows 11, Docker 29.10.1). Each start state fails; a correct fix passes the visible tests, held-out checks and the regression script; a correct `median` with a broken `mean` passes the held-out check and fails the regression script.

The first box stays open. The model identifier, calls and retries are only on stderr (`MODEL    {model}`, `MODEL    Session:`), and no test in `src` or `tests` asserts either line. Terminal wording is not a contract, so the procedure has not been shown to extract them. Acceptance tests do assert the `RESULT` (`src/acceptance.rs:819`), `REPAIR` and `SAVED` lines. Closing the gap needs either acceptance assertions on the two `MODEL` lines or a v1 result field. The second box stays open too: the report defines every metric, but recovery is an unavailable row in `live/v1`, and calls per verified success rest on the same unexercised `MODEL    Session:` extraction. Reasoning effort and time to first action are not observable at all; the design records effort as passed by the runner and time to first action as unavailable.

While mapping fields: `publication_status()` can return `pending` and `conflict`, which result v1 does not list. I found no path that emits them: delivery follows publication, and a failed publication returns before `deliver` (`src/session/publication.rs:153-156`).

### OT-Intel-01

**Specify context-retention evaluation.** Define which structured context, map and compaction evidence survives compaction, restart and resume, and which observable behaviors demonstrate retention. Deterministic fixtures stay in scope; no new model tools.

- [x] The evaluation can detect repeated reads of unchanged files, lost constraints, replayed completed work and stale verification evidence. Read-only and synchronized cases are separated.
- [ ] The contract is measurable now with recorded fixtures; every repeated-read is observable in `/history`. Propose engine changes only where a named task fails measurably.

**Specified, 2026-12-21; engine unchanged.** The [`retention/v1` contract](outcomes.md#context-retention-evaluation-retentionv1) lists what survives compaction, restart and resume, and what is sent to the model. Two corrections to the card's premise: the project map is never sent to the model (only `/map` prints it), and the repeat guard resets for every task. The contract also defines four detectors with their evidence and a read-only and a synchronized case for each. New fixtures are in [`retention.rs`](../src/acceptance/workflow/retention.rs): six test-only cases that print `RETENTION` records, and a unit test. They include two negative controls: a host edit before the second read (`repeats: 0`), and 20 rules instead of 32 (`lost: false`). The unit test is a positive control for the replay counter. Replay in synchronized sessions and stale evidence in both modes cite existing tests instead of duplicating them. The stale-evidence tests cover resume and host import but not compaction.

Windows 11, Rust 1.100.1, Docker 29.10.1, scripted: `cargo test --locked --bin onetool -j 1 acceptance::workflow::retention:: -- --test-threads=1` passed 7/7. An uncommitted run with 29 rules (35 notes) also lost the constraint.

The second box stays open, because one of its conditions does not hold. After compaction a repeated read is detectable only by joining `history-N.json` with `state.json`, and `/history` lists just the retained read (`history_reads: 1`). The second named failure: 32 newer prompt lines evict a labelled constraint from recall without any sign on the wire. The scripted summary leaves the constraint out, so this is a structured-recall loss; whether a live summarizer keeps the constraint is not measured. Both are pinned as current behavior. Each has a proposal with a success criterion in the contract, and neither is implemented.

### OT-Intel-02

**Design repair-decision evidence.** Record failure identities per repair round and define decreasing, unchanged and growing sets, plus unavailable-environment handling, within current budget limits. No additional repair rounds without measured benefit.

- [ ] A fixture can present each pattern; counters identify the pattern from saved evidence. False stops and wasted calls are reported per the existing rules.
- [x] Improvement proposals cite baseline metrics, expected effect and evaluation method. Propose an ADR before changing repair budgets or policy defaults.

**Specified, 2026-12-21; engine unchanged.** The [`repairs/v1` contract](outcomes.md#repair-decision-evidence-repairsv1) lists what the checkpoint keeps per round, the six trends, both unavailable-environment paths and the counters. "False stop" already names the no-progress stop on `rerun`, so the simulator's false stop is a premature identity stop there. [`repairs.rs`](../src/acceptance/workflow/repairs.rs) runs seven CLI traces on a three-test Python project. Each trace pauses at the repair cap after every round and classifies the saved rounds with the unit-tested classifier through a test-only accessor in `verify.rs`; production code is unchanged.

Windows 11, Rust 1.100.1, Docker 29.10.1, scripted: `cargo test --locked --bin onetool -j 1 acceptance::workflow::repairs:: -- --test-threads=1` passed 7/7. The decreasing, unchanged and growing traces read as such. An unchanged round before a fix is a premature identity stop. A missing dependency is saved and ends repair; it reads `changed` when the import fails inside one test and `unknown` when the test module cannot load. A check that outlives `--command-seconds` exits 1 and leaves no checks.

The first box stays open, because one of its conditions holds only between rounds. Each pattern is identified from saved evidence only while the trace pauses after every round. A finished session keeps its last round, and every project-changing tool call clears the checks. Three proposals in the contract cite these baselines: a bounded round record, blocked rounds read as unknown, and no policy change before `live/v1` repair outcomes and an ADR. None is implemented, and no ADR location exists yet.

## Later decisions

### OT-Doc-01

**Keep the board actionable.** Move historical OT-Core-06 diagnostics to `docs/native-acceptance.md` evidence sections; keep only current status, blockers and links on the board.

- [ ] Links resolve, headings stay stable and the current state fits one screen. Archived text is preserved.
- [ ] A reader finds active work without reading investigation history. Completed evidence stays reachable from cards.

### OT-Storage-01

**Hold the checkpoint decision until evidence changes.** The [object-store prototype](../src/session/tests/phases/storage/objects.rs) was slower on all Windows profiles. Reconsider only with measured Docker transfer, durability or migration benefits, then via ADR.

- [ ] Any proposal compares against current medians and recovery guarantees on the same workload. No production limit or format change without that evidence.
- [ ] Reclamation stays disabled; deletion is not enabled by routine work.

### OT-Int-01

**Defer integrations until post-Core.** MCP, IDE adapters and reusable skills stay out of v0.1.0. Extend the existing machine-output contracts before new transports; any boundary change requires an ADR.

- [ ] No integration work enters Core cards. Feature requests route to a post-Core card with the required ADR.
- [ ] Re-evaluate only after v0.1.0 and a baseline of measured task outcomes.

## OT-Core-07 · CLI and checkpoint compatibility

**Done in source, 2026-12-16.** [Contract and reproduction](compatibility.md). Windows 11 x64, Rust 1.100.1, Linux amd64 Docker. The [round trip](../tests/compatibility.ps1) passed all three stages: v0.0.11 (`df4d445`) created synchronized v1/v2/v3 sessions, source based on `c53c626` resumed copies to task 2 with saved tools and policies and rejected version 255 without changing the invalid bytes, then v0.0.11 re-read task 1 from separate backup copies. This does not certify reading upgraded state with an older binary. [Automation](../tests/automation.ps1) with `-ExitCriteria` validated 13 JSON results and 21 JSONL events and passed seven additional checks.

## OT-Core-08 · Core guide

**Done in source, 2026-12-16.** The [guide index](../README.md#documentation) covers setup, configuration, privacy, troubleshooting, review, recovery, benchmarks and upgrades. The example uses explicit edit mode on both builds. Local file and heading links were checked, ten documented commands/options matched CLI help and all three README, limits and tool-schema tests passed. No public release was made.

## OT-Core-09 · Release evidence

**Blocked on OT-Core-06.** The [release criteria](../roadmap.md#v010--core-release) are not met. The following results are for different revisions, not a single release candidate:

- **Platforms:** `db9d966` has 5/6 full passes. [Windows ARM64](native-acceptance.md#finish-the-db9d966-matrix-locally) still needs a matching full report, binary SHA-256 and zero exit. The host-only run on `7a4bd48` cannot substitute.
- **Session recovery:** OT-Core-07 passed on a working tree based on `c53c626`, not the matrix revision. Recheck the [upgrade and rollback cases](compatibility.md#reproduce-the-checks) on the final candidate.
- **Capacity:** The [baseline](benchmarks.md#baseline) used `fe8f41c` and Rust 1.99.1. Repeat the [five-sample budget check](benchmarks.md#run-and-check) on the final candidate without concurrent builds or Docker jobs. Projects over 4,096 files or 8 MiB remain unsupported.

Record the clean candidate SHA and matching platform, recovery and performance evidence together before sign-off. Publish the guide and known limits with the results only as part of an authorized release.

## OT-Core-06 · Cross-Platform Native Acceptance Matrix

**Blocked on Windows 11 ARM64 with local Linux ARM64 Docker.** [Matrix and reproduction](native-acceptance.md). [OneTool CI 49616464532](https://github.com/ersinkoc/OneTool/actions/runs/49616464532) passed 6/6 jobs on 2026-12-15. Only `ci.yml` was dispatched on `verify/core-05-06` at [db9d9668cb51dbcec8ee97fa6e8b4ffb416ddb1c](https://github.com/ersinkoc/OneTool/commit/db9d9668cb51dbcec8ee97fa6e8b4ffb416ddb1c). All five `native/v1` reports matched that clean checkout, Rust 1.99.1 and the expected host and binary architectures (native execution, no WSL). Each CLI result covers one doctor and two prepare tests.

| Native job | Installer | CLI | Docker | Additional checks | CI build SHA-256 |
| --- | --- | --- | --- | --- | --- |
| [Linux x64](https://github.com/ersinkoc/OneTool/actions/runs/49616464532/job/152799671355) | Passed | 3/3 | 3/3 amd64 | Driver 5/5 | `2edb2c7527ea15aaf33d94ce0bb82cf36cbae5ee631623b7f406cf1ee9f2d6ba` |
| [Linux ARM64](https://github.com/ersinkoc/OneTool/actions/runs/49616464532/job/152799670600) | Passed | 3/3 | 3/3 arm64 | Driver 5/5 | `aa97f89de065e386728b1c819697845b0382d600c3d682aac2ab2378e7f6b493` |
| [macOS Intel](https://github.com/ersinkoc/OneTool/actions/runs/49616464532/job/152799670362) | Passed | 3/3 | Not run | Storage and recovery 29/29 | `78cc93cc8bdf2aabd9524dc19ecb5ce7094a88b3a1bafede5013c57eea149f92` |
| [macOS Apple Silicon](https://github.com/ersinkoc/OneTool/actions/runs/49616464532/job/152799670870) | Passed | 3/3 | Not run | Storage and recovery 29/29 | `91b5c1045f5f32493b1afbfcb24485115abc468b09b4767b09786408acb564f6` |
| [Windows x64](https://github.com/ersinkoc/OneTool/actions/runs/49616464532/job/152799670268) | Passed | 3/3 | Not run | Host only | `5fb08b8e6ad0e80862967a959af58ccdcbad77d56d088a0302cf06257fa65cd7` |

Both Linux jobs used Docker 28.0.4 with matching Debian and Rust image architectures. [Workspace checks](https://github.com/ersinkoc/OneTool/actions/runs/49616464532/job/152799669989) passed formatting, Clippy and 241 Rust tests (238 binary + 3 integration, 0 failed or ignored). Do not add repeated platform checks to this total. These hashes identify CI builds, not published binaries.

**Local Windows x64:** [clean db9d966 evidence](https://github.com/ersinkoc/OneTool/commit/9506c69731b9820906f8eca30fac06b7e11af24c) covers both installer shells, CLI 3/3 and Docker 3/3 on Windows 11 with Linux amd64 containers, separately from hosted CI.

**Hosted follow-up (2026-12-15) — 1/3 jobs passed, 4/6 environments now have full evidence.** [Run 49652203859, attempt 1](https://github.com/ersinkoc/OneTool/actions/runs/49652203859) used driver `2a4bfde8501bc09d36304a3c3ca04932f0f36c5b` against the separate `db9d966` candidate. The workflow failed overall. Only the following job supplied a verified report:

- [Apple Silicon](https://github.com/ersinkoc/OneTool/actions/runs/49652203859/job/152927802191): clean `db9d966`, Darwin 24.6.0, native `aarch64-apple-darwin`, Rust 1.99.1, installer passed, CLI 3/3 and Docker 3/3 (Colima/QEMU, Linux arm64 29.5.2, both pinned images). The `native/v1` full report in artifact `16935349323` matched the job log with `native_exit=0` and the Apple Silicon binary hash above. Verified ZIP SHA-256: `057285ce6d32ab4cad970b64f9a35ddd28f0629a772329882896bc249f1c294c`.

In that first follow-up, [Intel macOS](https://github.com/ersinkoc/OneTool/actions/runs/49652203859/job/152927802131) stopped before acceptance because Homebrew had no Docker or QEMU bottles. The [Windows Arm host-only job](https://github.com/ersinkoc/OneTool/actions/runs/49652203859/job/152927801399) exited 1 without identifying the failed phase.

**Hosted follow-up (2026-12-15 UTC) — 5/6 environments now have full evidence for `db9d966`.** [Run 49667683649, attempt 1](https://github.com/ersinkoc/OneTool/actions/runs/49667683649) dispatched `native-hosted.yml` from `main` at driver `a708964d65c43b8e355e928a54b27aaacd98b6e9` with `windows_full=false`. Both jobs below checked out the same candidate `db9d9668cb51dbcec8ee97fa6e8b4ffb416ddb1c` and passed 24/24 driver contract tests. These are separate from acceptance results.

- [Intel macOS — full pass](https://github.com/ersinkoc/OneTool/actions/runs/49667683649/job/152983068418): pinned tools staged, local VM started and removed. Clean Darwin 24.6.0, native `x86_64-apple-darwin`, Rust 1.99.1, installer passed, CLI 3/3 and Docker 3/3 (Linux amd64 29.5.2, both pinned images). Artifact `16943550645` contained one `native.json`; the validated `native/v1` record matched the job log with `native_exit=0` and the Intel binary hash above. Verified ZIP SHA-256: `bb23558fa89829f3c82dccfab01801ba41fdcbe8a73b38a8f8cef02a7b855001`.
- [Windows 11 ARM64 — host-only failure](https://github.com/ersinkoc/OneTool/actions/runs/49667683649/job/152983068684): `tests/native.py --host-only` exited 1 at `installer`. The log did not identify a specific PowerShell version or root cause. CLI was not reached, Docker was not requested, and no accepted report was produced.

**Windows Arm diagnosis (2026-12-16, not acceptance):** [Host probe 49687999494](https://github.com/ersinkoc/OneTool/actions/runs/49687999494/job/153054168992) used driver `cec954b` and candidate `db9d966` on NTFS. PowerShell 7 reported `installer/pwsh/access/delete`, exit 1. The original cleanup could mask a failed move or replacement. A held read handle reproduced the masked error on Windows x64 under both PowerShell 7 and 5.1; the runner log does not establish the lock owner. Test installer changes with the [separate Windows main probe](native-acceptance.md#github-hosted-follow-up-for-db9d966), never as evidence for `db9d966`.

**Windows Arm follow-up (2026-12-16, not acceptance):** [Run 49692244716](https://github.com/ersinkoc/OneTool/actions/runs/49692244716/job/153068606961) checked out `aecf8cd` twice, passed 26 contract tests and stopped at `installer/pwsh/file-lock` (exit 1, no report). The log does not identify the failing operation. On Windows x64, a second reader reproduced a sharing violation in the `changed` fixture's in-place write, not in the normal install. Replacing the staged path with different bytes instead passed `tests/install.ps1` in PowerShell 5.1 and 7, still requiring rejection by the installer. Local `python -B tests/test_native.py`: 27/27; `python -B tests/native.py --expect onetool-windows-x86_64.exe --host-only`: installer and CLI 3/3 passed, dirty working tree, Docker not run. This does not establish the hosted cause or an ARM64 pass.

**Changed-stage investigation (2026-12-16, not acceptance):** [Run 49754518050](https://github.com/ersinkoc/OneTool/actions/runs/49754518050/job/153273901881) at `0825fb4` failed in `installer/pwsh/lock-changed` (exit 1, no artifact). The log does not identify an assertion. On Windows x64 NTFS, deferring deletion of the displaced file with `DeleteOnClose` reproduced `Unexpected staging residue: changed` after correct checksum rejection. Closing the fixture reader immediately after the swap fixed this reproduction in PowerShell 5.1 and 7. Both shells still failed on a missing checksum recheck, wrong rejection, open reader or real residue. Local `python -B tests/test_native.py`: 28/28; `python -B tests/native.py --expect onetool-windows-x86_64.exe --host-only`: installer and CLI 3/3 passed. No ARM64 rerun or Docker evidence.

**Residue check (2026-12-16, local only):** [Run 49758894851](https://github.com/ersinkoc/OneTool/actions/runs/49758894851/job/153288583480) at `a12227d` reached `installer/pwsh/lock-changed-residue` (exit 1, no artifact). On Windows x64 NTFS the old check reported the same phase for deferred deletion and a real leftover; the hosted cause is undetermined. In PowerShell 5.1 and 7 the new observer passed only after the external reader closed and a fresh scan was clean. Both rejected a persistent lock, hidden leftover, extra directory, modified destination, omitted checksum recheck and omitted cleanup. Local `python -B tests/test_native.py`: 28/28; `python -B tests/native.py --expect onetool-windows-x86_64.exe --host-only`: installer passed, CLI 3/3. No new ARM64 evidence.

**Readable residue (2026-12-16, local only):** [Run 49766969453](https://github.com/ersinkoc/OneTool/actions/runs/49766969453/job/153315760492) at `3cb0612` reported `installer/pwsh/lock-changed-leftover` (exit 1, no artifact). It did not retain the file's identity. In Windows x64 NTFS probes on PowerShell 5.1 and 7, replacing an active executable without a backup left a readable file matching the displaced executable's SHA-256; replacing an idle one did not. An explicit, verified backup in the private fixture root kept the destination clean. The observer still rejects every readable extra. This reproduces a mechanism, not proof of the historical ARM64 cause or acceptance.

**Windows ARM64 host check (2026-12-16, separate revision):** [Run 49778128964, attempt 1](https://github.com/ersinkoc/OneTool/actions/runs/49778128964/job/153354017666) tested clean `7a4bd48cce083feda1d90ff80c8db8359f0a7990` on Windows 11 ARM64 (build 26200) under x64 emulation. Contracts 29/29, both PowerShell installers and CLI 3/3 passed. Artifact `16989488444` matched GitHub's archive SHA-256 `6d38e40d3fb3c22f34275e254ea156cf04a0e75b59f1e5b6c56eddc947a3c6eb`. `native.json` passed `validate_host` and matched the job log with `native_exit=0`. This is `scope: host`, `docker: not_run`, not full acceptance for `db9d966`.

**Passive capability probe (2026-12-16, not acceptance):** [Run 49792098829, attempt 1](https://github.com/ersinkoc/OneTool/actions/runs/49792098829/job/153402037344) passed the [diagnostic](native-acceptance.md#windows-arm64-capability-probe) on Windows 11 ARM64 build 26200. The single `windows-arm64-probe/v1` record matched `d61dcf8f2fd25459356182e0d87ca5254a5daa5c` and reported `acceptance: not_run`. WSL and Virtual Machine Platform were enabled, but the runner had no registered WSL2 distribution, Docker CLI or detected engine pipes. The hypervisor was present; firmware virtualization, VM monitor and SLAT flags were false. These observations do not establish whether nested virtualization works. Full coverage remains **5/6**.

Local Windows x64 checks passed: PowerShell 7.7.0 `pwsh -NoProfile -File ./tests/windows-arm64-probe.tests.ps1` with synthetic observations, `python -B tests/test_native.py` 29/29 and actionlint 1.7.12.

**Probe regression checks (2026-12-16, local only):** The PowerShell contract reproduced a report with more free memory than total when both values were strings. It now passes on Windows x64, rejecting nonnumeric memory and fractional CPU counts and reporting missing feature state or invalid disk data as `null` without losing other observations. No new platform evidence.

**Windows ARM64 full attempt (2026-12-16, blocked before acceptance):** [Run 49817211449, attempt 1](https://github.com/ersinkoc/OneTool/actions/runs/49817211449/job/153489606493) used driver `9f1a986` and candidate `db9d966`. All 32 contract tests passed, but `docker/context/not-found` stopped the collector at `docker context inspect` (exit 1, no report or artifact). The runner could not launch the Docker CLI, so the engine was never queried. The [earlier WinError 2](https://github.com/ersinkoc/OneTool/actions/runs/49811598695/job/153469830173) did not identify the missing file.

**Remaining coverage (5/6):** [Run locally on Windows 11 ARM64](native-acceptance.md#finish-the-db9d966-matrix-locally) with a working Docker CLI, a local `linux/arm64` engine and both pinned ARM64 images. Retry hosted full acceptance only when the runner provides the CLI and engine. Require a validated `native/v1` full report for clean `db9d966` with x64 emulation, successful installer, CLI and Docker checks, a matching binary hash and exit zero. A host-only pass cannot close this card.

**Readiness check (2026-12-15):** `main` at `70807a8` was unprotected. The public, personally owned repository had no registered runners, `native-acceptance` environment, `ONETOOL_NATIVE_SHA` pin or deployed manual workflow. The draft's restricted group cannot be provisioned by this personal repository alone. Use [local runs at the original SHA](native-acceptance.md#finish-the-db9d966-matrix-locally). `python -B tests/test_native.py` passed 12/12 locally on Windows x64; no new target results.

**GitHub-hosted preparation (2026-12-15, not platform evidence):** [Manual follow-up](native-acceptance.md#github-hosted-follow-up-for-db9d966) targets the unchanged `db9d966` candidate. Both Mac rows request full local Docker via Colima/QEMU. The stock Windows 11 Arm image omits Docker; its x64 emulation probe is host-only, not a substitute for the full check. On Windows x64, `python -B tests/test_native.py HostedTests` passed 4/4 (included in `python -B tests/test_native.py` 18/18); actionlint 1.7.12 passed. After the hosted run, `python -B tests/test_native.py` passed 19/19 locally, including the new failure-stage diagnostic test. The diagnostic was not in the dispatched workflow.

**Earlier local evidence** (working tree over af33402, not the clean CI checkout):

- Windows 11 x64 build 26300: `python -B tests/native.py --expect onetool-windows-x86_64.exe` exited 0. Installer passed on PowerShell 7.7.0 and Windows PowerShell 5.1.26100.10068 after explicitly loading the built-in Utility module in the 5.1 test. CLI 3/3 and Docker 3/3 passed (29.10.1 linux/amd64, both images amd64). Binary SHA-256 `71f9b8270cb14bc9174e8cdde19d20bd530b95b10f60632713e30ed1279bbcf9`.
- Ubuntu WSL2 x86_64, supplemental only: `python3 -B tests/native.py --host-only` passed the Unix installer and 3/3 CLI tests. Full invocation exited 1 with Docker unavailable (no integration in this distro); no Docker tests counted. Binary SHA-256 `32048a99c869d72e9630c76492228a5745d593635267b4136481c98b181cd791`.
- `python -B tests/test_native.py` (Windows) and `python3 -B tests/test_native.py` (WSL): same 5 contract tests passed on each. A truncated test summary was accepted before tightening the parser; the regression test now rejects it. A wrong expected macOS asset on Windows exited 1 before build. Local YAML parsing and the five runner/asset pairs matched the release workflow. The native Linux asset guard rejected WSL before building (exit 1).

## OT-Core-05 · Task Success, Repair and Recovery Metrics

**Verified in source.** [Scripted outcomes/v1](outcomes.md), Windows 11 x64, Rust 1.99.1, PowerShell 7.7.0 (process-local Cargo and rustc aliases), offline Docker 29.10.1 linux/amd64. Local changes over af33402; workload SHA-256 `296BB1A4565C348D6D17595C7AD7170054FDC1C7487462EA970523C17AAA34FB`. No live model or native Linux/macOS host evaluation.

- `./tests/quality.ps1 -Suite outcomes -Samples 5`: 57 JSON lines, 54/54 fixture checks passed. All six rounds produced the same outcomes. Including round zero: 12/24 verified, 6/24 first try, 6 failed, 6 unavailable. 6/12 failed repairs, 6/12 no-progress stops, 0/6 false stops on valid reruns, 18/18 recoveries. No missing checkable evidence or usage. Synthetic input/output/cached: 81,444/2,772/33,792; 7,018 tokens per verified success. Warm only: 10/20 verified, 5/10 failed repairs, 5/10 stops, 15/15 recoveries. Five warm timings per case do not support p95.
- `cargo test --locked -j 1 --bin onetool -- calculator_repair_passes missing_offline_dependency architecture_question_requires later_edit_invalidates repair_survives_interruption equivalent_reads_ task_status_survives_conflict retries_compaction_and_delivery --test-threads=1 --nocapture`: 9 passed. The [outcomes contract](../tests/outcomes.tests.ps1) caught the omitted failed repair in the checkable denominator. It passed after correction, as did `./tests/compare-timing.tests.ps1` and `./tests/scale.tests.ps1`.
- `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets --all-features -j 1 -- -D warnings` and `cargo build --locked -j 1` passed. `cargo test --locked --workspace --all-targets --all-features -j 1 -- --test-threads=1`: 236 binary (including the nine focused tests) + 3 integration passed, 0 failed or ignored.

## OT-Core-04 · Medium and Large Project Benchmarks

**Verified in source.** Windows 11 x64, Rust 1.99.1, PowerShell 7.7.0 (process-local Cargo and rustc aliases), offline Docker 29.10.1 linux/amd64. [Method, baseline variance and budgets](benchmarks.md). No runtime limit changes, live model calls or native Linux/macOS host measurements.

- `cargo test --locked --bin onetool -j 1 -- session::tests::phases::scale:: --test-threads=1 --nocapture`: 4 passed, including rejection of both [experimental trees](../src/session/tests/phases/scale.rs) and independent file and byte overflow cases. `./tests/scale.tests.ps1` and `./tests/compare-timing.tests.ps1` passed.
- `./tests/quality.ps1 -Suite scale -Samples 5`: 48/48 baseline attempts across four batches. After freezing limits, 12/12 separate attempts passed; `./tests/check-scale.ps1 -Report $path` reported no overruns. Medium / large holdout warm medians: 5.045 / 10.599 s. Maxima (bytes): host 26,320,896 / 70,098,944; container 19,116,032 / 38,658,048; retained 8,507,655 / 34,017,543; written 14,186,097 / 56,702,577. Five warm holdout samples per case do not support p95.
- `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets --all-features -j 1 -- -D warnings`, `cargo build --locked` passed. `cargo test --locked --workspace --all-targets --all-features -j 1 -- --test-threads=1`: 235 binary + 3 integration tests passed, 0 failed or ignored. Includes the four focused tests.

## OT-Core-03 · Reproducible Development Profiles

**Verified in source.** Windows 11 x64, Rust 1.99.1, PowerShell 7.7.0, Docker 29.10.1 (offline Linux amd64). [Docker tests](../src/project/prepare/tests.rs) checked Rust/Cargo 1.99.1, GCC 12.2.0 and Python 3.11.2. Both sample suites failed for missing sources before staging and passed in fresh offline checks after export and re-import. The [CLI tests](../tests/prepare.rs) caught an incorrect rejection of valid `../NAME` paths; the fix keeps the sibling-only rule and rejects changed inputs and existing destinations.

- `cargo test --locked --test prepare -j 1 -- --test-threads=1`: 2 passed. `cargo test --locked --bin onetool -j 1 -- project::prepare:: doctor:: --test-threads=1`: 5 passed.
- `cargo test --locked --workspace --all-targets --all-features -j 1 -- --test-threads=1`: 234 passed (231 binary, 1 doctor, 2 prepare), 0 failed or ignored, including the focused tests.
- `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets --all-features -j 1 -- -D warnings` and `cargo build --locked` passed.

Limited to reviewed local source inputs within workspace limits. The fingerprint does not certify resolution or builds. No live model or native Linux/macOS host evaluation.

## OT-Core-02 · Preserved Regression Runs

**Verified in source**, Windows 11 x64, Rust 1.99.1, PowerShell 7.7.0, Docker 29.10.1 (offline Linux, 1 CPU / 1 GiB per coding container). The [CLI reproduction](../src/acceptance/workflow/automation/preserved.rs) originally passed and synced a weakened assertion under `verified`. It now reports the original failure and holds the edit. [Runner cases](../src/session/verify/preserved/tests.rs) cover Rust and Python, isolation, incomplete evidence, timeout and cancellation. The first full run caught an unchanged inline test misclassified after appending an API; fixed selection without changing the existing fixture.

- `cargo test --locked --bin onetool -j 1 -- preserved:: acceptance::coding_workflow --test-threads=1`: 11 passed (10 new). `cargo test --locked --bin onetool -j 1 -- session::verify:: session::workflow:: project::review:: recovery automation:: test_review local_review --test-threads=1`: 52 passed. These sets overlap.
- `cargo test --locked --bin onetool -j 1 -- --test-threads=1`: 229 passed, 0 failed, 0 ignored (434.70 s). `cargo test --locked --test doctor -j 1 -- --test-threads=1`: 1 passed. `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo build --locked` passed.
- Cargo was not on PATH. With `RUSTUP_TOOLCHAIN=1.99.1`, `pwsh -NoProfile -Command 'Set-Alias cargo "$HOME/.cargo/bin/cargo.exe"; & ./tests/automation.ps1 -ExitCriteria'` validated 13 JSON results and 21 JSONL events; 7 additional checks passed.

[Compatibility limits](workspace.md#preserved-test-copies) apply. Cancellation was tested by dropping the running future and closing the shell, not by killing the process. No live model or native Linux/macOS host evaluation.

## OT-Core-01 · Test-change warnings

**Verified in source.** Windows 11 / Rust 1.99.1, offline Linux Docker: `cargo test --locked --bin onetool -j 1 -- project::review:: local_review test_review --test-threads=1` passed 12 focused tests. [Review cases](../src/project/review.rs) cover deleted, replaced and skipped tests, moved and duplicate assertions, path filtering, truncated previews and priority over unavailable scans. The [CLI fixture](../src/acceptance/workflow.rs) checks the warning before approval, refusal without a host write, and private local review after resume. These hints do not rerun the original tests.

## v0.0.11

| Ready | In progress (limit 1) | Done |
| --- | --- | --- |
| — | — | OT-11-13 · [Exit criteria](../CONTRIBUTING.md#focused-acceptance-tests) |
| | | OT-11-12 · [Session configuration](cli.md#session-configuration) |
| | | OT-11-11 · [Local project memory](cli.md#project-memory) |
| | | OT-11-10 · [Task budgets](cli.md#task-budgets) |
| | | OT-11-09 · [Result export](cli.md#export-a-saved-task-result) |
| | | OT-11-08 · [Exit codes and non-interactive sessions](cli.md#exit-codes-and-non-interactive-sessions) |
| | | OT-11-07 · [Terminal output](cli.md#following-a-task) |
| | | OT-11-06 · [JSON and JSONL](cli.md#machine-output) |
| | | OT-11-05 · [Undo and redo previews](cli.md#restore-a-project) |

## OT-11-13 · Exit criteria

**Verified in source.** Windows 11, PowerShell 7.7, Rust 1.99.1 and offline Linux Docker, working tree based on `346bd78`: `pwsh -NoProfile -File ./tests/automation.ps1 -ExitCriteria` validated 8 JSON results and 17 JSONL events, then passed 7 named approval, privacy, recovery and legacy checks. The [open-stdin case](../src/acceptance/workflow/automation/unattended.rs) covers text and JSONL, fresh approval and preserving an unrelated edit through restore. Formatting and Clippy passed. Focused checks only; no live inference, power-loss test or release.

**Separate live smoke check (2026-12-15).** The working-tree debug build (still `0.0.10`) used `gpt-6.3-astra` in a fresh `--isolated --non-interactive --json` session. The model created one synthetic Python test; OneTool independently reported 1 passed, 0 failed, 0 skipped. The v1 result passed schema validation and matched `--export-result json` exactly. Three model attempts, no retries. No project write-back, tag or release.

## OT-11-12 · Session configuration

**Done in source.** [CLI fixtures](../src/acceptance/workflow/config.rs) cover per-field precedence, project opt-in, invalid and linked files, isolated sessions and unchanged trust restrictions. Windows, Rust 1.99.1 and offline Linux Docker: 4 focused tests and all 213 serial tests passed, none skipped. Formatting, Clippy, debug build, session help and conflicting-flag exit passed. No live model call.

## OT-11-11 · Local project memory

**Done in source.** [CLI fixtures](../src/acceptance/workflow/memory.rs) cover explicit edits and recall, cross-session freshness, identical trees at different roots, isolated sessions, named manual checks, request limits, lock contention and invalid or linked records. Windows, Rust 1.99.1 and offline Linux Docker: 7 focused checks and all 209 serial tests passed, none skipped. Formatting, Clippy, debug build, session help and incompatible-flag exit passed. No live model call.

## OT-11-10 · Task budgets

**Done in source.** [CLI fixtures](../src/acceptance/workflow/budgets.rs) cover pause and resume, missing reports, per-task resets, local display and withheld repairs. [Engine tests](../src/session/budget/tests.rs) stop after compaction and preserve usage without partial tool state on timeout in both session types. Windows, Rust 1.99.1 and offline Linux Docker: 11 focused tests and all 204 serial tests passed, none skipped. Formatting, Clippy, debug build, session help and invalid repair limit exit passed. No live model or hour-long timeout run.

## OT-11-09 · Result export

**Done in source.** [Export fixtures](../src/acceptance/workflow/automation/export.rs) compare saved JSON and Markdown with live results, including snapshot, verification, held queues and missing usage. The [restore fixture](../src/acceptance/workflow/restore.rs) rejects a stale answer. Windows, Rust 1.99.1 and offline Linux Docker: 6 focused tests and all 196 serial tests passed, none skipped. [Schema checks](../tests/automation.ps1) validated 8 results and 13 events. Formatting, Clippy, debug build, session help and missing-resume exit passed. No live model call.

## OT-11-08 · Exit behavior

**Done in source.** [CLI fixtures](../src/acceptance/workflow/exits.rs) cover approval stops, non-interactive retries, guarded policy-only recovery, failed checks, missing Docker and conflicts. [Automation tests](../src/acceptance/workflow/automation.rs) pin interruption and default machine-output behavior. Windows, Rust 1.99.1 and offline Linux Docker: 13 focused tests and all 191 serial tests passed, none skipped. Formatting, Clippy, debug build, session help and incompatible-flag exit passed. No live model or manual Ctrl+C test.

## OT-11-07 · Terminal output

**Done in source.** [CLI fixtures](../src/acceptance/workflow/terminal.rs) exercise redirected text, JSON and JSONL, CRLF commands, declining approval, errors and resume. [Renderer tests](../src/progress.rs) cover color suppression and the narrow timer boundary. Windows, Rust 1.99.1 and offline Linux Docker: 7 focused tests and all 184 serial tests passed, none skipped. Formatting, Clippy, debug build, session help and conflicting-flag rejection passed. No manual terminal session.

## OT-11-06 · Session automation output

**Done in source.** [CLI fixtures](../src/acceptance/workflow/automation.rs) cover ordered resume, held approvals, missing versus zero counts and snapshot-specific checks. [Delivery test](../src/session/automation.rs) covers a failed flush and retry. [PowerShell schema check](../tests/automation.ps1) validated 3 redirected results and 9 events offline. Windows, Rust 1.99.1 and Linux Docker: 179 serial tests passed, none skipped. Formatting, Clippy, debug build, session help and empty-input rejection passed.

## OT-11-05 · Guarded undo and redo previews

**Done in source.** [Roadmap §11.1](../roadmap.md#111-working-modes-and-recovery-controls). `/undo N` and `/redo N` show affected paths without writes, approval prompts or model calls. Redo requires matching publication and restore records. Conflicts, partial restores and deletions block the operation. Only `/restore N apply` can request a write.

[CLI tests](../src/acceptance/workflow/restore.rs) and [interruption test](../src/session/publication/restore/tests.rs): 13 focused tests and all 174 serial tests passed on Windows with offline Linux Docker. Formatting, Clippy, debug build and REPL help passed.
