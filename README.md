# OneTool

OneTool is a Rust CLI that gives ChatGPT **one tool: Bash**. Ask a question, let the model write and run scripts, and get a text answer. Each task starts with a fresh workspace. There are no command approval prompts and no host-shell fallback.

```console
$ onetool run 'Use Bash to calculate 137 × 29. Return only the number.'
3973
```

[Download v0.0.1](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.1) · [Changelog](CHANGELOG.md) · [MIT License](LICENSE)

## Install

You need an eligible [ChatGPT account](https://developers.openai.com/siwc/token-sharing-open-source), a local browser, and a trusted Docker engine running **Linux containers**. You don't need an API key, Rust, or a separate Bash installation. Docker may pull a pinned Debian image on the first tool call.

| Platform | Prebuilt binaries | Requirements |
| --- | --- | --- |
| Windows | x64 | Windows PowerShell 5.1 or PowerShell 7, Docker Desktop |
| macOS | Apple Silicon and Intel | `curl`, `shasum`, Docker Desktop |
| Linux | x64 and ARM64 | glibc, OpenSSL 3, `curl`, `sha256sum` or `shasum`, Docker Engine |

Download the script for your platform and review it before running it. The installer checks the binary against the release's `SHA256SUMS` and runs `--version` before replacing an existing copy. Checksums detect damaged downloads; they are not publisher signatures. The binaries are not notarized or publisher-signed.

### Windows

```powershell
$url = 'https://github.com/ersinkoc/OneTool/releases/download/v0.0.1/install.ps1'
Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile .\install.ps1
Get-Content .\install.ps1
.\install.ps1
& "$HOME\.local\bin\onetool.exe" --version
```

### Linux and macOS

```sh
curl -fsSL https://github.com/ersinkoc/OneTool/releases/download/v0.0.1/install.sh -o install.sh
cat install.sh
sh install.sh
"$HOME/.local/bin/onetool" --version
```

Both scripts install to `.local/bin` under your home directory without changing `PATH`, editing profiles or requesting administrator rights. For a different directory, use `sh install.sh "$HOME/bin"` or `.\install.ps1 -InstallDir "$HOME\bin"`. If `onetool` isn't on your `PATH`, use the full path shown above. If your system blocks downloaded scripts or binaries, use the [source build](#build-from-source) rather than disabling security checks.

## First run

```sh
onetool login
onetool models
onetool run 'Write a Bash script to sum 1 through 100. Run it and report the sum.'
```

Sign in through the browser on the same machine. OneTool uses your ChatGPT plan and its usage limits. The last command should return **5050**. The answer goes to stdout; model, timing and token counts go to stderr. Press Ctrl+C to cancel.

### Choose a model or share files

```sh
onetool run --model gpt-6.2-sol --effort low 'Use Bash to list the first 12 Fibonacci numbers.'
onetool run --source ./src 'Count the Rust lines by file in /input and show a table.'
```

- Use a model slug from **your** `onetool models` output. Without `--model`, OneTool uses the first listed model.
- `--effort` accepts `none`, `minimal`, `low`, `medium`, `high` or `xhigh`. Support depends on the model. Omit it for the provider default.
- `--source` copies a directory into a read-only snapshot at `/input` (32 MiB, 4,096 entries; skips dotfiles and links). No host files are shared by default.

**Do not share secrets.** The Bash container has no network access, but OneTool sends your prompt and tool results to OpenAI. A model can read the entire snapshot. Share only a directory you trust, not your home directory.

## How execution works

Each model response either produces a final answer or requests one Bash call. OneTool runs that call automatically and returns its exit status, stdout and stderr. Each call starts a new Bash process. Scripts and files in `/tmp` survive between calls within a task, but shell variables do not. Temporary files are discarded when the task ends. OneTool never applies edits to the source directory.

| Boundary | Limit |
| --- | --- |
| Task | 24 model turns, 15 minutes, one active session |
| Bash | 30 seconds per call, 8 KiB each of stdout and stderr |
| Sandbox | Non-root, read-only root filesystem, 64 MiB `/tmp`, 128 MiB memory, half a CPU, 64 processes |
| Context | 96 KiB serialized request; oldest complete tool exchanges are dropped first |

OneTool keeps the prompt prefix stable for automatic provider caching. `cached=0` is normal for short prompts. It does not save conversations or reuse command results between tasks.

## Troubleshooting and removal

- **Docker won't start a task:** run `docker info --format '{{.OSType}}'`. The result should be `linux`. On Docker Desktop check that your temporary directory is available for file sharing.
- **Session expired:** run `onetool login` again. Credentials are stored unencrypted in `~/.onetool/session.json` under your user profile. Keep it private. `onetool logout` revokes the refresh grant and clears the local tokens, retaining the registration for future logins.
- **Checksum mismatch:** stop and download a fresh copy from the [release page](https://github.com/ersinkoc/OneTool/releases). Do not run a mismatched binary.
- **Upgrade or remove:** run the desired release's installer in the same directory to replace the executable. To uninstall, run `onetool logout`, then remove only `onetool` or `onetool.exe` from that directory.

## Build from source

Use a current Rust toolchain (release builds use Rust 1.99.1) and your platform's native build tools. Linux builds also need OpenSSL development headers and `pkg-config`. From a checkout:

```sh
cargo build --locked --release -j 2
cargo test --locked -j 1 -- --test-threads=1
```

The executable is `target/release/onetool` (`onetool.exe` on Windows). Tests use a real Docker sandbox and local model fixtures, not a live ChatGPT account. The [release workflow](.github/workflows/release.yml) checks version references and tests installation, replacement and checksum rejection on each target.
