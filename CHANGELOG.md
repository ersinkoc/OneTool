# Changelog

Releases follow [Semantic Versioning](https://semver.org/). Dates are in UTC.

## [0.0.4](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.4) — 2026-12-13

**Upgrade note:** Start a new coding session to use all four tools. Existing Bash-only checkpoints keep their original tools and workspace binding. `onetool run` stays Bash-only. Use `--isolated` to work without automatic updates to your project.

### Added

- Use `search`, `read_file` and `apply_patch` alongside `bash` in one offline Docker workspace. Patches require a unique match in the saved file.
- Inspect the last completed task with `/changes` and `/diff [PATH]`, without contacting the model or reading later host edits.
- See per-command sandbox changes, task outcomes, session token totals and a live terminal timer.

### Fixed and changed

- Keep active model streams open beyond two minutes. Bound retries to three attempts within ten minutes and never execute a partial response.
- Preserve the start and end of long Bash output, pause repeated cycles without progress and filter ignored build artifacts before copying file contents for sync.
- Add OneTool to the user PATH after verified installation. Support the short PowerShell pipeline, Bash, Zsh, Fish and POSIX shell setup.

## [0.0.3](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.3) — 2026-12-13

### Added

- Run `onetool doctor` to check Linux Docker, both pinned images, local sign-in and workspace eligibility without changing your project or contacting OpenAI.
- Follow model and Bash progress on stderr with elapsed time, exit codes, output sizes and recovery commands. The REPL shows the local context budget separately from provider token usage.
- Use `/status` for session details, `/output list` for recent exit codes and `/output 2` to inspect the previous retained Bash result without rerunning it.
- Exercise interrupted streams, resume, real Rust tests, synchronization and conflict recovery in a local CLI acceptance test with offline Docker.

### Fixed and changed

- Default `cargo init` and `cargo new` to `--vcs none` inside coding containers so a generated `.gitignore` no longer blocks synchronization.

- Resume pending answer delivery before the next task, including sync retries from 0.0.2. Do not replay completed prompts.
- Add `/last` to print the latest answer locally.
- Release the newly created session name if the first checkpoint cannot be saved.
- Report ignored Unix executable flag changes and document the existing permissions policy.

## [0.0.2](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.2) — 2026-12-13

**Upgrade note:** New coding sessions read the current directory and automatically apply eligible file additions and edits after each answer. Start with `onetool --isolated` for a blank workspace without write-back. `onetool run` remains disposable.

### Added

- Open the interactive prompt with `onetool`, pass a quoted task, or queue tasks with `--file`. Add `-i` to keep chatting after the queue finishes.
- Resume named projects from local checkpoints, summarize older context automatically and export a copy to a new directory. Existing unbound checkpoints stay isolated.
- Build and test in offline Docker with Rust, Python and GCC. Bash remains the only tool. The host checks ignore rules, keeps backups and pauses on conflicts or disallowed changes. Docker has no writable host mount.

### Changed

- `onetool models` displays context windows. OneTool uses a local **828,000-token** override for `gpt-6.3-astra`, `gpt-6.2-sol`, `gpt-6.2-astra`, `gpt-6.1-terra` and `gpt-6.1-sol`. Other models use catalog values. `--context-kib` is optional.
- Install into `~/.onetool/bin` instead of `.local/bin`, reject destinations on PATH and print full-path login and help commands. Existing installations are not moved.
- Expand CLI and installer help and document [installation](README.md#install-v004), [automatic synchronization](README.md#automatic-synchronization) and the [model contract](README.md#model-contract).

## [0.0.1](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.1) — 2026-12-13

First public release, under the [MIT License](https://github.com/ersinkoc/OneTool/blob/v0.0.1/LICENSE). OneTool runs one task per invocation and gives the model exactly one tool: Bash.

### Added

- Sign in with ChatGPT in your browser, reuse a local session, refresh credentials and sign out.
- List available models and select a model and reasoning effort for a task.
- Run Bash scripts automatically in a temporary, offline Docker container. Share a read-only snapshot of a folder with `--source`.
- Stream Responses API events, bound tool output and conversation history, and report token and cache usage on stderr.
- Install prebuilt binaries for Windows x64, Linux x64 and ARM64, and macOS on Intel and Apple Silicon with SHA-256 verification. See the [installation guide](https://github.com/ersinkoc/OneTool/blob/v0.0.1/README.md#install).

### Requirements

Use an eligible ChatGPT account, a local browser and Docker with Linux containers. The Linux binary requires glibc and OpenSSL 3. Commands can change temporary files, but OneTool does not write edits back to your project.
