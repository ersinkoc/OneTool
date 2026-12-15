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

## Interpret the record

- Save stdout and exit status together. Require exit zero, `scope: full`, and `passed` for build, installer, CLI and Docker. Match the Git revision, toolchain, requested target and architecture; use a clean checkout for release evidence. Record the binary hash, host and Docker details and CI job or local run separately. Do not combine passes from different revisions. Local dirty runs are development evidence only.
- The driver builds the explicit host target in locked release mode and stages the executable from Cargo's artifact stream. [Windows](../tests/install.ps1) tests redirect persistent PATH writes to memory. [Unix](../tests/install.sh) uses a temporary home and checks available shells. Both simulate downloads and check replacement and corruption handling. No user installation is needed.
- Three release CLI tests check unsigned `doctor` and the two `prepare` cases in isolated homes. `doctor` can report a missing engine; that test verifies diagnostics, not Docker availability.
- Full scope also checks the engine and both image architectures, then runs the disposable sandbox round trip, coding workflow and four-tool resume fixtures. These use the existing offline sandbox and loopback model harness. A missing engine, cached image or incompatible architecture is `unavailable`, not a pass. A missing or ignored named test, malformed summary or failed process cannot pass. `not_run` means no evidence was collected for that stage.

See the [current evidence and gaps](kanban.md#ot-core-06--cross-platform-native-acceptance-matrix). No CI job publishes or promotes an artifact in this matrix.
