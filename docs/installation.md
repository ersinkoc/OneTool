# Installation and troubleshooting

[Quick start](../README.md#quick-start) · [Install commands](../README.md#install) · [Contributing](../CONTRIBUTING.md)

## Prebuilt binaries

Use the installer for your platform or download a binary and `SHA256SUMS` from the [latest GitHub release](https://github.com/ersinkoc/OneTool/releases/latest). No Rust toolchain is required.

| Platform | Architecture | Installer requirements |
| --- | --- | --- |
| Windows | x64, or Windows 11 on Arm with x64 emulation | Windows PowerShell 5.1 or PowerShell 7 |
| macOS | Apple Silicon or Intel | `curl`, `shasum` |
| Linux | x64 or ARM64 | glibc, OpenSSL 3, `curl`, `sha256sum` or `shasum` |

The [install commands](../README.md#install) always fetch the latest release. Windows puts the install directory first on the current PowerShell and user PATHs. A machine-wide installation can still take priority in new windows. On Unix the installer configures the selected shell even if the directory is temporarily on PATH. It updates Bash's `.bashrc` and login profile, Zsh's `.zshrc`, Fish 3.2+ `config.fish` (respecting `XDG_CONFIG_HOME`), or `.profile` for other POSIX shells. Reinstalling does not duplicate entries.

**Offline install (trusted files only):** This explicit mode checks integrity and version, not provenance. Verify the files independently before transferring them. Place the matching binary and `SHA256SUMS` beside the installer, then run `.\install.ps1 -ReleaseDir .` or `sh install.sh '' .`. To choose another directory, use `-InstallDir DIR` or pass `DIR` as the first argument to the shell script.

### Install a specific version

Each installer installs only the version it was released with. Replace `VERSION` with a [release tag](https://github.com/ersinkoc/OneTool/releases) such as `v0.7.3`; use this form in scripts that must not change by themselves.

```powershell
irm https://github.com/ersinkoc/OneTool/releases/download/VERSION/install.ps1 | iex
```

```sh
sh -c 'installer=$(curl -qfsSL https://github.com/ersinkoc/OneTool/releases/download/VERSION/install.sh) && sh -c "$installer"'
```

### What the installers check

Installers check `SHA256SUMS` and `--version` before replacement. Checksums detect corruption, not publisher identity. The published v0.0.11 scripts do not verify provenance. The v0.1.0 and later installers additionally require a recent, authenticated GitHub CLI (`gh attestation verify`) for downloads. They reject missing or invalid provenance before running the binary, including downloads of unattested v0.0.11. v0.1.0 is the first release with attested binaries.

For release builds, run `release.yml` manually **on the matching protected `vVERSION` tag**, not on a branch. It attests each tested native binary. Publish the exact outputs without rebuilding. Verification requires the `ersinkoc/OneTool` repository, that workflow, the release tag and GitHub-hosted runners. Protect tag creation and workflow changes; provenance identifies the build, not the safety of the source. It is not OS code signing or notarization. On mismatch, stop and download a fresh copy. Do not bypass local security controls.

The Windows installer (v0.1.0 and later) retries brief access or sharing failures during installation and cleanup. It does not rerun the download or version check. If a lock persists, close running OneTool processes and retry. A separate cleanup warning identifies a leftover temporary file; the original error explains why installation stopped.

## Build from source

From this checkout, use a current Rust toolchain and native build tools. Release toolchain: the Rust version in [`rust-toolchain.toml`](../rust-toolchain.toml) (1.100.1). Linux also needs `pkg-config` and OpenSSL development headers.

```sh
cargo build --release --locked -j 1
```

Use the executable directly or define `onetool` for this terminal only. Neither option changes `PATH` or your shell profile.

**Windows PowerShell**

```powershell
Set-Alias onetool (Resolve-Path .\target\release\onetool.exe).Path
```

**Linux or macOS**

```sh
onetool_bin="$PWD/target/release/onetool"
onetool() { "$onetool_bin" "$@"; }
```

## Check local readiness

From a trusted project directory, run `onetool doctor`. It checks the Linux Docker engine, both pinned images (coding sessions and disposable `run`), the local account record and the same workspace filters and limits used for sync. Missing images include a `docker pull` command. It exits nonzero if any check fails. A missing login does not prevent other checks.

Doctor does not start containers, pull images, contact OpenAI, refresh login, create account storage or write project files. A successful scan does not guarantee write permissions or online account access. Use `onetool models` to verify access online.

`doctor` also inspects eligible root manifests (`Cargo.toml`, `requirements.txt`, `pyproject.toml`, `package.json`, `go.mod`, `Makefile`). It lists the toolchains expected in the pinned coding image, flags likely offline dependency gaps and lists detected checks as **unverified**. These hints do not resolve dependencies, run compilers or prove a build. Run [verification](cli.md#planning-and-verification) on a saved snapshot for execution evidence.

In the source build, `doctor` also suggests [development profiles](runtime.md#reproducible-development-profiles). `onetool prepare --help` explains how to fingerprint and stage reviewed local dependencies separately. A profile suggestion is not proof of readiness.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| `onetool` not found | Open a new terminal or rerun the [installer](../README.md#install). |
| No prompt or `--resume` option | Check `--version` using the full executable path. The v0.0.1 release has no coding sessions. Use the 0.1.0 binary. |
| Docker won't start | `docker info --format '{{.OSType}}'` should print `linux`. Check Docker Desktop file sharing for your temporary directory. |
| Login expired | Close the active prompt, then run `onetool login` again. |
| Export failed | Choose a new path under an existing writable parent. Export again from the checkpoint. |

## Uninstall

Run `onetool logout` before removing the binary and the OneTool entry from your PATH or shell profile. Logout revokes the refresh grant and clears local tokens. It retains the client registration and saved projects. OneTool refuses another ChatGPT account until you run `onetool logout`.
