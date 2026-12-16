# OneTool · Core development

| Ready | In progress (limit 1) | Done |
| --- | --- | --- |
| — | OT-Core-06 · Cross-Platform Native Acceptance Matrix | OT-Core-05 · [Task Success, Repair and Recovery Metrics](outcomes.md) |
| | | OT-Core-04 · [Medium and Large Project Benchmarks](benchmarks.md) |
| | | OT-Core-03 · [Reproducible Development Profiles](runtime.md#reproducible-development-profiles) |
| | | OT-Core-02 · [Preserved Regression Runs](cli.md#preserved-regressions) |
| | | OT-Core-01 · [Test-change warnings](workspace.md#reviewing-test-changes) |

## OT-Core-06 · Cross-Platform Native Acceptance Matrix

**In progress.** [Matrix and reproduction](native-acceptance.md). [OneTool CI 49616464532](https://github.com/ersinkoc/OneTool/actions/runs/49616464532) passed 6/6 jobs on 2026-12-15. Only `ci.yml` was dispatched on `verify/core-05-06` at [db9d9668cb51dbcec8ee97fa6e8b4ffb416ddb1c](https://github.com/ersinkoc/OneTool/commit/db9d9668cb51dbcec8ee97fa6e8b4ffb416ddb1c). All five `native/v1` reports matched that clean checkout, Rust 1.99.1 and the expected host and binary architectures (native execution, no WSL). Each CLI result covers one doctor and two prepare tests.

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

**Remaining coverage:** Windows 11 ARM64 only. Require a clean `db9d966` full report with x64 emulation, successful installer and CLI checks, local Linux arm64 Docker and exit zero. A host-only pass cannot close this card.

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
