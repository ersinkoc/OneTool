# Contributing to OneTool

[Code of conduct](CODE_OF_CONDUCT.md) · [Issue template](ISSUE_TEMPLATE.md) · [Pull request template](PULL_REQUEST_TEMPLATE.md)

Start with the [roadmap](roadmap.md) for planned work and [ideas.md](ideas.md) for proposals. For a new feature or compatibility change, open an [issue](https://github.com/ersinkoc/OneTool/issues) with a concrete task and expected outcome before a large implementation. Report sensitive issues [privately](SECURITY.md#reporting).

## Set up

Fork and clone the repository. Follow the [source build instructions](docs/installation.md#build-from-source). Run commands from the repository root. Full acceptance tests require Linux Docker and the pinned images. `onetool doctor` prints pull commands for missing images; a missing login is expected on test-only machines.

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -j 1 -- -D warnings
cargo test --locked --workspace --all-targets --all-features -j 1 -- --test-threads=1
```

Run expensive jobs one at a time. Tests use local model fixtures, not a live ChatGPT account. The full suite also runs the normal executable’s `doctor` command.

### Rust line coverage

With the same Docker prerequisites as the full suite, run:

```sh
rustup component add llvm-tools-preview
cargo install cargo-llvm-cov --locked
sh tests/coverage.sh
```

The check lists missing lines and fails if any instrumented Rust line on the current platform is uncovered. The Cargo workspace does not include `website/`. This is a target, not a measured result. The installer scripts are not Rust and need the separate native checks below.

### Focused acceptance tests

See [task outcome metrics](docs/outcomes.md) for the account-free `-Suite outcomes` runner and its PowerShell contract test. Keep scripted results separate from live evaluations.

Run `pwsh -NoProfile -File ./tests/automation.ps1 -ExitCriteria` with PowerShell 7.4+, Cargo and the Linux Docker prerequisites above for the v0.0.11 source checks. It validates redirected JSON and JSONL against local schemas and tests unattended approval with stdin held open, private previews, recovery after interruption and legacy resume. The fixtures use temporary projects and loopback responses, not a live account. Omit `-ExitCriteria` for the automation suite and schema checks alone.

Run `cargo test --locked -j 1 acceptance::turns:: -- --test-threads=1 --nocapture` to measure a 97-turn loopback task and check capped resume. The timing includes CLI startup, Docker and local checkpoint writes. Fixture usage is synthetic; it does not measure live inference costs.

Run `cargo test --locked -j 1 acceptance::coding_workflow -- --test-threads=1` for the coding workflow alone. This runs the CLI in fresh test processes with temporary account and project directories, a loopback model catalog and Responses stream, and real offline Linux Docker containers. The fixture deliberately interrupts the stream after a failing Rust test, resumes, repairs and retests the project, and checks synchronization and conflict recovery. No ChatGPT login is needed. The fixture transport is compiled only for tests.

See [project capacity benchmarks](docs/benchmarks.md) for the account-free `-Suite scale` workflow, resource budgets and rejection tests. The largest rejection case creates 65,536 temporary files; allow space for filesystem allocation beyond the 128 MiB payload.

### Installers

Use the [native acceptance matrix](docs/native-acceptance.md) for per-target installer, CLI and Docker checks. Record host-only results separately from full runs and Windows on Arm emulation.

Test installer changes with the matching native release binary: `sh tests/install.sh PATH_TO_BINARY` or `./tests/install.ps1 -Binary PATH_TO_BINARY`. The [Unix](tests/install.sh) and [Windows](tests/install.ps1) tests exercise the exact README install commands. A Rust test also compares the first JSON block and the quoted `run` instructions in the [model contract](README.md#model-contract) to the model request.

## Submit a pull request

1. Use a topic branch and keep changes focused. Add a regression test for bug fixes.
2. Preserve offline tool execution, existing checkpoints and guarded sync. Explain changes to CLI or data formats and provide migration notes when needed.
3. Update affected help and guides. Put user-visible changes under [Unreleased](CHANGELOG.md#unreleased). Link evidence when checking off a roadmap item.
4. Describe the behavior before and after, link the issue, and list commands run, platform, results and any skipped checks. Use synthetic examples, not real project data.

For release candidates, use the [release checklist](roadmap.md#verification-and-release-checklist). Contributions are made under the project’s [MIT license](LICENSE).
