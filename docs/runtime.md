# Runtime and context limits

[CLI reference](cli.md) · [Sync and checkpoints](workspace.md) · [Model contract](../README.md#model-contract)

| | Coding session | Disposable `run` |
| --- | --- | --- |
| Files | `/work`, filtered copy or empty with `--isolated` | `/tmp`, discarded at the end |
| Environment | Rust, Cargo, Python 3 and GCC | Minimal Debian with Bash |
| Sandbox | 1 CPU, 1 GiB RAM, 256 MiB `/work` | 0.5 CPU, 128 MiB RAM, 64 MiB `/tmp` |
| Time | 1 hour per prompt, 24 hours per invocation | 15 minutes per task |
| Turns / Bash timeout | No default turn cap in source (96 in v0.0.4) / 120 seconds by default | 24 per task / 30 seconds |
| Context | Summarize older history near 80% of the local budget | Drop oldest complete exchanges when over budget |

**Sandbox.** Bash runs as a non-root user in offline Docker, never on the host. There are no writable host mounts or online package downloads. Every call starts a new shell: files survive between calls, shell variables do not. Each coding prompt gets a fresh container when a tool is first needed. All four tools share its working files. The CLI itself runs on the host and connects to OpenAI. Docker may pull images before startup; the running tools have no internet access (`--network=none`).

**Project instructions.** OneTool does not automatically load `AGENTS.md` or `SKILL.md`. In a synchronized project you can ask it to read an eligible file as reference. Put trusted requirements directly in the prompt or a reviewed task file, for example `onetool --file tasks.md`. The file supplies user tasks, not system instructions. The built-in [coding instructions](../README.md#model-contract) are saved when a session starts; resuming reuses them.

**Model streams.** A response can keep streaming past two minutes. Reads time out after 40 seconds without data; one model call has a ten-minute total limit including backoff. Connection failures, interrupted streams and HTTP 408, 429 or 5xx responses allow up to three attempts total. Retrying sends the same model input again and may consume additional tokens. It does not rerun Bash. Only a validated completion can trigger a command. If the prompt pauses, run `onetool --resume NAME -i` from the original directory. `--command-seconds` controls Bash, not the model.

## Context and compaction

**Context windows.** OneTool uses **828,000 tokens** for `gpt-6.3-astra`, `gpt-6.2-sol`, `gpt-6.2-astra`, `gpt-6.1-terra` and `gpt-6.1-sol`. This local override takes precedence over the catalog window in `onetool models`, `run`, and new or resumed coding sessions. It does not change server-side limits. For other models, OneTool uses the [OpenAI model catalog](https://developers.openai.com/api/reference/resources/models/methods/list) and displays `context unknown` when no window is available.

**Local budgets.** These are conservative serialized-byte limits, not exact token counts. OneTool honors a reported effective percentage and automatic compaction limit, allows one serialized byte per available token up to 2 MiB, and targets 80% of that budget. If metadata is unavailable, the default fallback is 96 KiB. `--context-kib` can lower a known session budget or set a limit when the window is unknown.

**Compaction and caching.** A separate tool-free model request summarizes older session history. OneTool keeps the original goal, current task and recent complete exchanges that fit. Earlier history is archived locally. Summaries can lose detail and use plan quota. A stable request prefix helps OpenAI reuse input tokens; `cached=0` is normal. OneTool never reuses cached Bash results.

## Turn limits and pauses

**Coding turns (source build).** By default, the loop continues until the model answers, you cancel, or a deadline, error or no-progress guard pauses it. More turns can consume more quota. Set `--turns N` to cap each prompt for this invocation (positive integer, including the final answer). If the last allowed turn runs a tool, its result is checkpointed before pausing. Resume without the flag to continue uncapped or supply a fresh allowance. Turn numbering includes saved tool calls and proposed answers withheld for repair; a new task starts at 1. Engine checks do not consume model turns. This is separate from the one-hour prompt deadline and does not change disposable `run`.

**Limits.** Set `--command-seconds` (1–600) or `--context-kib` (64–2048, optional) per coding invocation. Repeat custom limits when resuming. An invalid summary or exhausted budget pauses the session. OneTool compares recent cycles of one to three tool calls and their captured results. It warns on the second matching cycle and stops on the third. Four-tool sessions also match equivalent literal `cat` reads and whitespace variants of simple Cargo and Python test commands. This comparison never changes the command executed. A changed project snapshot clears the cycle history. The guard starts fresh on resume; disposable runs compare command results only.
