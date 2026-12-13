# Changelog

Releases follow [Semantic Versioning](https://semver.org/). Dates are in UTC.

## Unreleased

- Open a coding prompt with `onetool`, start from a quoted task or `--file`, and use `-i` for follow-ups. List, resume and export saved projects from the prompt.
- Add named coding sessions with interactive and file-based prompt chains, automatic context summarization, local checkpoints, resume and export to a new directory. Coding sessions use an offline Rust development image; `run` stays disposable.

- Install in `~/.onetool/bin` instead of `.local/bin`, reject destinations on PATH and print full-path login and help commands. Existing installations are not moved.
- Expand CLI and installer help, document one-command installation and show the exact Bash schema and system prompt.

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
