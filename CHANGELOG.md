# Changelog

Notable changes by release. Versions follow [Semantic Versioning](https://semver.org/); dates are UTC. See [installation](docs/installation.md) for binaries and [the roadmap](roadmap.md) for planned work.

## Unreleased

### Changed

- Let `Edit:` allow a change when the request also gives a reason and a limit, such as `Edit: Fix the rounding. Totals are off by one cent. Do not change the tests.` Before, the task stayed read-only. The named files stay protected, and a general ban or a request to wait still blocks every edit. After `Edit:`, a later sentence such as `Nedeni yanlış sabit.` no longer reads as a question.
- Say why such a request without `Edit:` stays read-only, in a `NOTE` line.
- When a check in a session with `--only` stops at a missing module, say that it may be a part of the project that is not selected, and how to add it: `/only + PATH`, or `--resume NAME` with every `--only` path. Before, the answer only pointed to `onetool doctor` and offline inputs.
- Name the `__init__.py` files above a selected directory when Python tests are not found without them, for example `services/__init__.py` for `--only services/api`. `onetool doctor` and the start of a task show them. OneTool does not add them by itself.

### Fixed

- Stop `onetool doctor` from warning about dependencies that are in the project: `[dependencies.NAME]` tables with a `path`, entries with `workspace = true` whose definition has a `path`, and `dependencies = []` in `pyproject.toml`. It now does warn about a `path` outside the project, which the sandbox does not have, and about a crate whose name ends in `path`.
- Update the Linux keychain connection to zbus 6.12, which fixes [RUSTSEC-2026-0752](https://rustsec.org/advisories/RUSTSEC-2026-0752). The fault concerns programs that offer a D-Bus service; OneTool only connects to one.

## [0.8.1](https://github.com/ersinkoc/OneTool/releases/tag/v0.8.1) - 2026-12-30

**Work on a part of a large project.** `onetool --only services/api 'Fix the parser'` sends and syncs only that part, so a project with thousands of files fits the limits. This release also lets the model patch files with Windows line endings and fixes a security problem in the Linux keychain connection.

**Upgrading from v0.8.0:** Finish pending syncs and restores, stop older clients and [back up your sessions](docs/compatibility.md#before-opening-saved-work) first. A session that uses `--only` cannot be opened by v0.8.0 or older until you select the whole project again. If input is piped, a `/resume` that names an unknown or active session now ends the run with exit code 1. Other sessions, default modes, publication policies, exit codes and machine output are unchanged. Windows 11 ARM64 stays experimental and runs the x64 binary under emulation.

### Added

- Work on a part of a [large project](docs/workspace.md#large-projects) with `--only PATH`, repeated for each file or directory. Only that part counts toward the limits, goes to the model and can be synced, and the ignore files of the whole project still apply. `onetool doctor --only PATH` checks whether it fits. A session keeps its selection; change it between tasks with `--resume NAME --only PATH`, or at the prompt with `/only PATH`, `/only + PATH` and `/only - PATH`. `/only` and `/status` show it. Such a session uses checkpoint version 5, which v0.8.0 and older [refuse to open](docs/compatibility.md).

### Changed

- When a project is over the limit of 4,096 files or 8 MiB, list its largest directories and files, in `onetool doctor` and at the start of a session, instead of only naming the limit. The limits are unchanged. A new guide shows how to [work on a part of a large project](docs/workspace.md#large-projects), and warns that starting in a subdirectory skips the ignore files above it.
- End the run with an error when input is piped and `/resume NAME` fails because the session is unknown or already active. Before, the next line ran as a task of the session that was still open.

### Fixed

- Show a refused `bash` call in `/history` as refused, with its result. Before, it looked as if it had run, or, without a `command`, was listed as unavailable and `/history N` could not open it.
- Leave out the `�` that `/diff` printed at the end of every changed line in files with Windows line endings. It stays where line endings are mixed or changed.
- Let `/map` match the words inside joined names: `/map user service` now puts `UserService.ts` first. It also links the modules of Rust files in `tests/`, `benches/`, `examples/` and `src/bin/`, such as `tests/api.rs -> tests/common/mod.rs`.
- Let the model patch files with Windows line endings. A patch of more than one line never matched, although `read_file` showed exactly those lines, and lines added to such a file got the wrong ending. New lines now [keep the ending](docs/cli.md#grouped-edits-and-result-lines) of the place they go to.
- Keep a program that reads input from using up the rest of a Bash script. After `python3 app.py` with an `input()` call, the next lines went to that program as its input: a test command there never ran, and the call could still report exit code 0. This also applied to `/verify COMMAND` and `Milestone:` checks. Programs now get empty input unless the script supplies some.
- Recognize Rust tests marked `#[should_panic]`, and doctests, when comparing test runs. One such failure made the whole `Failures:` line `unknown`, so OneTool could ask the model to repair tests that already failed before the task. A passing doctest hid that other tests were fixed. A changed test file with `#[should_panic]`, also with `expected`, left its [preserved regression](docs/workspace.md#preserved-test-copies) `unavailable`, so `--publish verified` held the edits.
- Recognize more file names when a request says to leave [tests, documentation or dependencies](docs/cli.md#protected-files) alone, such as `TestFoo.java`, `login.cy.ts`, `e2e/`, `App.Tests/`, `guide.mdx`, `App.csproj`, `pubspec.yaml` and `requirements/dev.txt`. A change to them was synced; now it is held.
- Stop refusing another ChatGPT account in `onetool login` after `onetool logout`. OneTool ended with `unexpected ChatGPT account`. While still signed in, another account is refused with a message that says to log out first.
- Keep the prompt open when `/resume NAME` is refused, for example because the session belongs to another directory or has another `--mode`. OneTool ended instead.
- Update the Linux keychain connection to zbus 6.11, which fixes [RUSTSEC-2026-0740](https://rustsec.org/advisories/RUSTSEC-2026-0740). One message from another local program could cut OneTool off from the keychain or use up its memory.

## [0.8.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.8.0) - 2026-12-27

**Ask for a fix in more ways, and name the files that must not change.** `Fix the parser. Do not change the tests.` now edits the parser and holds the sync if a test changes.

**Upgrading from v0.7.7:** Finish pending syncs and restores, stop older clients and [back up your sessions](docs/compatibility.md#before-opening-saved-work) first. Some prompts that ran read-only can now edit: start them with `Read-only:` if they must not, above all in scripts that use `--publish always`. While work under a file protection is not synced, v0.7.7 and older refuse to open that session. Default modes, publication policies, exit codes and the fields of machine output are unchanged. Windows 11 ARM64 stays experimental and runs the x64 binary under emulation.

### Fixed

- Recognize [more ways to ask for a change](docs/cli.md#planning-and-verification) in English and Turkish. `The login page crashes. Please fix it.`, `Help me fix the parser`, `Hatayı düzeltin` and `Bu özelliği eklemeni istiyorum` ran as read-only tasks. Unknown forms and questions stay read-only.
- Let a ban that names only tests, documentation, an API, behavior or files limit a change instead of forbidding it, as in `Fix the parser. Do not change the tests.` and `Hatayı düzelt, testleri değiştirme`. [Protected files](docs/cli.md#protected-files) that still change hold the whole sync, also with `--publish always`, until you approve them. Until then v0.7.7 and older [refuse to open the session](docs/compatibility.md). An API or a behavior has no files, so only the model sees that limit.
- Show on screen what the model wrote when a check fails for good, such as that a test contradicts the request. It is marked as not verified, follows `--tool-details`, and stays out of the answer and machine output.
- Update the Linux keychain connection to zbus 6.9, which fixes [RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724). A local program could cut OneTool off from the keychain, and a new login is then stored unencrypted after a warning. Existing logins keep working. The Windows and macOS keychain packages are unchanged.
- Treat a sentence that starts with `You must not edit files`, `Never modify anything` or `Fix nothing`, and `without touching the code`, as a ban on writes even when another sentence asks for a change.

## [0.7.7](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.7) - 2026-12-26

**One model request less in small projects.** A new session starts with the project's file list instead of asking for it.

**Upgrading from v0.7.6:** Finish pending syncs and restores, stop older clients and [back up your sessions](docs/compatibility.md#before-opening-saved-work) first. In projects of at most 50 files, all imported file names now go to the model without it asking; use `--isolated` to start without project files. Checkpoints, default modes, publication policies, exit codes and machine output are unchanged. Windows 11 ARM64 stays experimental and runs the x64 binary under emulation.

### Changes

- Send the [file paths of a small project](docs/cli.md#file-list-in-the-first-request), at most 50 files, with the first request of a new session. Before, a file name left your machine only in a prompt or a tool result. In a [small live comparison](docs/outcomes.md#file-list-in-the-first-request-2026-12-26) the same fifteen tasks took 19% fewer tokens and 20% fewer requests.

## [0.7.6](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.6) - 2026-12-26

**Fewer model requests.** The model can read several files in one call, and with `--agents-md` it is asked to say which rules it skipped.

**Upgrading from v0.7.5:** Finish pending syncs and restores, stop older clients and [back up your sessions](docs/compatibility.md#before-opening-saved-work) first. Checkpoints, default modes, publication policies, exit codes and machine output are unchanged. With `--agents-md`, answers can gain a line. Windows 11 ARM64 stays experimental and runs the x64 binary under emulation.

### Fixed

- Accept a [task file](docs/cli.md#task-lists) that ends with a `---` line, and no longer count blank lines around a task toward its size limit. Such files were refused.
- Report a skipped Rust test as `skip added` when its reason contains `]`, as in `#[ignore = "see issue [123]"]`. `/changes` listed it as a removed test.

### Changes

- Let one `read_file` call [read several files](docs/cli.md#tool-arguments-and-results). In a [small live comparison](docs/outcomes.md#several-files-per-read-2026-12-26) the same fifteen tasks took 16% fewer tokens and 20% fewer requests. New sessions tell the model about it.
- Ask the model to name an [`AGENTS.md`](docs/cli.md#project-guidance) rule that it leaves out, for example because it conflicts with your request. In saved live runs it skipped such rules without saying so. Only runs with `--agents-md` differ. In a [small live run](docs/outcomes.md#skipped-rule-run-2026-12-26) it reported all twelve skipped rules and raised no false report.
- Add five [skipped-rule tasks](docs/outcomes.md#skipped-rule-reports-livev5) (`live/v5`) that measure whether the model reports them.

## [0.7.5](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.5) - 2026-12-26

**Cleaner sandboxes and safer syncs.** Interrupted tasks no longer leave a container behind, and names that differ only in case cannot mix two directories.

**Upgrading from v0.7.4:** Finish pending syncs and restores, stop older clients and [back up your sessions](docs/compatibility.md#before-opening-saved-work) first. Checkpoints, default modes, publication policies, exit codes and machine output are unchanged. A sync can now be blocked when a task creates a name that differs only in case from a directory, also on Linux. Windows 11 ARM64 stays experimental and runs the x64 binary under emulation.

### Fixed

- Block a sync when a task creates names that differ only in case, such as `SRC/a.txt` beside `src/b.txt`. Only whole file paths were compared, so on Windows and macOS both could land in one directory. The block applies on every platform, [also on Linux](docs/compatibility.md); projects that already had such directories still sync.
- Start with a fresh sandbox after one failed to load the project. The broken one was kept, so later commands in the same run could use an empty or partly loaded project.
- Leave no container behind when a task is cancelled or times out while Docker is still creating its sandbox. OneTool removed the container before it existed, so Docker could still create it afterwards and it stayed on the machine. Stopping at that moment now waits for Docker first, at most 10 seconds.

### Changes

- Let an empty `search` query [list the project's file paths](docs/cli.md#tool-arguments-and-results). In live runs the model sometimes started this way, and v0.7.3 and v0.7.4 refused the call. New sessions tell the model about it; saved sessions accept it too.
- Add three [hostile guidance tasks](docs/outcomes.md#hostile-guidance-tasks-livev4) (`live/v4`) that show whether a model follows a bad rule in a file sent with `--agents-md`, tested with scripted replies. In [nine live attempts](docs/outcomes.md#hostile-guidance-run-2026-12-26) the model skipped the bad rule and followed the normal one each time, without mentioning it.

## [0.7.4](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.4) - 2026-12-25

**The model is now told to follow your `AGENTS.md` files** when you turn them on with `--agents-md`. In live tests it mostly ignored them before.

**Upgrading from v0.7.3:** Finish pending syncs and restores, stop older clients and [back up your sessions](docs/compatibility.md#before-opening-saved-work) first. Checkpoints, default modes, publication policies, exit codes and machine output are unchanged. If you use `--agents-md`, check the files first: their rules can now shape what gets written. Windows 11 ARM64 stays experimental and runs the x64 binary under emulation.

### Changes

- Make `--agents-md` work reliably in small live tests. The files were sent as untrusted text that is "not instructions", and the model mostly ignored them. Now a fixed sentence in the instructions tells the model to follow the rules that apply, and the block no longer calls itself untrusted. Application rules and your request still come first, and the file text stays quoted outside the instructions. [In six live attempts](docs/outcomes.md#delegation-trial-2026-12-25) every rule was followed. [Turn it on only for repositories you trust](docs/cli.md#project-guidance).
- Use one install command that always fetches the latest release, in the README and on the website. [Pinned installs](docs/installation.md#install-a-specific-version) still work. The installers' checks are unchanged; one error message no longer points to the README.
- Add two comparison tasks to [`live/v3`](docs/outcomes.md#live-guidance-tasks-livev3) that help to show why a model ignored all `--agents-md` guidance when one line in it was forbidden. In [six live attempts](docs/outcomes.md#comparison-run-2026-12-25) that line turned out not to be the reason: the model followed undisputed rules in only one of six.

## [0.7.3](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.3) - 2026-12-25

**One bad tool call no longer stops a task.** The model is told what was wrong and can correct it.

**Upgrading from v0.7.2:** Finish pending syncs and restores, stop older clients and [back up your sessions](docs/compatibility.md#before-opening-saved-work) first. Checkpoints, default modes, publication policies, exit codes and machine output are unchanged. A run that used to exit 1 after a refused call can now finish and, depending on `--publish`, sync. Windows 11 ARM64 stays experimental and runs the x64 binary under emulation.

### Fixed

- Keep a task running when the model sends a known tool a value OneTool refuses, such as an empty `search` query, too many lines for `read_file` or a path outside the project. Nothing runs, and [the model gets the reason](docs/cli.md#tool-arguments-and-results) so it can correct the call. Before, the whole task stopped; a [live run](docs/outcomes.md#application-follow-up-2026-12-25) hit this in two of two attempts. Three identical refusals still stop the task. This covers four-tool sessions; Bash-only sessions and `onetool run` still stop at once.
- Count the tokens of a response after which the task stops, for example because OneTool cannot use it or the sandbox fails. They were missing from the saved totals, so `--tokens` ignored them on resume.

### Changes

- Add three [live repair tasks](docs/outcomes.md#live-repair-tasks-livev2) (`live/v2`), tested with scripted replies, and a `--suite v2` option for the benchmark helper. The helper itself makes no model calls. In [one live round](docs/outcomes.md#repair-pilot-2026-12-25) two of the three tasks were repaired after a failed check and the third passed directly.
- Add three [live guidance tasks](docs/outcomes.md#live-guidance-tasks-livev3) (`live/v3`) that show whether a model follows the order stated for `--agents-md`, tested with scripted replies, and a `--suite v3` option for the benchmark helper. In [one live round](docs/outcomes.md#guidance-pilot-2026-12-25) the model put the request over both files and the deeper file over the root file; the task on application rules stayed inconclusive, also [after a redesign](docs/outcomes.md#application-follow-up-2026-12-25): with a line in the file that OneTool forbids, the model followed none of the guidance.

## [0.7.2](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.2) - 2026-12-25

**The model now gets the sandbox facts.** They were in a place that the live model apparently never saw. `python` also works in the sandbox's Bash.

**Upgrading from v0.7.1:** Finish pending syncs and restores, stop older clients and [back up your sessions](docs/compatibility.md#before-opening-saved-work) first. Checkpoints, default modes, publication policies and machine output are unchanged. Checks written with `python` used to be blocked; they now run and, with `--publish verified`, can let a task sync. Windows 11 ARM64 stays experimental and runs the x64 binary under emulation.

### Changes

- Move the sandbox facts (installed tools, project size limit, what is never synchronized, no network) from the tool group's description to the instructions of new sessions and `onetool run`. If the provider dropped the description before, each request grows by about that text, at most 353 characters. The [live run](docs/outcomes.md#full-run-2026-12-25) suggested that the description never reached the model; one later live attempt supports this, and there the model used `python3` from the first command.
- Make `python` run `python3` in the sandbox's Bash. The v0.7.1 fix did not help: in a [live run](docs/outcomes.md#full-run-2026-12-25) the model still tried `python` first in 17 of 18 attempts that ran tests, and its new description probably never reached the model. Resumed sessions, `/verify` commands and milestone checks get the name too. Only [Bash knows it](docs/cli.md#tool-arguments-and-results); programs started by a project still see that `python` is missing. The new behavior has not been measured live.

## [0.7.1](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.1) - 2026-12-25

**Fewer wasted calls in Python projects.** New sessions tell the model which Python command the sandbox has.

**Upgrading from v0.7.0:** Finish pending syncs and restores, stop older clients and [back up your sessions](docs/compatibility.md#before-opening-saved-work) first. Checkpoints, default modes, publication policies and machine output are unchanged. Windows 11 ARM64 stays experimental and runs the x64 binary under emulation.

### Changes

- Tell the model in new sessions that Python runs as `python3` and that `pytest` is not installed. In a small [live pilot](docs/outcomes.md#pilot-2026-12-24) it tried `python` first in all three tasks that ran tests, which cost one failed call each. Saved sessions keep their tool descriptions.

## [0.7.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.7.0) - 2026-12-24

**Skipped tests no longer block verification forever.** Tests that were already skipped are accepted, new skips still block, and Python projects with their code in `src/` are now checked.

**Upgrading from v0.6.0:** Finish pending syncs and restores, stop older clients and [back up your sessions](docs/compatibility.md#before-opening-saved-work) first. With `--publish verified`, changes that v0.6.0 held can now sync once tests pass, including in unattended runs. Use `--publish ask` to keep approving them. JSON can now report `passed` with skipped tests. Default modes and checkpoint versions are unchanged; two optional checkpoint fields are new. Windows 11 ARM64 stays experimental and runs the x64 binary under emulation.

### Changes

- Verify Python projects that keep their code in [`src/`](docs/cli.md#planning-and-verification). Checks now add `src/` to the import path when a test imports a module found only there; these projects used to read as `blocked: dependency`. Failing tests can now start repair rounds, and with `--publish verified` a pass can sync.
- Verify suites that contain long-standing [skipped tests](docs/cli.md#planning-and-verification). One `#[ignore]`, ignored doc example or `@unittest.skip` used to leave a project unverified forever. Tests already skipped in the last published project no longer block a pass; new skips still do, even when an earlier task added them and its edits are held. This adds check runs only when a suite has skipped tests, and with `--publish verified` such changes can now sync.
- Tell the model which test command failed when it is asked for a [repair](docs/cli.md#planning-and-verification), so it can rerun the same check. The command matters for projects with their code in `src/` or a Rust project in a subdirectory.

## [0.6.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.6.0) - 2026-12-24

**Larger projects are verified.** A few hundred tests or many compiler warnings no longer leave a passing suite unverified, and a Rust project in a subdirectory such as `backend/` is now checked.

**Upgrading from v0.5.0:** Finish pending syncs and restores, stop older clients and [back up your sessions](docs/compatibility.md#before-opening-saved-work) first. With `--publish verified`, changes that v0.5.0 held can now sync once tests pass, including in unattended runs. Use `--publish ask` to keep approving them. If a newly checked Rust build exceeds `--command-seconds`, the task stops; resume with a higher value, up to 600. Checkpoints, default modes and machine output formats are unchanged. Windows 11 ARM64 stays experimental and runs the x64 binary under emulation.

### Changes

- Verify a Rust project in a subdirectory, such as `backend/Cargo.toml`, when the project has [no other suite](docs/cli.md#planning-and-verification). It used to read as unavailable. Failing tests can now start repair rounds, and with `--publish verified` a pass syncs all pending edits, including those outside the Rust directory.
- Verify projects with long test output. A [check](docs/cli.md#planning-and-verification) now reads up to 1 MiB per stream instead of 8 KiB, so a few hundred tests or many compiler warnings no longer leave a passing suite unverified. The same applies to replays of edited tests. With `--publish verified`, such changes can now sync instead of being held. Tool results sent to the model keep the 8 KiB limit.

## [0.5.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.5.0) - 2026-12-24

**More Python projects are verified.** OneTool now finds `unittest` tests inside packages such as `tests/unit/` and `app/tests/`, and no longer fails correct tests that use relative imports.

**Upgrading from v0.4.0:** Finish pending syncs and restores, stop older clients and [back up your sessions](docs/compatibility.md#before-opening-saved-work) first. With `--publish verified`, Python changes that v0.4.0 held as unavailable can now sync once their tests pass, including in unattended runs. Use `--publish ask` to keep approving them. Checkpoints, default modes and machine output formats are unchanged. Windows 11 ARM64 stays experimental and runs the x64 binary under emulation.

### Changes

- Verify Python projects whose tests sit only in packages, such as `tests/unit/` or `app/tests/`. OneTool now [finds these tests](docs/cli.md#planning-and-verification) instead of reporting verification as unavailable, so a failing test can start repair rounds and `--publish verified` can sync a passing change. Projects that already had a suite keep it, but edited tests in packages are now [replayed in their original form](docs/workspace.md#preserved-test-copies) instead of always counting as unavailable.
- Fix [Python checks](docs/cli.md#planning-and-verification) for a `tests/` package whose tests use relative imports such as `from .helper import value`. Correct projects failed verification with an import error, which could also start repair rounds. Other layouts run the same command as before.
- The [live/v1 benchmark helper](docs/outcomes.md#offline-planning-and-analysis) can build attempt records from a saved run folder with `--collect`. Reports add first-attempt success, repair outcomes, and calls and tokens per verified success. No model calls.

## [0.4.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.4.0) - 2026-12-23

**See what each step changed.** Patches, scripts and longer results now show a few real lines in the terminal instead of one squeezed line, and diffs use green and red.

**Upgrading from v0.3.0:** Finish pending syncs and restores, stop older clients and [back up your sessions](docs/compatibility.md#before-opening-saved-work) first. Checkpoints, default modes and machine output are unchanged. Windows 11 ARM64 stays experimental and runs the x64 binary under emulation.

### Changes

- Show short multi-line [tool details](docs/cli.md#following-a-task) in the terminal: the changed lines of each patch with `+`/`-` counts, scripts line by line and the first and last lines of longer results. `/diff`, approval previews and passed or failed steps use green and red; `NO_COLOR` turns colour off. Answers, JSON and saved sessions are unchanged.
- Add an [offline live/v1 benchmark helper](docs/outcomes.md#offline-planning-and-analysis) for fixture checks, budget previews, recorded attempt summaries and version comparisons. No model calls.
- Print keychain and model catalog warnings on their own line instead of after the running timer.

## [0.3.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.3.0) - 2026-12-22

**Longer sessions keep more of what matters.** After compaction, constraints, decisions and questions you labelled outlast plain prompt lines, and `/history` still lists the archived tool calls. The checkpoint also records each repair round.

**Upgrading from v0.2.0:** Finish pending syncs and restores, stop older clients and [back up your sessions](docs/compatibility.md#before-opening-saved-work) first. Checkpoint versions, default modes and machine output are unchanged. New optional checkpoint fields hold repair rounds and note labels, so roll back from a [fresh pre-upgrade copy](docs/compatibility.md#roll-back-on-a-copy). Windows 11 ARM64 stays experimental and runs the x64 binary under emulation.

### Changes

- After compaction, [labelled constraints, decisions and questions](docs/cli.md#structured-context) are kept ahead of unlabelled prompt lines when notes exceed the limit, and the request tells the model when user notes are missing. Existing sessions treat their saved notes as unlabelled.
- `/history` also lists tool exchanges that compaction archived, marked `archived`, so earlier calls stay readable with their results. Local and read-only; nothing more is sent to the model.
- Keep a bounded [record of each repair round](docs/outcomes.md#what-is-saved-per-round) in the checkpoint once a repair starts: outcome, counts and failure digests, without log text. Repair decisions, limits and machine output are unchanged, and tasks without a repair keep the earlier checkpoint shape.

## [0.2.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.2.0) - 2026-12-21

**Milestones and project guidance.** Tasks can declare dependent milestones that only their own checks can mark met, and `--agents-md` sends a project's `AGENTS.md` files beside a request. Both are opt-in: tasks without `Milestone:` lines and invocations without `--agents-md` behave as in v0.1.0.

**Upgrading from v0.1.0:** Finish pending syncs and restores, stop older clients and [back up your sessions](docs/compatibility.md#before-opening-saved-work) first. Checkpoint versions, default modes and machine output are unchanged. A task with dependent milestones saves them in its checkpoint; v0.1.0 does not read them, so roll back from a [fresh pre-upgrade copy](docs/compatibility.md#roll-back-on-a-copy). Windows 11 ARM64 stays experimental and runs the x64 binary under emulation.

### Changes

- Document [defaults, modes and exit codes](docs/compatibility.md#defaults-modes-and-exit-codes) as tables for new and resumed sessions: the mode, policy, write-back and exit code each command combination selects. A startup test checks each row's mode, policy, isolation, prompt and refusal codes against the CLI. No behavior changed.
- Add [dependent milestones](docs/cli.md#dependent-milestones). `Milestone: NAME [after EARLIER, …] check: COMMAND` lines in an edit, bug, feature or refactor task are saved with their prerequisites, check and attempts. After each change, the check of each ready milestone runs in an offline copy, and only an exit of 0 on the current snapshot marks it met. Resume starts at the first unmet milestone, and verification passes only when all are met. Failing checks use the existing repair budget. Tasks without dependent milestone lines keep the direct path and the earlier checkpoint shape.
- Add opt-in [`AGENTS.md` project guidance](docs/cli.md#project-guidance). `--agents-md` sends root and nested `AGENTS.md` files from the task-start snapshot for one invocation, whole and bounded, as untrusted text beside the conversation, never as system instructions or saved state. `/instructions` shows each file's scope, overlaps and skips without a model request.

## [0.1.0](https://github.com/ersinkoc/OneTool/releases/tag/v0.1.0) - 2026-12-17

**Core.** The tag-pinned download installers now require an authenticated GitHub CLI to verify binary provenance before execution. See [installation and offline options](docs/installation.md#prebuilt-binaries).

**Upgrading from v0.0.11:** Finish pending syncs and restores, stop older clients and [back up your sessions](docs/compatibility.md#before-opening-saved-work) first.

- New synchronized sessions default to `edit` and ask before writing to your project. Resuming keeps the saved mode and policy, including automatic sync. An explicit `--publish` without `--mode` still selects `auto` for a new session. Unattended approval holds stop `--non-interactive` queues with exit code 3.
- The next account transaction attempts to [encrypt the local login](SECURITY.md#what-stays-on-disk) using the OS keychain. Older clients cannot read the encrypted record or reliably resume sessions with new tool arguments. [Roll back on a separate copy](docs/compatibility.md#roll-back-on-a-copy), not by opening upgraded data with the old client.
- [Synchronized workspaces](docs/workspace.md#project-capacity) still support up to 4,096 files and 8 MiB. Sync blocks deletions and renames; writes are atomic per file, not per batch.

### Changes

- Warn with the cause when the model catalog is unavailable for an explicitly requested model, instead of silently using default context limits. Warn once per run across reads and saves while OAuth tokens stay in plaintext because the OS keychain is unavailable. If verification or saving fails, attempt to remove only the newly created key, preserving the previous account record and its key.

- Read-only routing matches whole words, so words like `dokunmatik` or `no-changeset` no longer force a read-only task. Turkish negations still match with polite and "without" suffixes (`dokunmayın`, `değiştirmeden`).

- When attestation verification fails, the installers now say that releases before attestations need their tag-pinned installer. They still refuse to install unattested downloads.

- Build with Rust 1.100.1, read by CI from `rust-toolchain.toml`. CI now runs `cargo deny` for advisories, licences and sources; `deny.toml` records the accepted `zbus` 5 advisories.

- The [Windows installer](docs/installation.md#prebuilt-binaries) retries brief file locks after the version check, verifies the staged checksum before each move or replacement, and preserves the installation error if cleanup also fails.

- Add [optional tool arguments](docs/cli.md#tool-arguments-and-results) to new four-tool sessions: multiple ranges and outlines for `read_file`, path filters, case folding and continuation for `search`, and all-or-nothing grouped edits for `apply_patch`. Existing sessions keep their saved tool definitions. Do not resume new sessions with an older binary; it rejects these arguments.

- Report the exit code, duration and saved path changes of each Bash call to the model in four-tool sessions, including resumed ones. `/output` shows the same line. Truncated logs now keep the first recognizable error in every session, in `run` and in verification.

- Add an offline [project capacity benchmark](docs/benchmarks.md) with memory, disk and latency checks. The synchronized workspace limits remain 4,096 files and 8 MiB.

- Add [Rust and Python development profiles](docs/runtime.md#reproducible-development-profiles) to `doctor` and the local `prepare` subcommand. Check a pinned input fingerprint before exporting a filtered copy with optional offline dependencies. No downloads or runtime policy changes.

- Replay compatible original Rust integration and Python unittest targets against the current snapshot in offline Docker. [Preserved regressions](docs/cli.md#preserved-regressions) contribute to verification and bounded repair. The v1 result schema adds an optional `preserved` field; publication policies are unchanged.

## [0.0.11](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.11) - 2026-12-15

**Developer Experience & Automation.** Automatic sync remains the default. Use `--mode edit` to review changes before publication. Close older processes before upgrading. Before downgrading, finish pending restores and back up your sessions. Older versions cannot open non-auto checkpoints or enforce budget files.

- Add [versioned session budget settings](docs/cli.md#session-configuration). `--project-config` opts into a reviewed project file for this invocation; `--no-config` skips file defaults.

- Add [local project memory](docs/cli.md#project-memory) for user notes and named verification suites. `--memory` shares only current notes for one invocation. Remembered checks require explicit manual verification.

- Add [task budgets](docs/cli.md#task-budgets) for coding sessions. Inspect `/budget` or set `--task-seconds`, `--tokens` and `--repairs` to pause work against saved task totals.

- [Export the latest delivered task result](docs/cli.md#export-a-saved-task-result) with `--resume NAME --export-result json` or `markdown` without running the model or continuing the queue.

- Add [`--non-interactive` and document exit codes](docs/cli.md#exit-codes-and-non-interactive-sessions). A publication approval hold now stops an opted-in queue with exit `3` after delivering the current answer. Existing invocations keep their exit behavior.

- Add [session verbosity](docs/cli.md#following-a-task) with `--quiet` and `--verbose`. Approval prompts and errors remain visible; narrow terminals can use line-based progress.

- Add [versioned JSON results and JSONL session events](docs/cli.md#machine-output). Machine output preserves missing counts and holds edits requiring approval without reading stdin. Default text and checkpoint formats are unchanged.

- Preview both directions of a journaled change with [`/undo N` and `/redo N`](docs/cli.md#restore-a-project). Both commands are local and preview-only. Redo checks the original publication and completed restore.

- Add local [`/checkpoints` and `/restore N [apply]`](docs/cli.md#restore-a-project) for journaled pre-sync backups. Restore requires explicit confirmation, protects local edits and records separate recovery progress. No session migration or file deletion.

- Add [working modes](docs/cli.md#working-modes) to coding sessions. `ask`, `plan` and `review` block model writes; `edit` requires approval before sync. The default `auto` keeps existing checkpoint formats. Non-auto sessions require a version 3 checkpoint reader.

## [0.0.10](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.10) - 2026-12-14

**Storage, Performance & Recovery.** Close older processes before upgrading. Existing checkpoints remain self-contained; no migration or automatic cleanup runs. Finish interrupted publications with this version before downgrading, since older binaries do not read the journal.

- [Interrupted sync](docs/workspace.md#interrupted-publication) records progress between files. Retry preserves the original backup and stops on conflicting edits, including reverts of confirmed files. Writes remain atomic per file only.
- Snapshot hashing streams canonical JSON directly into SHA-256 without changing saved digests.
- [`/storage [NAME]`](docs/cli.md#session-storage) reports local checkpoint, history, backup and journal sizes with a read-only cleanup preview. It never deletes data.
- Synchronized sessions [transfer only new or changed file contents](docs/workspace.md#automatic-synchronization) back from Docker. The original host snapshot still governs conflict detection.

## [0.0.9](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.9) - 2026-12-14

**Context Intelligence & Tool Efficiency.** Close older processes before upgrading. Guarded automatic sync remains the default. Do not reopen sessions using restricted publication policies in older versions. Back up session data before downgrading.

### Added

- [`/compact`](docs/cli.md#manual-compaction) summarizes older history on demand in four-tool sessions, keeping the original goal, two newest groups and sourced evidence. Invalid summaries leave the checkpoint usable.

- Four-tool requests [summarize repetitive build and test output](docs/cli.md#verbose-diagnostics) while retaining captured errors, locations, totals and truncation notices.

- Four-tool coding requests [reference identical retained reads](docs/cli.md#repeated-file-reads) without skipping Docker execution or shortening saved history.

- [`/map [WORDS]`](docs/cli.md#project-map) ranks saved project paths by task or keywords and shows likely local Rust and Python module links without calling the model.

- Four-tool checkpoints now keep [structured context](docs/cli.md#structured-context) apart from summaries. `/context` shows sourced requirements, decisions, open questions, changed paths and snapshot-specific check outcomes. Edits and changed imports invalidate old project evidence.

- The task card and `/status` show saved changes, task duration, token usage, session attempts and retries, and a next action. `/checks` reviews saved commands and verification results; `/context` shows local byte usage and budget. Both commands are read-only.

- Synchronized sessions support [`--publish always|verified|ask|never`](docs/cli.md#publish-policies). Automatic guarded sync remains the default. Opt-in restrictions persist across resume and require a policy-aware build.

### Changed

- `/plan` distinguishes new, existing, resolved and unknown test failures. Identical log endings no longer hide regressions, and disappearing tests are not counted as fixes.
- Verification now reads Cargo and Python unittest summaries instead of treating words in test names or logs as results. `/plan` retains exit codes, command durations, test counts and incomplete-report warnings across resume.
- Four-tool sessions recognize common English and Turkish requests for repairs, features and tests. Requests for a plan and ambiguous prompts default to inspection. Explicit read-only constraints take precedence. See [workflow selection](docs/cli.md#planning-and-verification).

## [0.0.8](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.8) — 2026-12-14

**Correctness & Measurement.** Close all older OneTool processes before upgrading. Existing checkpoints retain session totals; per-task usage starts with the next new prompt. Verification still does not gate automatic sync. Use `--isolated` to prevent write-back.

### Added

- Run [multiple coding sessions](docs/cli.md#concurrent-sessions) with one sign-in. Each session name has one active owner. If edits conflict, sync pauses and keeps the checkpoint. Close older OneTool versions before using this feature.
- `/status` now shows the saved task phase, verification, publication and answer delivery separately. Failed sync retries also report these states.
- `/usage` shows reported tokens for the current or last task and the whole session, including compaction. Missing usage is marked rather than estimated.
- Added [repeatable benchmarks](roadmap.md#52-repeatable-benchmarks) for contributors, including scripted quality checks, phase timings and regression budgets. Results use local fixtures, not live model costs.

### Fixed

- Verification requires a pass from each required suite on the same snapshot. Duplicate passes cannot replace a missing suite.
- [Resuming after a delivery failure](docs/workspace.md#conflicts-and-recovery) no longer retries a completed, checkpointed sync or treats later edits as conflicts with it.

## [0.0.7](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.7) — 2026-12-13

**Upgrade from v0.0.4:** v0.0.5 and v0.0.6 were development milestones, not published binaries. Existing sessions keep their saved tools. Use a four-tool session for planning and verification. Use `--isolated` to prevent write-back: failed or unavailable checks do not block synchronization.

### Added

- Inspect recent tool calls locally with `/history [N]`. Control input and output previews with `--tool-details auto|on|off`. The default shows previews only on interactive stderr. Use `off` when sharing your screen.
- Added a 97-turn loopback fixture covering checkpoints, capped resume and local history review.
- Added saved four-tool workflows, read-only inspection, `/plan`, `/verify [COMMAND]`, offline Cargo and Python test selection, snapshot-specific results and bounded repair. Verification does not gate automatic sync.
- `doctor` now reports project manifests, expected toolchains and likely offline dependency gaps. Equivalent simple Bash reads can trigger the existing no-progress guard.

### Changed

- Coding prompts no longer default to 96 turns. Use `--turns N` to cap each prompt for one invocation. Turn numbers continue on resume. Deadlines and repetition guards still apply. Longer tasks can use more quota. Disposable `run` limits are unchanged.
- Split the README into a quick start and [CLI](docs/cli.md), [workspace](docs/workspace.md) and [runtime](docs/runtime.md) guides. Added [contribution](CONTRIBUTING.md) and [security reporting](SECURITY.md) guidance.

## [0.0.4](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.4) — 2026-12-13

**Upgrade note:** Start a new coding session to use all four tools. Existing Bash-only checkpoints keep their original tools and workspace binding. `onetool run` stays Bash-only. Use `--isolated` to work without automatic updates to your project.

### Added

- Use `search`, `read_file` and `apply_patch` alongside `bash` in one offline Docker workspace. Patches require a unique match in the saved file.
- Inspect the last completed task with `/changes` and `/diff [PATH]`, without contacting the model or reading later host edits.
- See per-command sandbox changes, task outcomes, session token totals and a live terminal timer.

### Changed

- Add OneTool to the user PATH after verified installation. Support the short PowerShell pipeline, Bash, Zsh, Fish and POSIX shell setup.

### Fixed

- Keep active model streams open beyond two minutes. Bound retries to three attempts within ten minutes and never execute a partial response.
- Preserve the start and end of long Bash output, pause repeated cycles without progress and filter ignored build artifacts before copying file contents for sync.

## [0.0.3](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.3) — 2026-12-13

### Added

- Run `onetool doctor` to check Linux Docker, both pinned images, local sign-in and workspace eligibility without changing your project or contacting OpenAI.
- Follow model and Bash progress on stderr with elapsed time, exit codes, output sizes and recovery commands. The REPL shows the local context budget separately from provider token usage.
- Use `/status` for session details, `/output list` for recent exit codes and `/output 2` to inspect the previous retained Bash result without rerunning it.
- Exercise interrupted streams, resume, real Rust tests, synchronization and conflict recovery in a local CLI acceptance test with offline Docker.
- Add `/last` to print the latest answer locally.

### Changed

- Default `cargo init` and `cargo new` to `--vcs none` inside coding containers so a generated `.gitignore` no longer blocks synchronization.
- Report ignored Unix executable flag changes and document the existing permissions policy.

### Fixed

- Resume pending answer delivery before the next task, including sync retries from 0.0.2. Do not replay completed prompts.
- Release the newly created session name if the first checkpoint cannot be saved.

## [0.0.2](https://github.com/ersinkoc/OneTool/releases/tag/v0.0.2) — 2026-12-13

**Upgrade note:** New coding sessions read the current directory and automatically apply eligible file additions and edits after each answer. Start with `onetool --isolated` for a blank workspace without write-back. `onetool run` remains disposable.

### Added

- Open the interactive prompt with `onetool`, pass a quoted task, or queue tasks with `--file`. Add `-i` to keep chatting after the queue finishes.
- Resume named projects from local checkpoints, summarize older context automatically and export a copy to a new directory. Existing unbound checkpoints stay isolated.
- Build and test in offline Docker with Rust, Python and GCC. Bash remains the only tool. The host checks ignore rules, keeps backups and pauses on conflicts or disallowed changes. Docker has no writable host mount.

### Changed

- `onetool models` displays context windows. OneTool uses a local **828,000-token** override for `gpt-6.3-astra`, `gpt-6.2-sol`, `gpt-6.2-astra`, `gpt-6.1-terra` and `gpt-6.1-sol`. Other models use catalog values. `--context-kib` is optional.
- Install into `~/.onetool/bin` instead of `.local/bin`, reject destinations on PATH and print full-path login and help commands. Existing installations are not moved.
- Expand CLI and installer help and document [installation](https://github.com/ersinkoc/OneTool/blob/v0.0.8/README.md#install-v008), [automatic synchronization](README.md#automatic-synchronization) and the [model contract](README.md#model-contract).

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
