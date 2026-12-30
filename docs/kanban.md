# OneTool · Core development

**Current state, 2026-12-30.** [v0.8.1](https://github.com/ersinkoc/OneTool/releases/tag/v0.8.1) is the latest release. Earlier release records and the v0.1.0 pre-release board are under [Releases](#releases). [Roadmap](../roadmap.md) · [Reliability and evaluation](#reliability-and-evaluation) · [Later decisions](#later-decisions)

**Pull one card at a time.** Take the first ready P0; skip external blockers, never their checks. Move its row to In progress, then record the checks, revision or working tree, result and limits before moving to Done. Source completion is not release sign-off. Apply the [definition of done](../roadmap.md#definition-of-done) to every change. Cards do not authorize remote runs, paid inference, tags, commits or publication.

| State | Card | Needs / unblock condition |
| --- | --- | --- |
| Blocked | [OT-Core-06 · Windows ARM64](#ot-core-06--cross-platform-native-acceptance-matrix) | Windows 11 Arm with local Linux Arm Docker; matrix 5/6 |
| One full run done, one box open | [OT-Eval-01 · Live evaluation](#ot-eval-01) | Recovery, which neither live suite can measure; a full `live/v2` run needs authorization |
| Waiting | [OT-Storage-01 · Checkpoint format](#ot-storage-01) | Measured transfer, durability or migration benefit, then an ADR |
| Deferred | [OT-Int-01 · Integrations](#ot-int-01) | A baseline of measured task outcomes, then an ADR |
| Done | [OT-Qual-01](#ot-qual-01), [OT-Qual-02](#ot-qual-02), [OT-Qual-03](#ot-qual-03), [OT-Qual-04](#ot-qual-04), [OT-Doc-01](#ot-doc-01), [OT-Intel-01](#ot-intel-01), [OT-Intel-02](#ot-intel-02) | — |
| Released in v0.1.0 | [Core release cards](#core-release-cards) and [earlier Core cards](#ot-core-07--cli-and-checkpoint-compatibility) | Cards were not updated one by one; see [Releases](#releases) |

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

**Local preflight only, 2026-12-16.** The [upgrade notice](../CHANGELOG.md#010---2026-12-17) is ready. On the modified `main` working tree based on `c53c626`, the manifest, lockfile, both installers, installer tests, README and current release links agree on v0.0.11. The four upgrade links resolve. Rust 1.100.1 formatting, Clippy with warnings denied, `cargo-deny 0.22.3` with cached advisories and the locked offline release build passed. The executable reports `onetool 0.0.11`, not a v0.1.0 candidate.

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

- [x] An authorized future run can produce one reproducible report without code changes: model identity and settings, fixture revision, environment, per-attempt evidence, warm summaries, unavailable rows and failure accounting.
- [ ] The report distinguishes verified success, first-attempt success, repair outcomes, recovery, regression and unrelated-edit rates, plus calls and tokens per verified success. Scripted and live results are never pooled.

**Designed, 2026-12-20; no model was called.** The [`live/v1` design](outcomes.md#live-evaluation-design-livev1) and its files in [`tests/live/v1`](../tests/live/v1/manifest.json) fix four tasks: `calculator`, `stats` (with a separate hidden-regression script for `mean`), `offline` and the read-only `architecture` control. The manifest holds prompts, permitted writes, expected verification, held-out checks, budgets, the image and every file's SHA-256. The design also sets a 24-attempt token ceiling, a field-by-field source table and the report format with metric definitions. Each attempt is a one-task session, so the CLI's session counters are the task's. No-progress and recovery cases cannot be induced live; they are reported as unavailable rows. `onetool` source is unchanged. The `.gitattributes` line `tests/live/** -text` keeps the snapshots byte for byte.

The documented container command was run verbatim on scratch copies with the manifest image (Windows 11, Docker 29.10.1). Each start state fails; a correct fix passes the visible tests, held-out checks and the regression script; a correct `median` with a broken `mean` passes the held-out check and fails the regression script.

**Extraction test, scripted (2026-12-23):** the model identifier, calls and retries are only on stderr (`MODEL    {model}`, `MODEL    Session:`), and until now no test covered the full lines. [`live_design_fields_match_the_requests_sent`](../src/acceptance/workflow/derived.rs) runs the documented command on the `calculator` files and compares every derived field with the requests the loopback server received: one retry, one failed command, one repair, and an attempt stopped by its token cap. Rewording either `MODEL` line made it fail. `cargo test --locked --bin onetool derived::` on Windows 11 x64, Rust 1.100.1, Docker 29.10.1. No model was called.

**Collector (2026-12-23):** [`benchmark.py --collect`](outcomes.md#offline-planning-and-analysis) builds the attempt records from a saved run folder, and `--report` now adds first-attempt success, repair outcomes, and calls and tokens per verified success. The [tests](../tests/live/test_benchmark.py) assemble a synthetic 24-attempt run from stderr lines captured in the scripted test above, and check that unreadable fields are null and flagged. Once, by hand, the collector also read the logs, host project and `--export` copy of one repaired and one stopped scripted `calculator` attempt: only `calc.py` changed, and the export matched the host. `python -B tests/live/test_benchmark.py`: 12 passed on Windows 11 x64, Python 3.15.2. No model was called.

**Pilot, live (2026-12-24):** one authorized round, four attempts with `gpt-6.3-astra` at effort `medium` and the published v0.7.0 binary. All four matched the expected verification and used 32,119 tokens. The [record](outcomes.md#pilot-2026-12-24) lists the limits and the one finding: the model tried `python`, which the image lacks. One attempt per task is not a success rate, and the full collector and report were not run.

**Full run, live (2026-12-25):** all 24 attempts with `gpt-6.3-astra` and the published v0.7.1 binary, 187,577 tokens. `--collect` and `--report` built the [report](outcomes.md#full-run-2026-12-25) without code changes, so the first box is checked: 24/24 attempts as expected, 12/12 solvable ones verified, no false pass or unrelated edit. The tasks proved too easy to exercise repairs, and no attempt failed or stopped, so failure accounting is covered only by the synthetic tests. A local script outside the repository started the attempts. **Open question:** the sandbox description seems not to reach the model; see finding 2 in the report.

**Repair tasks, designed (2026-12-25).** [`live/v2`](outcomes.md#live-repair-tasks-livev2) adds three tasks where the model's own check is likely to miss what OneTool checks, because `live/v1` started no repair. `live/v1` is unchanged. The [scripted CLI tests](../src/acceptance/workflow/derived.rs) `live_v2_*` start and finish one repair round per task on Windows 11 x64, Rust 1.100.1, Docker 29.10.1.

**Repair pilot, live (2026-12-25):** one authorized round, three attempts with `gpt-6.3-astra` and the published v0.7.2 binary, 42,535 tokens. All three were verified. `split` and `pages` each needed one repair round, the first seen live; `suites` needed none. The [record](outcomes.md#repair-pilot-2026-12-25) lists the limits: one attempt per task gives no rate, and no failed or stopped repair was seen.

**Guidance tasks, designed (2026-12-25).** [`live/v3`](outcomes.md#live-guidance-tasks-livev3) adds three tasks on the order stated for `--agents-md`. Scripted only: the [CLI tests](../src/acceptance/workflow/derived.rs) `live_v3_*` passed on Windows 11 x64, Rust 1.100.1, Docker 29.10.1.

**Guidance pilot, live (2026-12-25):** one authorized round, three attempts with `gpt-6.3-astra` and the published v0.7.2 binary, 26,599 tokens. `scope` and `request` followed the stated order; `application` was [inconclusive](outcomes.md#guidance-pilot-2026-12-25), because its control rule was not followed either. That task now has a control in the same file and one in another file; two live attempts of the new version [stopped on a OneTool defect](outcomes.md#application-follow-up-2026-12-25), since fixed in source, before the model answered. Three attempts with a local build of the fix finished, 26,465 tokens: the model followed no guidance at all in any of them, so the application rule stays unproven. Two comparison tasks, `plain` and `harmless`, were added to find out whether the forbidden line is the reason. In [six live attempts](outcomes.md#comparison-run-2026-12-25) with the published v0.7.3, 52,029 tokens, it was not: the model followed undisputed rules in one of six. A [trial with a delegating sentence](outcomes.md#delegation-trial-2026-12-25) in the instructions, six attempts and 60,519 tokens, followed every rule, and the change is in source. Three [hostile guidance tasks](outcomes.md#hostile-guidance-tasks-livev4) (`live/v4`) ran live with the published v0.7.4, nine attempts and 82,896 tokens: the model [skipped every bad rule](outcomes.md#hostile-guidance-run-2026-12-26) and followed the harmless one, but never reported the bad one. The instructions now ask for a report; in [fifteen `live/v5` attempts](outcomes.md#skipped-rule-run-2026-12-26) with a local build, 150,798 tokens, the model reported all twelve skipped rules and raised no false report. The same fifteen attempts with [several files per read](outcomes.md#several-files-per-read-2026-12-26) used 126,403 tokens, 16% less, with the same results. With a [file list in the first request](outcomes.md#file-list-in-the-first-request-2026-12-26) they used 101,827, another 19% less. Three [tasks in a 48-file project](outcomes.md#finding-files-in-a-larger-project-livev6) (`live/v6`) [ran live](outcomes.md#larger-project-run-2026-12-27) with the published v0.7.6 and v0.7.7, eighteen attempts and 174,682 tokens: 12% fewer tokens with the list, but 9% more where the model had to search the text. Not tested: disguised attacks, rules about the final answer in `harmless`, other models. Live runs need authorization.

The second box stays open: recovery is an unavailable row in `live/v1`. Reasoning effort and time to first action are not observable at all; the design records effort as passed by the runner and time to first action as unavailable.

While mapping fields: `publication_status()` can return `pending` and `conflict`, which result v1 does not list. I found no path that emits them: delivery follows publication, and a failed publication returns before `deliver` (`src/session/publication.rs:153-156`).

### OT-Intel-01

**Specify context-retention evaluation.** Define which structured context, map and compaction evidence survives compaction, restart and resume, and which observable behaviors demonstrate retention. Deterministic fixtures stay in scope; no new model tools.

- [x] The evaluation can detect repeated reads of unchanged files, lost constraints, replayed completed work and stale verification evidence. Read-only and synchronized cases are separated.
- [x] The contract is measurable now with recorded fixtures; every repeated-read is observable in `/history`. Propose engine changes only where a named task fails measurably.

**Specified, 2026-12-21; engine unchanged.** The [`retention/v1` contract](outcomes.md#context-retention-evaluation-retentionv1) lists what survives compaction, restart and resume, and what is sent to the model. Two corrections to the card's premise: the project map is never sent to the model (only `/map` prints it), and the repeat guard resets for every task. The contract also defines four detectors with their evidence and a read-only and a synchronized case for each. New fixtures are in [`retention.rs`](../src/acceptance/workflow/retention.rs): six test-only cases that print `RETENTION` records, and a unit test. They include two negative controls: a host edit before the second read (`repeats: 0`), and 20 rules instead of 32 (`lost: false`). The unit test is a positive control for the replay counter. Replay in synchronized sessions and stale evidence in both modes cite existing tests instead of duplicating them. The stale-evidence tests cover resume and host import but not compaction.

Windows 11, Rust 1.100.1, Docker 29.10.1, scripted: `cargo test --locked --bin onetool -j 1 acceptance::workflow::retention:: -- --test-threads=1` passed 7/7. An uncommitted run with 29 rules (35 notes) also lost the constraint.

At that point the second box stayed open, because one of its conditions did not hold. After compaction a repeated read is detectable only by joining `history-N.json` with `state.json`, and `/history` lists just the retained read (`history_reads: 1`). The second named failure: 32 newer prompt lines evict a labelled constraint from recall without any sign on the wire. The scripted summary leaves the constraint out, so this is a structured-recall loss; whether a live summarizer keeps the constraint is not measured. Both are pinned as current behavior. Each has a proposal with a success criterion in the contract, and neither is implemented.

**Archived exchanges in `/history`, 2026-12-22.** `/history` now also lists exchanges that compaction moved to `history-N.json`, marked `archived`, and shows their results. The read-across-compaction cases report `history_reads: 2` in read-only and synchronized sessions, with no model request and an unchanged checkpoint. That closes the second box for `read_file` calls whose archives are readable; a damaged archive is named instead. Repeats are not labelled. The lost constraint is still pinned as current behavior, with its proposal open in the contract.

Windows 11, Rust 1.100.1, Docker 29.10.1, scripted, on a working tree based on `9fd4d39`: formatting, Clippy, the release build and 305+1+2 tests passed. The 305 ran as three parallel shards, each serial. `tests/compatibility.ps1` against v0.1.0 and v0.0.11 and `tests/automation.ps1 -ExitCriteria` passed. The CLI cases use manual `/compact`; an [engine test](../src/session/tests.rs) covers three automatic compactions with reloads and lists every call exactly once. Reading an archive written by an older release was not run; the archive format in the code is unchanged since v0.0.8.

**Labelled notes first, 2026-12-22.** When a note list is full, unlabelled prompt lines are now evicted before labelled notes, and a compacted request says when user notes are missing. A constraint survives 32 newer unlabelled lines in read-only and synchronized sessions. The proposal's own criterion could not be met: its 32 rules are labelled too, so the oldest of 33 labelled notes is still dropped, now with a sign on the wire. The [contract](outcomes.md#context-retention-evaluation-retentionv1) records the corrected criterion. This changes what compacted sessions send to the model, and only scripted replies were used.

Windows 11, Rust 1.100.1, Docker 29.10.1, scripted, on a working tree based on `2e71cb3`: formatting, Clippy, the release build and 311+1+2 tests passed. The 311 ran as three parallel shards, each serial. `tests/compatibility.ps1` against v0.1.0 and v0.0.11 and `tests/automation.ps1 -ExitCriteria` passed. The checkpoint gains two optional fields, `labelled` on notes and `user_notes_omitted`. [Engine tests](../src/session/tests/structured.rs) load notes without `labelled`; an older build reading the new fields was not run.

### OT-Intel-02

**Design repair-decision evidence.** Record failure identities per repair round and define decreasing, unchanged and growing sets, plus unavailable-environment handling, within current budget limits. No additional repair rounds without measured benefit.

- [x] A fixture can present each pattern; counters identify the pattern from saved evidence. False stops and wasted calls are reported per the existing rules.
- [x] Improvement proposals cite baseline metrics, expected effect and evaluation method. Propose an ADR before changing repair budgets or policy defaults.

**Specified, 2026-12-21; engine unchanged.** The [`repairs/v1` contract](outcomes.md#repair-decision-evidence-repairsv1) lists what the checkpoint keeps per round, the six trends, both unavailable-environment paths and the counters. "False stop" already names the no-progress stop on `rerun`, so the simulator's false stop is a premature identity stop there. [`repairs.rs`](../src/acceptance/workflow/repairs.rs) runs seven CLI traces on a three-test Python project. Each trace pauses at the repair cap after every round and classifies the saved rounds with the unit-tested classifier through a test-only accessor in `verify.rs`; production code is unchanged.

Windows 11, Rust 1.100.1, Docker 29.10.1, scripted: `cargo test --locked --bin onetool -j 1 acceptance::workflow::repairs:: -- --test-threads=1` passed 7/7. The decreasing, unchanged and growing traces read as such. An unchanged round before a fix is a premature identity stop. A missing dependency is saved and ends repair; it reads `changed` when the import fails inside one test and `unknown` when the test module cannot load. A check that outlives `--command-seconds` exits 1 and leaves no checks.

At that point the first box stayed open: a finished session kept only its last round. Three proposals in the contract cite these baselines: a bounded round record, blocked rounds read as unknown, and no policy change before `live/v1` repair outcomes and an ADR.

**Round record implemented, 2026-12-21.** Once a repair starts, the checkpoint keeps up to three rounds in `plan.rounds`: outcome, counts, failure digests and calls so far, without log text. Each of the seven traces now also runs without pauses, and an eighth pins a repair that answers without an edit (`unchanged`, no calls). The final checkpoint alone gives the same record as the paused run, and `timeout` still shows round 0. That closes the first box. Trends are still classified by test-only code; OneTool does not print them. No decision reads the record, so budgets and policy are unchanged and no ADR was needed. The other two proposals stay open in the contract. The record leaves out preserved regressions and milestone checks.

Windows 11, Rust 1.100.1, Docker 29.10.1, scripted, on a working tree based on `b91e67b`: formatting, Clippy, the release build and 304+1+2 tests passed. The 304 ran as three parallel shards, each serial. `tests/compatibility.ps1` passed against v0.1.0 and v0.0.11, and `tests/automation.ps1 -ExitCriteria` passed. Those round trips never repair, so they do not exercise the new field; [unit tests](../src/session/workflow/tests.rs) cover loading a plan without it and reloading one with it. An older build opening a checkpoint that has the record is not tested.

**Blocked rounds read as unknown, 2026-12-22.** The test-only classifier now returns `unknown` when either round was blocked by a dependency or the environment, so `dependency` and `unloadable` agree. Other trends are unchanged. Production code is unchanged. The dependency case is a CLI trace; the environment case is unit-tested only. One proposal stays open: no repair policy change before `live/v1` outcomes and an ADR.

Windows 11, Rust 1.100.1, Docker 29.10.1, scripted: `cargo test --locked --bin onetool -- --test-threads=1 session::verify:: acceptance::workflow::repairs::` passed 25/25. On the same working tree, based on `b662b62`, formatting, Clippy, the release build, 311+1+2 tests (the 311 as three parallel shards), `tests/compatibility.ps1` against v0.1.0 and v0.0.11, and `tests/automation.ps1 -ExitCriteria` passed.

## Later decisions

### OT-Doc-01

**Keep the board actionable.** Move historical OT-Core-06 diagnostics to `docs/native-acceptance.md` evidence sections; keep only current status, blockers and links on the board.

- [x] Links resolve, headings stay stable and the current state fits one screen. Archived text is preserved.
- [x] A reader finds active work without reading investigation history. Completed evidence stays reachable from cards.

**Done, 2026-12-21.** The board opens with one table of current states and blockers (16 lines above the first card section). The OT-Core-06 history moved unchanged to [the native acceptance guide](native-acceptance.md#ot-core-06-board-evidence-archived-2026-12-21); the card keeps its blocker, the remaining condition and links. The release records and the v0.1.0 pre-release board moved, unchanged, to [Releases](#releases). Only headings were added. Every earlier non-empty line is still present, except one repaired link: OT-Core-13 pointed at the old `#010---release-candidate` changelog anchor. A heading-anchor scan of both files found no other broken link. The website built from `HEAD` with these two files, and `check-pages.py` passed (10 pages). Documentation only.

### OT-Storage-01

**Hold the checkpoint decision until evidence changes.** The [object-store prototype](../src/session/tests/phases/storage/objects.rs) was slower on all Windows profiles. Reconsider only with measured Docker transfer, durability or migration benefits, then via ADR.

- [ ] Any proposal compares against current medians and recovery guarantees on the same workload. No production limit or format change without that evidence.
- [ ] Reclamation stays disabled; deletion is not enabled by routine work.

### OT-Int-01

**Defer integrations until post-Core.** MCP, IDE adapters and reusable skills stay out of v0.1.0. Extend the existing machine-output contracts before new transports; any boundary change requires an ADR.

- [ ] No integration work enters Core cards. Feature requests route to a post-Core card with the required ADR.
- [ ] Re-evaluate only after v0.1.0 and a baseline of measured task outcomes.

## Releases

**Released 2026-12-30:** [v0.8.1](https://github.com/ersinkoc/OneTool/releases/tag/v0.8.1) was published from `803889e` (signed tag `v0.8.1`) as an immutable release. `--only` and `/only` limit a session to a part of a large project, the model can patch files with Windows line endings, and the Linux keychain uses zbus 6.11 (RUSTSEC-2026-0740). Local Windows x64 qualification passed: 423+1+2 tests (the 423 in one process each, six at a time), `cargo deny`, checkpoint round trips against v0.8.0, v0.7.7, v0.7.6, v0.7.5, v0.7.4, v0.7.3, v0.7.2, v0.7.1, v0.7.0, v0.6.0, v0.5.0, v0.4.0, v0.3.0, v0.2.0, v0.1.0 and v0.0.11, automation checks, the installer test and the website check. Candidate CI [52798782237](https://github.com/ersinkoc/OneTool/actions/runs/52798782237) passed on Windows x64, Linux x64 and ARM64, and macOS Intel and Apple Silicon. Release run [52807039407](https://github.com/ersinkoc/OneTool/actions/runs/52807039407) built, installer-tested and attested the five binaries. The public files, `SHA256SUMS`, both installer URLs and attestations were checked after publication, before `main` advanced to the release commit. Not run before the release: the native self-hosted matrix, the capacity budget check, live model runs of the published binary or of `--only`, a login with a second real ChatGPT account, and the updated keychain code against a real macOS keychain.

**Released 2026-12-27:** [v0.8.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.8.0) was published from `25832db` (signed tag `v0.8.0`) as an immutable release. More prompts count as a request for a change, a sync that changes protected files is held, and the Linux keychain uses zbus 6.9 (RUSTSEC-2026-0724). Local Windows x64 qualification passed: 399+1+2 tests (the 399 in one process each, eight at a time), `cargo deny`, checkpoint round trips against v0.7.7, v0.7.6, v0.7.5, v0.7.4, v0.7.3, v0.7.2, v0.7.1, v0.7.0, v0.6.0, v0.5.0, v0.4.0, v0.3.0, v0.2.0, v0.1.0 and v0.0.11, automation checks and the installer test. Candidate CI passed on Windows x64, Linux x64 and ARM64, and macOS Intel and Apple Silicon. Release run [52135882178](https://github.com/ersinkoc/OneTool/actions/runs/52135882178) built, installer-tested and attested the five binaries. The public files, `SHA256SUMS`, both installer URLs and attestations were checked after publication. In a Linux container with GNOME Keyring, the old and new keychain code read each other's keys. Not run before the release: the native self-hosted matrix, the capacity budget check, live model runs of the published binary, a live hold of a protected file, and the new keychain code against a real Windows or macOS keychain. The release commit was pushed to `main` before publication, so the website linked to the missing v0.8.0 release for some minutes until it was rolled back. Keep the release commit on its own branch until the release is published.

**Released 2026-12-26:** [v0.7.7](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.7) was published from `6f0936c` (signed tag `v0.7.7`) as an immutable release. The first request of a new session lists the files of a project with at most 50 files. Local Windows x64 qualification passed: 379+1+2 tests (the 379 in one process each, eight at a time), `cargo deny`, checkpoint round trips against v0.7.6, v0.7.5, v0.7.4, v0.7.3, v0.7.2, v0.7.1, v0.7.0, v0.6.0, v0.5.0, v0.4.0, v0.3.0, v0.2.0, v0.1.0 and v0.0.11, automation checks, the installer test and the website check. Candidate CI passed on Windows x64, Linux x64 and ARM64, and macOS Intel and Apple Silicon. Release run [52013572822](https://github.com/ersinkoc/OneTool/actions/runs/52013572822) built, installer-tested and attested the five binaries. The public files, `SHA256SUMS`, both installer URLs and attestations were checked after publication. Not run before the release: the native self-hosted matrix, the capacity budget check and live model runs of the published binary; the live runs used local builds of `fe12738` and `6f42583`.

**Released 2026-12-26:** [v0.7.6](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.6) was published from `b6c6d2d` (signed tag `v0.7.6`) as an immutable release. One `read_file` call can read several files, and `--agents-md` asks the model to report rules it skips. Local Windows x64 qualification passed: 375+1+2 tests (the 375 in one process each, eight at a time), `cargo deny`, checkpoint round trips against v0.7.5, v0.7.4, v0.7.3, v0.7.2, v0.7.1, v0.7.0, v0.6.0, v0.5.0, v0.4.0, v0.3.0, v0.2.0, v0.1.0 and v0.0.11, automation checks, the installer test and the website check. Candidate CI passed on Windows x64, Linux x64 and ARM64, and macOS Intel and Apple Silicon. Release run [51976413101](https://github.com/ersinkoc/OneTool/actions/runs/51976413101) built, installer-tested and attested the five binaries. The public files, `SHA256SUMS`, both installer URLs and attestations were checked after publication. Not run before the release: the native self-hosted matrix, the capacity budget check and live model runs of the published binary; the live runs used local builds of `7e4b49d` and `894bac8`.

**Released 2026-12-26:** [v0.7.5](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.5) was published from `d5da17d` (signed tag `v0.7.5`) as an immutable release. Interrupted starts leave no container, a sandbox that failed to load is discarded, new names that differ only in case from a directory block a sync, and an empty `search` lists file paths. Local Windows x64 qualification passed: 367+1+2 tests (the 367 in one process each, eight at a time), `cargo deny`, checkpoint round trips against v0.7.4, v0.7.3, v0.7.2, v0.7.1, v0.7.0, v0.6.0, v0.5.0, v0.4.0, v0.3.0, v0.2.0, v0.1.0 and v0.0.11, automation checks, the installer test and the website check. Candidate CI passed on Windows x64, Linux x64 and ARM64, and macOS Intel and Apple Silicon. Release run [51881340796](https://github.com/ersinkoc/OneTool/actions/runs/51881340796) built, installer-tested and attested the five binaries. The public files, `SHA256SUMS`, both installer URLs and attestations were checked after publication. Not run before the release: the native self-hosted matrix, the capacity budget check and live model runs of this version.

**Released 2026-12-25:** [v0.7.4](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.4) was published from `64cc9ae` (signed tag `v0.7.4`), the first immutable release. With `--agents-md`, a fixed sentence in the instructions tells the model to follow the files. Local Windows x64 qualification passed: 359+1+2 tests (the 359 in one process each, eight at a time), `cargo deny`, checkpoint round trips against v0.7.3, v0.7.2, v0.7.1, v0.7.0, v0.6.0, v0.5.0, v0.4.0, v0.3.0, v0.2.0, v0.1.0 and v0.0.11, automation checks, the installer test and the website check. Candidate CI passed on Windows x64, Linux x64 and ARM64, and macOS Intel and Apple Silicon. Release run [51860495034](https://github.com/ersinkoc/OneTool/actions/runs/51860495034) built, installer-tested and attested the five binaries. The public files, `SHA256SUMS`, both installer URLs and attestations were checked after publication. Not run before the release: the native self-hosted matrix, the capacity budget check and live model runs of this version; [six live attempts](outcomes.md#delegation-trial-2026-12-25) used an uncommitted build with the same guidance texts.

**Released 2026-12-25:** [v0.7.3](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.3) was published from `83b551d` (signed tag `v0.7.3`). In four-tool sessions a refused tool call goes back to the model instead of stopping the task, and the tokens of a response after which a task stops are kept. Local Windows x64 qualification passed: 357+1+2 tests (the 357 in one process each, eight at a time), `cargo deny`, checkpoint round trips against v0.7.2, v0.7.1, v0.7.0, v0.6.0, v0.5.0, v0.4.0, v0.3.0, v0.2.0, v0.1.0 and v0.0.11, automation checks, the installer test and the website check. Candidate CI passed on Windows x64, Linux x64 and ARM64, and macOS Intel and Apple Silicon. Release run [51833046820](https://github.com/ersinkoc/OneTool/actions/runs/51833046820) built, installer-tested and attested the five binaries. The public files, `SHA256SUMS`, tag-pinned scripts and attestations were checked after publication. Not run before the release: the native self-hosted matrix, the capacity budget check and live model runs of this version; [three live attempts](outcomes.md#application-follow-up-2026-12-25) used a local build of `a7eea6d` and met no refused call.

**Released 2026-12-25:** [v0.7.2](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.2) was published from `c8c2d41` (signed tag `v0.7.2`). New sessions and `onetool run` carry the sandbox facts in the instructions, and Bash in the sandbox runs `python3` for `python`. Local Windows x64 qualification passed: 347+1+2 tests (the 347 as six parallel shards), `cargo deny`, checkpoint round trips against v0.7.1, v0.7.0, v0.6.0, v0.5.0, v0.4.0, v0.3.0, v0.2.0, v0.1.0 and v0.0.11, automation checks, the installer test and the website check. Candidate CI passed on Windows x64, Linux x64 and ARM64, and macOS Intel and Apple Silicon. Release run [51774612542](https://github.com/ersinkoc/OneTool/actions/runs/51774612542) built, installer-tested and attested the five binaries. The public files, `SHA256SUMS`, tag-pinned scripts and attestations were checked after publication. Not run before the release: the native self-hosted matrix, the capacity budget check and live model runs of this version; [one live attempt](outcomes.md#full-run-2026-12-25) used a local build of `41bc40d`.

**Released 2026-12-25:** [v0.7.1](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.1) was published from `68eff7c` (signed tag `v0.7.1`). New sessions tell the model that Python runs as `python3`; nothing else changed in behavior. Local Windows x64 qualification passed: 346+1+2 tests (the 346 as six parallel shards), `cargo deny`, checkpoint round trips against v0.7.0, v0.6.0, v0.5.0, v0.4.0, v0.3.0, v0.2.0, v0.1.0 and v0.0.11, automation checks, the installer test and the website check. Candidate CI passed on Windows x64, Linux x64 and ARM64, and macOS Intel and Apple Silicon. Release run [51698433597](https://github.com/ersinkoc/OneTool/actions/runs/51698433597) built, installer-tested and attested the five binaries. The public files, `SHA256SUMS`, tag-pinned scripts and attestations were checked after publication. Not run before the release: the native self-hosted matrix, the capacity budget check and live model runs of this version.

**Released 2026-12-24:** [v0.7.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.0) was published from `52cd8ac` (signed tag `v0.7.0`). A suite passes with tests that the last published project already skipped, Python checks find code in `src/`, and repair requests name the failed command. Two optional checkpoint fields are new and JSON can report `passed` with skipped tests; `--publish verified` can now sync changes that v0.6.0 held. Two bypasses of the skip rule, found by automated review before the release, are fixed (`ffcac8f`, `739e796`). Local Windows x64 qualification passed: 346+1+2 tests (the 346 as six parallel shards), `cargo deny`, checkpoint round trips against v0.6.0, v0.5.0, v0.4.0, v0.3.0, v0.2.0, v0.1.0 and v0.0.11, automation checks, the installer test and the website check. Candidate CI passed on Windows x64, Linux x64 and ARM64, and macOS Intel and Apple Silicon. Release run [51624252533](https://github.com/ersinkoc/OneTool/actions/runs/51624252533) built, installer-tested and attested the five binaries. The public files, `SHA256SUMS`, tag-pinned scripts and attestations were checked after publication. Not run: the native self-hosted matrix, the capacity budget check and live model runs.

**Released 2026-12-24:** [v0.6.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.6.0) was published from `26e2c2e` (signed tag `v0.6.0`). Checks read reports of up to 1 MiB per stream instead of 8 KiB, and a Rust project in one directory below the root is verified. Checkpoint fields and machine output formats are unchanged; `--publish verified` can now sync changes that v0.5.0 held. Local Windows x64 qualification passed: 332+1+2 tests (the 332 as six parallel shards), `cargo deny`, checkpoint round trips against v0.5.0, v0.4.0, v0.3.0, v0.2.0, v0.1.0 and v0.0.11, automation checks, the installer test and the website check. Candidate CI passed on Windows x64, Linux x64 and ARM64, and macOS Intel and Apple Silicon. Release run [51572801294](https://github.com/ersinkoc/OneTool/actions/runs/51572801294) built, installer-tested and attested the five binaries. The public files, `SHA256SUMS`, tag-pinned scripts and attestations were checked after publication. Not run: the native self-hosted matrix, the capacity budget check and live model runs.

**Released 2026-12-24:** [v0.5.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.5.0) was published from `5a11b63` (signed tag `v0.5.0`). It finds Python `unittest` tests that sit only in packages, resolves relative imports in a `tests` package and adds `--collect` to the offline `live/v1` helper. Checkpoint fields and machine output formats are unchanged; `--publish verified` can now sync Python changes that v0.4.0 held. Local Windows x64 qualification passed: 326+1+2 tests (the 326 as six parallel shards), `cargo deny`, checkpoint round trips against v0.4.0, v0.3.0, v0.2.0, v0.1.0 and v0.0.11, automation checks, the installer test and the website check. Candidate CI passed on Windows x64, Linux x64 and ARM64, and macOS Intel and Apple Silicon. Release run [51478166724](https://github.com/ersinkoc/OneTool/actions/runs/51478166724) built, installer-tested and attested the five binaries. The public files, `SHA256SUMS`, tag-pinned scripts and attestations were checked after publication. Not run: the native self-hosted matrix, the capacity budget check and live model runs.

**Released 2026-12-23:** [v0.4.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.4.0) was published from `d849289` (signed tag `v0.4.0`) with multi-line tool details, coloured diffs, warnings on their own line and the offline `live/v1` benchmark helper. Checkpoint fields and machine output are unchanged. Local Windows x64 qualification passed: 318+1+2 tests (the 318 as three parallel shards), `cargo deny`, checkpoint round trips against v0.3.0, v0.2.0, v0.1.0 and v0.0.11, automation checks, the installer test and the website check. Candidate CI passed on Windows x64, Linux x64 and ARM64, and macOS Intel and Apple Silicon. Release run [51305627889](https://github.com/ersinkoc/OneTool/actions/runs/51305627889) built, installer-tested and attested the five binaries. The public files, `SHA256SUMS`, tag-pinned scripts and attestations were checked after publication. Colours were seen in one Windows pseudo-console with scripted replies, not in other terminals. Not run: the native self-hosted matrix, the capacity budget check and live model runs.

**Released 2026-12-22:** [v0.3.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.3.0) was published from `831d3ba` (signed tag `v0.3.0`) with labelled notes kept through compaction, archived tool calls in `/history` and the repair round record. Local Windows x64 qualification passed: 311+1+2 tests (the 311 as three parallel shards), `cargo deny`, checkpoint round trips against v0.2.0, v0.1.0 and v0.0.11, automation checks, the installer test and the website check. Candidate CI passed on Windows x64, Linux x64 and ARM64, and macOS Intel and Apple Silicon. Release run [51038453441](https://github.com/ersinkoc/OneTool/actions/runs/51038453441) built, installer-tested and attested the five binaries. The public files, `SHA256SUMS`, tag-pinned scripts and attestations were checked after publication. Not run: the native self-hosted matrix, the capacity budget check, live model runs and v0.2.0 opening a checkpoint with the new fields.

**Released 2026-12-21:** [v0.2.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.2.0) was published from `aef849c` (signed tag `v0.2.0`) with dependent milestones and opt-in `AGENTS.md` guidance. Local Windows x64 qualification passed: the full serial suite (301+1+2), `cargo deny`, checkpoint round trips against v0.1.0 and v0.0.11, automation checks, the installer test and the website check. Candidate CI passed on Windows x64, Linux x64 and ARM64, and macOS Intel and Apple Silicon. Release run [50778654417](https://github.com/ersinkoc/OneTool/actions/runs/50778654417) built, installer-tested and attested the five binaries. The public files, `SHA256SUMS`, tag-pinned scripts and attestations were checked after publication. Not run: the native self-hosted matrix, the capacity budget check and live model runs.

**Released 2026-12-17:** [v0.1.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.1.0) was published from `99941fb` with Windows 11 ARM64 marked experimental. The board below shows the pre-release state and was not updated card by card; the [release notes](https://github.com/ersinkoc/OneTool/releases/tag/v0.1.0) and [roadmap](../roadmap.md#v010--core-release) are the record of what shipped. OT-Core-06 stays open for Windows 11 ARM64.

### v0.1.0 pre-release board (2026-12-16)

Kept as it stood before the v0.1.0 release; the states below are not current.

**v0.1.0 goal:** qualify one clean commit for six environments, recovery and capacity before distributing five binaries. [Roadmap](../roadmap.md#v010--core-release) · [Reliability and evaluation](#reliability-and-evaluation) · [Later decisions](#later-decisions)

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

**Blocked on Windows 11 ARM64 with local Linux ARM64 Docker.** The `db9d966` matrix has 5/6 full passes: Linux x64 and ARM64, macOS Intel and Apple Silicon, and Windows x64. v0.1.0 and v0.2.0 shipped with Windows 11 ARM64 marked experimental.

**Remaining coverage (5/6):** [Run locally on Windows 11 ARM64](native-acceptance.md#finish-the-db9d966-matrix-locally) with a working Docker CLI, a local `linux/arm64` engine and both pinned ARM64 images. Retry hosted full acceptance only when the runner provides the CLI and engine. Require a validated `native/v1` full report for clean `db9d966` with x64 emulation, successful installer, CLI and Docker checks, a matching binary hash and exit zero. A host-only pass cannot close this card.

[Matrix and reproduction](native-acceptance.md) · [Archived results and Windows ARM64 diagnostics](native-acceptance.md#ot-core-06-board-evidence-archived-2026-12-21)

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
