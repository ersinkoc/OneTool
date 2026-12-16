# Native acceptance matrix

Use one [native/v1](../tests/native.py) report per environment. This tests local builds from source, not published assets. The [CI jobs](../.github/workflows/ci.yml) cover the five [installer targets](installation.md#prebuilt-binaries). A green host-only job is **not** Docker evidence.

| Host | Expected asset | Hosted CI scope | Additional evidence needed |
| --- | --- | --- | --- |
| Windows x64 | `onetool-windows-x86_64.exe` | Installer and CLI | Full run with Linux Docker |
| Linux x64 | `onetool-linux-x86_64` | Full | — |
| Linux ARM64 | `onetool-linux-aarch64` | Full | — |
| Intel macOS | `onetool-macos-x86_64` | Installer, CLI and storage | Full run with Linux Docker |
| Apple Silicon macOS | `onetool-macos-aarch64` | Installer, CLI and storage | Full run with Linux Docker |
| Windows 11 ARM64 | x64 executable under emulation | Not covered | Separate full run on Arm with x64 Rust |

## Run locally

From the repository root, use Python 3.9+ (standard library only), Git, the exact Rust channel in the reviewed checkout’s `rust-toolchain.toml` with the matching [build prerequisites](installation.md#build-from-source) and both pinned Linux images cached. Use the `docker pull` commands printed by `onetool doctor` to prepare missing images separately. Use the local engine without `DOCKER_DEFAULT_PLATFORM`. Run one build at a time. No login, live model or release workflow is needed.

Windows with Windows PowerShell 5.1 and PowerShell 7:

```powershell
Remove-Item Env:RUSTUP_TOOLCHAIN -ErrorAction SilentlyContinue  # let rustup read the checkout pin
python -B tests/test_native.py
if ($LASTEXITCODE) { throw 'Driver contract failed' }
python -B tests/native.py --expect onetool-windows-x86_64.exe
if ($LASTEXITCODE) { throw 'Windows acceptance incomplete' }
```

On Windows 11 on Arm omit `--expect` and set `RUSTUP_TOOLCHAIN` to the pinned channel followed by `-x86_64-pc-windows-msvc` before running the driver. Require `host_arch: aarch64`, `binary_arch: x86_64`, `execution: x64-emulation`. The installer fixture simulates an Arm label on every Windows machine; that simulation does not establish emulation coverage.

On Unix use `shasum`, Bash, and the native Python and Rust toolchains. Substitute the corresponding expected asset from the table:

```sh
unset RUSTUP_TOOLCHAIN  # let rustup read the checkout pin
python3 -B tests/test_native.py && python3 -B tests/native.py --expect onetool-linux-x86_64
```

Use `--host-only` only to collect partial evidence without a Linux Docker engine. Omit `--expect` for supplemental WSL runs. WSL is flagged separately even when Linux and CPU target match. Do not count it as a native Linux host, a Windows Docker engine as a Linux host, or a translated process as native macOS.

## Windows ARM64 capability probe

The [manual diagnostic](../.github/workflows/windows-arm64-probe.yml) is separate from acceptance. The [first hosted run](https://github.com/ersinkoc/OneTool/actions/runs/49792098829/job/153402037344) detected neither the Docker CLI nor either engine pipe. Use the [local Windows Arm procedure](#finish-the-db9d966-matrix-locally) for full coverage. To recheck a changed runner image, run `gh workflow run windows-arm64-probe.yml --ref main` upstream. The five-minute job checks out only its workflow and two PowerShell scripts at the dispatch SHA, runs the offline contract, then prints one `windows-arm64-probe/v1` JSON line in **Report passive observations only**. No secrets, downloads of provisioning tools, installs, feature changes, daemon connections or VM launches are needed. No report artifact is uploaded.

- WSL: launcher discovery, the Windows subsystem and Virtual Machine Platform optional features, and whether the runner user has a version-2 distribution registered. A registration does not prove WSL can boot.
- Virtualization: hypervisor presence, firmware virtualization, VM monitor extensions and second-level address translation are separate observations. None proves nested virtualization is available.
- Docker: CLI discovery and presence of the two allowed local pipe names only. The probe does not run Docker or establish engine health, platform, images or bind-mount support.
- Capacity: process-visible logical CPU count, total and free physical memory, and free space on the checkout drive (MiB rounded down).

A missing or unreadable optional observation is `null`, not a positive result. Invalid runner identity or required OS/CPU/memory data fails the job. A successful probe means only that measurements were collected (`acceptance: not_run`); never use it as `native/v1` evidence. Run the synthetic tests offline with `pwsh -NoProfile -File ./tests/windows-arm64-probe.tests.ps1`.

## Reviewed candidate or historical reproduction

The driver and candidate are separate checkouts on GitHub-hosted runners. Review the upstream `main` driver and the full candidate commit, including its installer and test code. For a candidate run, a maintainer must set the **repository variable** `ONETOOL_NATIVE_CANDIDATE_SHA` to that exact 40-character lowercase commit SHA. This does not enable self-hosted runners. From PowerShell, with `$sha` set to the independently reviewed value, choose one authorized dispatch:

```powershell
# Candidate: include both Macs and require Docker on Windows Arm.
if ($sha -cnotmatch '^[0-9a-f]{40}$') { throw 'Expected the reviewed full SHA' }
gh workflow run native-hosted.yml --ref main -f "candidate_sha=$sha" -f windows_full=true
```

```powershell
# Historical: no candidate input. Reproduce the original Windows Arm full row only.
gh workflow run native-hosted.yml --ref main -f windows_only=true -f windows_full=true
```

The hosted driver verifies selection before checkout, then checks the clean HEAD before provisioning. The sole exception to reading a committed toolchain file is `db9d9668cb51dbcec8ee97fa6e8b4ffb416ddb1c`, which predates the pin and uses Rust 1.99.1. For every other revision, setup, host preflight and report verification read the committed `rust-toolchain.toml` blob from that SHA. Use the repository's single `[toolchain]` table, double-quoted `major.minor.patch` channel and optional single-line `profile` and `components` fields. Missing or ambiguous pins fail; the report cannot choose its compiler. The target triple comes from the runner table below. Clear the variable after the reviewed runs. Do not mix reports across revisions.

## GitHub-hosted follow-up for db9d966

[Hosted acceptance](../.github/workflows/native-hosted.yml) is a manual experiment separate from normal CI. No personal hardware, external engine, runner registration, account secrets or deployment permissions are needed. It cannot guarantee full coverage on today's images.

Select **Actions → Hosted native acceptance → Run workflow → main**. Review the selected workflow revision first. This dispatch uses GitHub Actions minutes; it never merges or releases anything.

- Default: `gh workflow run native-hosted.yml --ref main -f windows_full=false` tests the historical matrix. Add `-f windows_only=true` to repeat just the Windows Arm row.
- To test a **new Windows installer**, pin `ONETOOL_NATIVE_CANDIDATE_SHA` to the reviewed `main` tip, omit `candidate_sha` and use `gh workflow run native-hosted.yml --ref main -f windows_main=true -f windows_full=false`. This runs only Windows Arm, checks out the exact dispatch SHA for both driver and candidate, and names the artifact with that SHA. Compare the report to that revision, **not** to `db9d966`. This host-only check cannot complete either revision's full matrix.

| GitHub runner | Scope | Limitation |
| --- | --- | --- |
| `macos-15-intel` | Full native Intel CLI + local Linux amd64 Docker | Colima/QEMU must boot, share the test temp directory and enforce cgroup limits. |
| `macos-15` | Full native Apple Silicon CLI + local Linux arm64 Docker | No supported nested virtualization. Lima can select software emulation (TCG) for the **Linux guest**, not for the Mac executable. Boot, mounts and existing timeouts are unverified on hosted machines. |
| `windows-11-arm` | Windows 11 ARM64 running the x64 MSVC executable, both installers and CLI | Default `host` report has `docker: not_run`. The image omits Docker. `windows_full=true` **requires** a working local Linux arm64 Docker engine with Windows path sharing; it does not install one. Expect this mode to fail on the current image. |

Only `main` in the upstream repository can run the matrix. The workflow checks out the driver at the dispatch SHA and the candidate separately at `db9d9668cb51dbcec8ee97fa6e8b4ffb416ddb1c` unless a reviewed `candidate_sha` or `windows_main=true` is selected (never both). It uses the candidate's **unchanged** `tests/native.py`, tests and image pins, not files copied into the candidate. Network access is needed for setup (Rust, locked crates, VM tools, guest and pinned sandbox images).

On Windows Arm, `no accepted report` identifies failed Git, PowerShell, Rust and Docker prerequisites without printing command arguments or child stderr. For example, `docker/context/not-found` means the Docker CLI could not be launched; `docker/context/rejected` means an override or endpoint was refused. `docker/version/nonzero` means the CLI ran but the server query failed. `docker/version/wrong-platform` means the response did not match `linux/arm64`. Pull failures name the pinned image (`docker/pull/debian` or `docker/pull/rust`). None of these diagnostics counts as acceptance. The earlier [WinError 2](https://github.com/ersinkoc/OneTool/actions/runs/49811598695/job/153469830173) did not identify a specific executable.

For installer failures, the collector identifies `installer/pwsh` or `installer/powershell.exe` from the final exception in the last 4 KiB of private stderr. A single recognized fixture marker distinguishes ordinary installation (`quick-start`, `install`, `reinstall`), injected lock cases (`lock-*`, including the test's `lock-swap` operation), and fixture `cleanup`. The changed-stage test holds a reader through the swap, then closes it before checking that only the original destination remains. `lock-changed-rejection` means the installer failed for the wrong reason, `lock-changed-accepted` means it did not reject the changed bytes, and older `lock-changed-residue` results do not distinguish enumeration errors from extra entries.

Only this changed-stage check can wait for one inaccessible or disappearing file, for up to 20 waits of 100 ms. It never removes entries or retries installation. Every scan requires the unchanged original `onetool.exe`; only a fresh listing with no other entries passes. The fixture explicitly backs up the displaced executable in its private test root and checks its SHA-256 before retry; teardown must remove that root. This keeps the test's own replacement from leaving a renamed, still-mapped image in the installation directory. Every readable extra still fails immediately. New `lock-changed-leftover-*` suffixes identify the exact stage name (`stage`), swap name (`swap`), a differently named file matching the verified binary (`image`), or another file (`other`). No path, contents or digest is logged. The older `lock-changed-leftover` marker establishes readability only. Persistent inaccessibility (`lock-changed-pending-timeout`), unexpected entries or enumeration failure also fail the test. All lock cases remain mandatory in both shells. CLI failures use previously completed suites to identify `cli/doctor` or `cli/prepare`. A failing exit never publishes a partial record or raw child log.

On Intel, [the staging script](../tests/intel_tools.py) checks all four SHA-256 pins before extraction: Colima 0.10.3, Docker CLI 29.10.2, Lima 2.3.1 and Rancher Desktop's relocatable QEMU 9.2.0.rd2. It needs Python with `tarfile` data filters. Only the ephemeral job gets these executables; no `sudo`, Homebrew installation or fallback to an external daemon. To rotate a pin, check the exact upstream archive and publisher checksum (SHA-512 for QEMU), review the bundled libraries and firmware, then update the URL and SHA-256 together. Apple Silicon still uses Homebrew bottles; their versions are logged, not locked. Cargo runs offline during acceptance. The Mac VM shares a new read-only temporary directory, not the home or checkout, and is deleted after the attempt. The original container restrictions and timeouts still apply. No Docker API is exposed over TCP. A second Linux job cannot stand in for the local daemon: the disposable test bind-mounts a snapshot created on the client.

The [hosted collector](../tests/hosted.py) checks the selected runner, clean candidate, toolchain, report, exit and newly built binary hash. Errors do not downgrade a full check to host-only. Each successful job retains **only** `native.json` for seven days, named by target, scope and attempt. Match the job URL, `native_exit=0` log line and [record](#interpret-the-record) before crediting a row. A green default dispatch **does not close OT-Core-06**. No supported stock hosted path for the Windows Arm Docker row was established.

Sources checked 2026-12-15: [GitHub runner labels and virtualization](https://docs.github.com/en/actions/reference/runners/github-hosted-runners), [Windows Arm image omissions](https://github.com/actions/partner-runner-images/blob/main/images/arm-windows-11-image.md#omitted-software), [Lima 2.3.1 QEMU acceleration](https://github.com/lima-vm/lima/blob/v2.3.1/pkg/driver/qemu/qemu.go), [Colima 0.10.3 settings](https://github.com/abiosoft/colima/blob/v0.10.3/cmd/start.go), [Docker bind mounts](https://docs.docker.com/engine/storage/bind-mounts/).

## Finish the db9d966 matrix locally

The existing Linux and Windows x64 results are for `db9d9668cb51dbcec8ee97fa6e8b4ffb416ddb1c`, not the later merge. That commit already includes `tests/native.py`. No new workflow, GitHub runner registration or branch change is needed. From a trusted clone containing that commit, use a fresh sibling directory on each missing host:

```text
git worktree add --detach ../onetool-db9d966 db9d9668cb51dbcec8ee97fa6e8b4ffb416ddb1c
cd ../onetool-db9d966
```

Stop if either command fails. Use the prerequisites under [Run locally](#run-locally), including cached Linux images for the actual host CPU. Keep the report outside the checkout. On each Mac, use a native terminal and Python (not Rosetta):

```sh
(
  export RUSTUP_TOOLCHAIN=1.99.1 CARGO_NET_OFFLINE=true
  case "$(uname -m)" in
    x86_64) asset=onetool-macos-x86_64 ;;
    arm64) asset=onetool-macos-aarch64 ;;
    *) echo 'Unsupported CPU' >&2; exit 1 ;;
  esac
  python3 -B tests/test_native.py || exit 1
  python3 -B tests/native.py --expect "$asset"
  native_exit=$?
  printf 'native_exit=%s\n' "$native_exit"
  exit "$native_exit"
)
```

On Windows 11 ARM64 use a fresh native Arm64 PowerShell 7 session and the x64 toolchain. The local Docker engine and both cached images must be Linux **arm64**, not the executable's x64 architecture. From the detached candidate directory, point `$driver` at the `tests` directory of the separate, trusted OneTool checkout at `d61dcf8` (adjust the sibling name if needed). The [collector](../tests/self_hosted.py) checks the clean candidate before and after the run, calls its unchanged `tests/native.py` and verifies the report against the newly built executable. Do not copy the collector into the candidate.

```powershell
& {
    $ErrorActionPreference = 'Stop'
    if (!$IsWindows -or [Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString() -ne 'Arm64') {
        throw 'Use native Arm64 PowerShell 7 on Windows 11 ARM64'
    }
    $driver = (Resolve-Path -LiteralPath '../OneTool/tests').Path
    $revision = 'db9d9668cb51dbcec8ee97fa6e8b4ffb416ddb1c'
    if ((git rev-parse HEAD) -cne $revision -or $LASTEXITCODE) { throw 'Wrong candidate' }
    $env:RUSTUP_TOOLCHAIN = '1.99.1-x86_64-pc-windows-msvc'
    $env:CARGO_NET_OFFLINE = 'true'
    python -B tests/test_native.py
    if ($LASTEXITCODE) { throw 'Driver contract failed' }
    $collect = @'
import json, sys
sys.path.insert(0, sys.argv[1])
from self_hosted import collect
print(json.dumps(collect('windows-arm64', sys.argv[2]), sort_keys=True))
'@
    python -I -B -c $collect $driver $revision
    $nativeExit = $LASTEXITCODE
    "native_exit=$nativeExit"
    if ($nativeExit) { throw 'Windows ARM64 full acceptance failed' }
}
```

Retain only the `native/v1` JSON line and exit status for each host. Check `git rev-parse HEAD` and `git status --porcelain` before and after the run. Require the exact SHA above, no changes, and the [full evidence checks](#interpret-the-record). An x64 Windows run without `--expect` is **not** an Arm result unless `host_arch` is `aarch64` and `execution` is `x64-emulation`.

## Optional self-hosted acceptance

The `onetool-native` runner group requires organization or enterprise administration. A personal GitHub repository cannot provision that group on its own. Use the [local procedure](#finish-the-db9d966-matrix-locally) instead of replacing the group with labels or attaching machines directly to a public repository.

The [manual workflow](../.github/workflows/native-self-hosted.yml) is separate from push and PR checks. It is disabled by default. Each dispatch selects **one** machine; a rejected preflight, queued, cancelled or skipped job is not evidence. No arbitrary checkout ref, shell command or runner label is accepted.

| Dispatch target | Runner OS / CPU | Required Rust host | Local Linux Docker |
| --- | --- | --- | --- |
| `macos-intel` | macOS / X64 | `x86_64-apple-darwin` | amd64 |
| `macos-arm64` | macOS / ARM64 | `aarch64-apple-darwin` | arm64 |
| `windows-arm64` | Windows 11 / ARM64 | `x86_64-pc-windows-msvc` under emulation | arm64 |

Before enabling:

1. Use dedicated, disposable runners in the `onetool-native` group with the standard OS/CPU labels plus `self-hosted` and `onetool-docker`. Restrict group access to this workflow on `refs/heads/main` only. Labels are not an access boundary. Never expose a general-purpose machine to public PRs. If workflow-level isolation cannot be enforced, leave this disabled and use local runs instead. Destroy the runner and its Docker state after one job, including cancellation.
2. Protect `main`. Preconfigure the `native-acceptance` environment for `main` only, with independent required review, no self-approval or bypass and no secrets. A YAML environment name alone does not configure these protections. Review all executed code, including installer fixtures and dependencies. Use a clean, unprivileged account without personal credentials or private network access.
3. Preinstall the local prerequisites above, the reviewed commit’s pinned Rust channel for the exact host triple, locked Cargo dependencies and both pinned images for the listed engine. Use native Python and a local Docker socket or named pipe without host/platform overrides. Windows needs native Arm64 PowerShell 7, Windows PowerShell 5.1 and the x64 MSVC build tools.
4. Set the repository variable `ONETOOL_NATIVE_SHA` to the reviewed 40-character `main` commit. Dispatch **Optional native acceptance** on `main` with one target above. Check the SHA and target before approving. Repeat serially for the other machines at the same SHA, then clear the variable. Cancel pending jobs separately. Only the event SHA is checked out, without persisted credentials. For example, `gh workflow run native-self-hosted.yml --ref main -f target=windows-arm64` requires that protected main pin, not the hosted candidate variable. The wrapper checks the pin again and selects the preinstalled compiler for the target before probing the host.

The [wrapper](../tests/self_hosted.py) checks the clean checkout before and after the full driver run and compares the reported SHA-256 with the freshly built executable. Save the selected job URL, successful exit and its single validated JSON line. No binary or raw child log is uploaded. Run `python -B tests/test_native.py` for offline positive and negative contracts; they are not hardware evidence. New workflow runs cannot retroactively complete a different revision's matrix.

## Interpret the record

- Save stdout and exit status together. Require exit zero, `scope: full`, and `passed` for build, installer, CLI and Docker. Match the Git revision, toolchain, requested target and architecture; use a clean checkout for release evidence. Record the binary hash, host and Docker details and CI job or local run separately. Do not combine passes from different revisions. Local dirty runs are development evidence only.
- The driver builds the explicit host target in locked release mode and stages the executable from Cargo's artifact stream. [Windows](../tests/install.ps1) tests redirect persistent PATH writes to memory. [Unix](../tests/install.sh) uses a temporary home and checks available shells. Both simulate downloads and check replacement and corruption handling. No user installation is needed.
- Three release CLI tests check unsigned `doctor` and the two `prepare` cases in isolated homes. `doctor` can report a missing engine; that test verifies diagnostics, not Docker availability.
- Full scope also checks the engine and both image architectures, then runs the disposable sandbox round trip, coding workflow and four-tool resume fixtures. These use the existing offline sandbox and loopback model harness. A missing engine, cached image or incompatible architecture is `unavailable`, not a pass. A missing or ignored named test, malformed summary or failed process cannot pass. `not_run` means no evidence was collected for that stage.

See the [current evidence and gaps](kanban.md#ot-core-06--cross-platform-native-acceptance-matrix). No CI job publishes or promotes an artifact in this matrix.
