# OneTool

One Rust CLI, one automatic Bash function, one task per invocation. No API key, host shell, agent framework or approval prompts. Uses the [Sign in with ChatGPT local-app flow](https://developers.openai.com/siwc/token-sharing-open-source) and the public Responses API. Requires a browser, eligible ChatGPT plan and a trusted local Docker engine running Linux containers.

## PowerShell

From the project directory with Rust installed (tested with 1.99.1):

```powershell
cargo build --locked -j 1
$one = '.\target\debug\onetool.exe'
& $one login
& $one models
& $one run 'Write a Bash script to sum 1 through 100. Run it and report the sum.'
$model = Read-Host 'Model slug from the list'
& $one run --model $model --effort high --source .\src 'Count the Rust lines by file in /input.'
& $one logout
```

Without `--model`, the first listed model is used. Without `--effort`, the provider decides. Supported levels vary by model; see `run --help`. Login opens the system browser. One account registration per installation; credentials are stored in `~/.onetool/session.json` under your user profile, not in Docker. Protect this file: it is not encrypted. Logout revokes the refresh grant and clears the tokens while keeping the registration. One run at a time.

## Execution boundary

The first tool call starts a digest-pinned Debian container (Docker may download it). It runs as a non-root user with no network, no added capabilities, a read-only root, 128 MiB memory, half a CPU and 64 processes. No host-shell fallback. Each command gets a fresh Bash process; files in `/tmp` persist between calls and are discarded at the end. Destructive commands can affect scratch files, not the originals. Results are returned as text, not applied as host edits.

No local files are shared by default. `--source` snapshots a small trusted directory as read-only `/input` (32 MiB, 4096 entries; skips dotfiles and links). **Do not supply secrets**: prompts and tool results go to OpenAI. Docker isolation does not protect against a compromised Docker engine. Use Ctrl+C to cancel.

The loop allows 24 model calls in 15 minutes. Bash has 30 seconds per call and returns exit status plus up to 8 KiB each of stdout and stderr. The client keeps a stable prompt prefix for automatic provider caching, reports token and cache usage to stderr and trims whole old exchanges at 96 KiB of serialized input. No persisted conversation or cached command results. Cache hits depend on the provider and prompt length.

Run `cargo test --locked -j 1 -- --test-threads=1` with Docker running. Provider tests use local fixtures, never a live account.
