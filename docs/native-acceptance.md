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

From the repository root, use Python 3.9+ (standard library only), Git, Rust 1.99.1 with the matching [build prerequisites](installation.md#build-from-source) and both pinned Linux images cached. Use the `docker pull` commands printed by `onetool doctor` to prepare missing images separately. Use the local engine without `DOCKER_DEFAULT_PLATFORM`. Run one build at a time. No login, live model or release workflow is needed.

Windows with Windows PowerShell 5.1 and PowerShell 7:

```powershell
$env:RUSTUP_TOOLCHAIN = '1.99.1'
python -B tests/test_native.py
if ($LASTEXITCODE) { throw 'Driver contract failed' }
python -B tests/native.py --expect onetool-windows-x86_64.exe
if ($LASTEXITCODE) { throw 'Windows acceptance incomplete' }
```

On Windows 11 on Arm omit `--expect` and use the x64 MSVC toolchain. Require `host_arch: aarch64`, `binary_arch: x86_64`, `execution: x64-emulation`. The installer fixture simulates an Arm label on every Windows machine; that simulation does not establish emulation coverage.

On Unix use `shasum`, Bash, and the native Python and Rust toolchains. Substitute the corresponding expected asset from the table:

```sh
export RUSTUP_TOOLCHAIN=1.99.1
python3 -B tests/test_native.py && python3 -B tests/native.py --expect onetool-linux-x86_64
```

Use `--host-only` only to collect partial evidence without a Linux Docker engine. Omit `--expect` for supplemental WSL runs. WSL is flagged separately even when Linux and CPU target match. Do not count it as a native Linux host, a Windows Docker engine as a Linux host, or a translated process as native macOS.

## GitHub-hosted follow-up for db9d966

[Hosted acceptance](../.github/workflows/native-hosted.yml) is a manual experiment separate from normal CI. No personal hardware, external engine, runner registration, account secrets or deployment permissions are needed. It cannot guarantee full coverage on today's images.

After the workflow and its Python helpers have been reviewed and merged into the default branch, select **Actions → Hosted acceptance for db9d966 → Run workflow → main**. From PowerShell with GitHub CLI the equivalent is `gh workflow run native-hosted.yml --ref main -f windows_full=false`. Review the selected workflow revision first. This dispatch uses GitHub Actions minutes; it never merges or releases anything.

| GitHub runner | Scope | Limitation |
| --- | --- | --- |
| `macos-15-intel` | Full native Intel CLI + local Linux amd64 Docker | Colima/QEMU must boot, share the test temp directory and enforce cgroup limits. |
| `macos-15` | Full native Apple Silicon CLI + local Linux arm64 Docker | No supported nested virtualization. Lima can select software emulation (TCG) for the **Linux guest**, not for the Mac executable. Boot, mounts and existing timeouts are unverified on hosted machines. |
| `windows-11-arm` | Windows 11 ARM64 running the x64 MSVC executable, both installers and CLI | Default `host` report has `docker: not_run`. The image omits Docker. `windows_full=true` **requires** a working local Linux arm64 Docker engine with Windows path sharing; it does not install one. Expect this mode to fail on the current image. |

Only `main` in the upstream repository can run the matrix. The workflow checks out the driver at the dispatch SHA and the candidate separately at `db9d9668cb51dbcec8ee97fa6e8b4ffb416ddb1c`. It uses the candidate's **unchanged** `tests/native.py`, tests and image pins, not files copied into the candidate. Network access is needed for setup (Rust, locked crates, macOS Homebrew bottles, VM and pinned sandbox images). Homebrew packages track runner availability; their versions are logged, not locked. Cargo runs offline during acceptance. The Mac VM shares a new read-only temporary directory, not the home or checkout, and is deleted after the attempt. The original container restrictions and timeouts still apply. No Docker API is exposed over TCP. A second Linux job cannot stand in for the local daemon: the disposable test bind-mounts a snapshot created on the client.

The [hosted collector](../tests/hosted.py) checks the selected runner, clean candidate, toolchain, report, exit and newly built binary hash. Errors do not downgrade a full check to host-only. Each successful job retains **only** `native.json` for seven days, named by target, scope and attempt. Match the job URL, `native_exit=0` log line and [record](#interpret-the-record) before crediting a row. A green default dispatch **does not close OT-Core-06**. No supported stock hosted path for the Windows Arm Docker row was established.

Sources checked 2026-12-15: [GitHub runner labels and virtualization](https://docs.github.com/en/actions/reference/runners/github-hosted-runners), [Windows Arm image omissions](https://github.com/actions/partner-runner-images/blob/main/images/arm-windows-11-image.md#omitted-software), [Lima 2.3.1 QEMU acceleration](https://github.com/lima-vm/lima/blob/v2.3.1/pkg/driver/qemu/qemu.go), [Colima 0.10.3 settings](https://github.com/abiosoft/colima/blob/v0.10.3/cmd/start.go), [Docker bind mounts](https://docs.docker.com/engine/storage/bind-mounts/).

## Interpret the record

- Save stdout and exit status together. Require exit zero, `scope: full`, and `passed` for build, installer, CLI and Docker. Match the Git revision, toolchain, requested target and architecture; use a clean checkout for release evidence. Record the binary hash, host and Docker details and CI job or local run separately. Do not combine passes from different revisions. Local dirty runs are development evidence only.
- The driver builds the explicit host target in locked release mode and stages the executable from Cargo's artifact stream. [Windows](../tests/install.ps1) tests redirect persistent PATH writes to memory. [Unix](../tests/install.sh) uses a temporary home and checks available shells. Both simulate downloads and check replacement and corruption handling. No user installation is needed.
- Three release CLI tests check unsigned `doctor` and the two `prepare` cases in isolated homes. `doctor` can report a missing engine; that test verifies diagnostics, not Docker availability.
- Full scope also checks the engine and both image architectures, then runs the disposable sandbox round trip, coding workflow and four-tool resume fixtures. These use the existing offline sandbox and loopback model harness. A missing engine, cached image or incompatible architecture is `unavailable`, not a pass. A missing or ignored named test, malformed summary or failed process cannot pass. `not_run` means no evidence was collected for that stage.

See the [current evidence and gaps](kanban.md#ot-core-06--cross-platform-native-acceptance-matrix). The optional hosted workflow retains a JSON report only; no job publishes or promotes a release binary.
