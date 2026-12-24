# Runtime and context limits

[CLI reference](cli.md) · [Sync and checkpoints](workspace.md) · [Model contract](../README.md#model-contract)

| | Coding session | Disposable `run` |
| --- | --- | --- |
| Files | `/work`, filtered copy or empty with `--isolated` | `/tmp`, discarded at the end |
| Environment | Rust, Cargo, Python 3 and GCC | Minimal Debian with Bash |
| Sandbox | 1 CPU, 1 GiB RAM, 256 MiB `/work` | 0.5 CPU, 128 MiB RAM, 64 MiB `/tmp` |
| Time | 1 hour per prompt, 24 hours per invocation | 15 minutes per task |
| Turns / Bash timeout | No default turn cap / 120 seconds by default | 24 per task / 30 seconds |
| Context | Summarize older history near 80% of the local budget | Drop oldest complete exchanges when over budget |

**Sandbox.** Bash runs as a non-root user in offline Docker, never on the host. There are no writable host mounts or online package downloads. Every call starts a new shell: files survive between calls, shell variables do not. Each coding prompt gets a fresh container when a tool is first needed. All four tools share its working files. The CLI itself runs on the host and connects to OpenAI. Docker may pull images before startup; the running tools have no internet access (`--network=none`).

**Project instructions.** OneTool does not automatically load `AGENTS.md` or `SKILL.md`. Use `--agents-md` to send `AGENTS.md` files as [labelled, untrusted project guidance](cli.md#project-guidance) for one invocation, and `/instructions` to review them. In a synchronized project you can also ask it to read an eligible file as reference. Put trusted requirements directly in the prompt or a reviewed task file, for example `onetool --file tasks.md`. The file supplies user tasks, not system instructions. The built-in [coding instructions](../README.md#model-contract) are saved when a session starts; resuming reuses them.

**Model streams.** A response can keep streaming past two minutes. Reads time out after 40 seconds without data; one model call has a ten-minute total limit including backoff. Connection failures, interrupted streams and HTTP 408, 429 or 5xx responses allow up to three attempts total. Retrying sends the same model input again and may consume additional tokens. It does not rerun Bash. Only a validated completion can trigger a command. If the prompt pauses, run `onetool --resume NAME -i` from the original directory. `--command-seconds` controls Bash, not the model.

## Reproducible development profiles

In v0.1.0, `onetool prepare` fingerprints a filtered project and optionally stages it with **local source dependencies**. This command runs outside the sandbox without executing project code. Both profiles use the existing coding image; they do not enable network access, change working modes or introduce separate session formats.

| Profile | Pinned tools | Reviewed inputs |
| --- | --- | --- |
| `rust` (`rust-v1`) | Rust and Cargo 1.99.1, GCC 12.2.0 | Nonempty root `Cargo.toml` and `Cargo.lock`; local crates referenced by path |
| `python` (`python-v1`) | Python 3.11.2, standard-library `unittest` | `.py` source or root `requirements.txt` / `pyproject.toml`; unpacked pure Python modules |

Both use `rust@sha256:e6f2cff35d0f309acf8433b4f05878ed77092602c5065cc81801177da0bb3a9c` (tested on Linux amd64). `doctor` checks for the cached image and suggests profiles without executing tools. Before taking a machine offline, use the pull command from `doctor` if needed. Preparation itself does not require Docker or login. Normal coding still needs Docker and model connectivity.

### Stage a reviewed copy

Start with sibling directories `app/` and `inputs/` under a trusted, private parent. Obtain and review dependencies and their licenses separately, outside OneTool. Check their origins and hashes against your trusted lock or release records. Use a dedicated input directory, not a package cache or a home directory.

**Testing OneTool itself offline:** the `rust-v1` profile is not a build environment for the OneTool repository. If `rustup` tries to sync a channel and fails writing to `/usr/local/rustup/tmp`, compare `rustup toolchain list` with `rust-toolchain.toml`. Before entering an offline build environment, provision the pinned toolchain and components and run `cargo fetch --locked` in a trusted connected checkout. The offline build needs the matching Cargo registry index and crate cache as well as that toolchain. A missing package such as `aes-gcm` means dependency resolution stopped before tests ran. Verify in the prepared environment with `cargo test --locked --offline --workspace`; the Python benchmark tests alone do not verify the Rust workspace.

- **Rust example:** put a source crate at `inputs/calc/Cargo.toml` with `inputs/calc/src/lib.rs`. In `app/Cargo.toml` use `calc = { path = "offline_deps/calc" }` under `[dependencies]`. Supply a matching `Cargo.lock` from a trusted build of that layout, including transitive local crates. For a strict lock check in a coding session run `/verify cargo test --locked --offline --workspace`.
- **Python example:** put `calc.py` in `inputs/` and use `from offline_deps import calc` in `app/test_calc.py`. No `pip`, wheel installation, or import rewriting is involved; a project with its code in `src/` is [checked with that directory on the import path](cli.md#planning-and-verification). Use relative imports within packages. Standard-library-only projects can omit `--deps`.

From `app/`, using PowerShell and the development binary:

```powershell
onetool prepare python --deps ../inputs
# After reviewing the inputs, store the trusted hash outside both trees.
$pin = Read-Host 'Reviewed SHA-256'
onetool prepare python --deps ../inputs --expect $pin --output ../ready
if ($LASTEXITCODE) { throw 'Preparation failed' }
Set-Location ../ready
onetool prepare python --expect $pin
if ($LASTEXITCODE) { throw 'Prepared copy differs' }
onetool doctor
```

Substitute `rust` for `python` for the Rust example. `--deps` adds eligible files under `offline_deps/` without merging with an existing dependency directory. Without `--output` the operation is read-only. Use `../NAME` for both paths; the output must be a **new sibling directory**. Each input tree uses its own [workspace filters](workspace.md#which-files-are-included); the combined project must fit 8 MiB and 4,096 files. Hidden files, ignore files themselves and directories such as `vendor/` are not copied. Check the prepared directory and restore any needed local ignore rules before further development. Treat every included dependency as project code: a coding tool may read it, change it or send it to the model.

The 64-digit SHA-256 covers the profile, image reference and sorted filtered snapshot, including names, contents, lockfiles and executable flags. A mismatch prevents export. Keep the approved hash separately; computing a fresh hash from untrusted files does not authenticate them. A match does **not** prove dependency resolution, lockfile consistency, passing tests or byte-identical builds. No scripts run during preparation. Registry caches, package downloads, custom images and native package installation are not supported.

Start a normal synchronized session **in the prepared directory**. It owns its own baseline and follows the existing publication rules. No subsequent command implicitly reruns preparation or enforces the pin. Resume uses saved task files, not a new scan of the external dependency tree. Recheck the pin before starting a new session and use [verification](cli.md#planning-and-verification) for actual test evidence.

## Context and compaction

**Context windows.** OneTool prefers a positive catalog window. Only if none is available does it use **828,000 tokens** for `gpt-6.3-astra`, `gpt-6.2-sol`, `gpt-6.2-astra`, `gpt-6.1-terra` and `gpt-6.1-sol`. This fallback applies in `onetool models`, `run`, and new or resumed coding sessions. It does not change server-side limits. For other models, OneTool uses the [OpenAI model catalog](https://developers.openai.com/api/reference/resources/models/methods/list) and displays `context unknown` when no window is available.

**Local budgets.** These are conservative serialized-byte limits, not exact token counts. OneTool honors a reported effective percentage and automatic compaction limit, allows one serialized byte per available token up to 2 MiB, and targets 80% of that budget. If metadata is unavailable, the default fallback is 96 KiB. `--context-kib` can lower a known session budget or set a limit when the window is unknown.

**Compaction and caching.** A separate tool-free model request summarizes older session history. OneTool keeps the original goal, current task and recent complete exchanges that fit. Earlier history is archived locally. Summaries can lose detail and use plan quota. A stable request prefix helps OpenAI reuse input tokens; `cached=0` is normal. OneTool never reuses cached Bash results.

## Turn limits and pauses

**Coding turns.** By default, the loop continues until the model answers, you cancel, or a deadline, error or no-progress guard pauses it. More turns can consume more quota. Set `--turns N` to cap each prompt for this invocation (positive integer, including the final answer). If the last allowed turn runs a tool, its result is checkpointed before pausing. Resume without the flag to continue uncapped or supply a fresh allowance. Turn numbering includes saved tool calls and proposed answers withheld for repair; a new task starts at 1. Engine checks do not consume model turns. This is separate from the one-hour prompt deadline and does not change disposable `run`.

**Limits.** Set `--command-seconds` (1–600) or `--context-kib` (64–2048, optional) per coding invocation. Repeat custom limits when resuming. An invalid summary or exhausted budget pauses the session. OneTool compares recent cycles of one to three tool calls and their captured results. It warns on the second matching cycle and stops on the third. Four-tool sessions also match equivalent literal `cat` reads and whitespace variants of simple Cargo and Python test commands. This comparison never changes the command executed. A changed project snapshot clears the cycle history. The guard starts fresh on resume; disposable runs compare command results only.
