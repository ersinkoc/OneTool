# Project capacity benchmarks

`scale/v1` measures one edit across a synchronized workspace, not model speed, a build or a CLI task. The [test fixture](../src/session/tests/phases/scale.rs) creates temporary Python modules in groups of 128, each 2,048 bytes. One module changes by one byte; none is added or deleted. The [workspace limits](workspace.md#project-capacity) are unchanged.

## Run and check

Use PowerShell 7.3+, Git, Rust and Linux Docker with the [pinned coding image](runtime.md#reproducible-development-profiles) cached and cgroup v2 `memory.peak` available. Run from the repository root without concurrent builds or Docker jobs. No account or model required.

```powershell
cargo test --locked --bin onetool -j 1 -- session::tests::phases::scale:: --test-threads=1
pwsh -NoProfile -File ./tests/scale.tests.ps1
$report = Join-Path ([IO.Path]::GetTempPath()) "scale-$([guid]::NewGuid()).jsonl"
pwsh -NoProfile -File ./tests/quality.ps1 -Suite scale -Samples 5 > $report
if ($LASTEXITCODE) { throw 'Incomplete measurement; inspect the attempts' }
pwsh -NoProfile -File ./tests/check-scale.ps1 -Report $report
if ($LASTEXITCODE) { throw 'Invalid evidence or capacity budget exceeded' }
```

The Rust tests include negative controls at 4,097 tiny files and 8 MiB + 1 byte, and materialize 16,384 files / 32 MiB then 65,536 files / 128 MiB. Allow space for the files and filesystem overhead. Both experimental sizes **must be rejected** at import without a partial snapshot or pending baseline. They are not supported sizes or successful performance samples.

The [runner](../tests/quality.ps1) builds once and emits JSON Lines: environment, each attempt, then a summary. It runs each measured case in a fresh process with two successive offline containers. Only the two supported cases are timed. Round zero is separate, not an image pull. Failed, unavailable or missing measurements cannot pass the [budget check](../tests/check-scale.ps1); rerun the named Rust test for diagnostics. Keep raw test logs local. The JSONL contains metrics and environment identifiers, not project paths, contents or model messages.

## Local budgets

| Case | Exact input | Median total | Host peak | Container peak | Retained | Written |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Medium | 1,024 files / 2 MiB | 7 s | 48 MiB | 32 MiB | 10 MiB | 16 MiB |
| Large | 4,096 files / 8 MiB | 12 s | 128 MiB | 96 MiB | 36 MiB | 60 MiB |

Limits are inclusive. After Docker has been idle, round zero can report a transient container peak near 38 MB for the medium case, which fails its 32 MiB limit although warm samples stay near 15 MB; rerun before treating it as a regression. These are local test-profile capacity checks, not product timeouts or a promise for other machines. Compare like hardware, cache, workload hash, toolchain and Docker settings. Re-establish variance before changing budgets; never tune to a candidate. The latency limit rounds the pooled baseline median plus 3 × 1.4826 × median absolute deviation (MAD) up to whole seconds. Resource limits include headroom above observed maxima; **every** attempt, including round zero, counts for memory and disk. Timings exclude round zero. The [contract tests](../tests/scale.tests.ps1) exercise rejection, exact boundaries and percentile rules.

- **First action:** start of host import to just before executing the edit, including hashing, the initial populated checkpoint and Docker startup. **Snapshot:** listing, host selection, digest request, incremental response and validation after the edit. Request and response bytes include both listing and selected transfer, not Docker framing, restore or later controls.
- **Checkpoint:** post-edit encoding, write, sync and replacement. **Resume:** load and validate that checkpoint plus a new container restore. **Total:** import through guarded publication, including these phases, memory probes, first container removal and a no-change recapture that checks the edited Python value. Do not sum nested timings. Generation, empty session creation, final host and backup comparisons and final cleanup are outside the clock. The synchronous publication probe does not time the CLI journal or delivery.
- **Memory:** maximum observed test-process `PeakWorkingSet64` polled every 50 ms, including setup and controls, excluding children and Docker engine. May miss the last interval. Separately, the larger of the two containers' `memory.peak` readings through their respective captures, not their sum or the 1 GiB cap. Missing peaks are not inferred. The [probe](../src/shell/tests/phases.rs) checks the effective 1 CPU and 1 GiB cgroup limits when peak accounting is available.
- **Disk:** logical file lengths, not allocated blocks, peak temporary space or physical I/O. Retained = pending checkpoint + original backup. Written = empty, initial and edited checkpoint writes + backup + replacement module; excludes project generation, container tmpfs and logs. A small edit still rewrites a full checkpoint.

## Baseline

Windows 11 x64 build 26300, PowerShell 7.7.0, Rust 1.99.1 unoptimized test profile, Docker 29.10.1 linux/amd64 (engine 4 CPUs / 8,330,461,184 bytes). Working tree based on `fe8f41c`, binary SHA-256 prefix `A6996694C06D`, workload `CB8DEBBB7785`. Four independent batches of five warm samples per case plus first rounds: 48 attempts. Pooled median / nearest-rank p95 below in milliseconds (20 warm samples per case). In a single batch p95 is null below `-Samples 20`.

| Phase | Medium | Large |
| --- | ---: | ---: |
| First action | 1,460 / 1,553 | 3,977 / 4,122 |
| Snapshot | 579 / 689 | 1,105 / 1,195 |
| Checkpoint | 143 / 152 | 572 / 602 |
| Resume | 930 / 1,022 | 1,889 / 2,045 |
| Total | 5,137 / 5,608 | 10,958 / 11,351 |

Total MAD was 214 / 130 ms (medium / large). Maximum host peaks were 26,382,336 / 70,307,840 bytes and container peaks 16,199,680 / 38,797,312 bytes. Snapshot request + response: 73,735 + 116,395 / 294,919 + 457,387 bytes. Retained: 8,507,655 / 34,017,543 bytes; written: 14,186,097 / 56,702,577 bytes. See [independent validation](kanban.md#ot-core-04--medium-and-large-project-benchmarks). This is a same-binary capacity check, not evidence of an optimization.
