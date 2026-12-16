# OneTool — Quality & Currency Audit

**Audited commit:** `3cb0612` (`main`, clean working tree at time of writing) · **Date:** 2026-12-16 · **Mode:** read-only

> HEAD moved from `f75c0be` (with uncommitted changes) to `3cb0612` during the audit. All `file:line` references below were re-checked against `3cb0612`.

---

## 1. Executive Summary

| | |
|---|---|
| **Overall score** | **75.1 / 100** |
| **Grade** | **B** (lower edge) |
| **Verdict** | A carefully written, well-tested Rust CLI with a strong sandbox and very current dependencies. The main weaknesses are its age and process (v0.0.11, 4 days of history, a single author, bulk commits), a few long orchestration functions, and an unsigned `curl \| sh` install path. |
| **Score fragility** | 75.1 sits 0.1 above the B/C boundary. Security (7) and Performance (7) were each judged deliberately: the sandbox, OAuth and sync controls are strong, and the open items are hardening work. A one-point drop in any category would make the grade C. |
| **Production-ready?** | **Conditional.** It is suitable for early adopters who run `--isolated` or `--mode edit` on version-controlled projects. It is not yet suitable as a default tool on important repositories. The default mode writes model edits back to the host automatically, and Bash runs without approval (`README.md:12`, documented). The project has no release signing, and it has existed for less time than it takes to observe real-world failure modes. |

---

## 2. Scorecard

| Category | Score | Weight | Weighted | Rationale |
|---|---:|---:|---:|---|
| Correctness & Reliability | 8 | 15 | 12.0 | Pervasive `anyhow` context, only 2 `unwrap()`/2 `expect()` outside tests, atomic writes with re-check before persist. Deductions: heuristic intent routing and one silently swallowed error. |
| Architecture & Modularity | 7 | 12 | 8.4 | Clear module split (auth/api/shell/project/session). Deductions: orchestration is concentrated in long functions (`run_session` 274 lines, `dispatch` 205 lines), and everything lives in a single binary crate with no library boundary. |
| Readability & Consistency | 7 | 10 | 7.0 | Consistent naming, and the comments explain *why*. Deductions: 12 production functions over 80 lines and 39 over 50. |
| Test Quality | 8 | 12 | 9.6 | 247 tests, all passing, including end-to-end runs against real offline Docker with a scripted SSE model and security edge cases. Deductions: no measured coverage, and a slow serial run (~9 min). |
| Security | 7 | 12 | 8.4 | Strong container hardening, PKCE + state + nonce + JWT validation, and strict path checks. Deductions: tokens stored in plaintext JSON, unsigned `curl \| sh` from `main`, floating action tags in `pages.yml`, and auto write-back on by default. |
| Currency | 8 | 12 | 9.6 | 14 of 15 crates are at the latest version and the 15th is one patch behind. Deductions: Rust is one minor version behind, TypeScript is a major behind, the Pages actions are 1–3 majors behind, and `engines` admits EOL Node 20. |
| Dependency Hygiene | 8 | 7 | 5.6 | Lean (15 direct crates), both lockfiles present, `--locked` in CI. Deductions: Dependabot does not cover npm, and no MSRV is declared. |
| Performance | 7 | 5 | 3.5 | Everything is bounded (8 MiB at `src/project/sync.rs:17`, 4,096 files, output caps). Deductions: whole-project base64 in memory (`src/project/sync.rs:537`) and 25 ms lock polling (`src/locking.rs:26`). Acceptable for a CLI. |
| Documentation Accuracy | 8 | 5 | 4.0 | Every sampled command, flag and limit exists in code. Deductions: the README is very dense, and the `github-setup/templates` copies have drifted from `.github`. |
| AI Generation Traces | 7 | 10 | 7.0 | No stubs, TODOs or fake tests. Deductions: bulk commits (up to 7.6k lines), a stale duplicated template tree, and minor copy-paste. |
| **Total** | | **100** | **75.1** | |

---

## 3. Currency Table

### Rust crates (direct dependencies; `Cargo.toml` vs `Cargo.lock` vs crates.io)

| Dependency | In use (lock) | Latest stable | Status | Risk | Verification |
|---|---|---|---|---|---|
| anyhow | 1.0.105 | 1.0.105 | Current | Low | crates.io API |
| base64 | 0.23.1 | 0.23.1 | Current | Low | crates.io API |
| clap | 4.6.10 | 4.6.10 | Current | Low | crates.io API |
| httpdate | 1.0.3 | 1.0.4 | Patch behind | Low | crates.io API |
| ignore | 0.4.35 | 0.4.35 | Current | Low | crates.io API |
| jsonwebtoken | 12.0.0 | 12.0.0 | Current | Low | crates.io API |
| reqwest | 0.13.5 | 0.13.5 | Current | Low | crates.io API |
| serde | 1.0.230 | 1.0.230 | Current | Low | crates.io API |
| serde_json | 1.0.157 | 1.0.157 | Current | Low | crates.io API |
| sha2 | 0.11.3 | 0.11.3 | Current | Low | crates.io API |
| tempfile | 3.27.0 | 3.27.0 | Current | Low | crates.io API |
| tokio | 1.54.2 | 1.54.2 | Current | Low | crates.io API |
| uuid | 1.29.3 | 1.29.3 | Current | Low | crates.io API |
| webbrowser | 1.2.8 | 1.2.8 | Current | Low | crates.io API |
| winapi-util (Windows) | 0.1.11 | 0.1.11 | Current (last release 2025-09-07) | Low | crates.io API |

**Vulnerabilities:** 0 known advisories across all **222** locked crates. This is **Verified** with the OSV batch API, because `cargo audit` is not installed. As a positive control, `time 0.1.43` correctly returned `RUSTSEC-2020-0071`.

### Website (`website/package-lock.json` vs npm registry)

| Dependency | In use (lock) | Latest | Status | Risk | Verification |
|---|---|---|---|---|---|
| next | 16.5.1 | 16.5.2 | Patch behind | Low | `npm view` |
| react / react-dom | 19.3.1 | 19.3.1 | Current | Low | `npm view` |
| three / @types/three | 0.180.0 | 0.187.0 | Minor behind (0.x, so potentially breaking) | Low | `npm outdated` |
| typescript | 5.9.3 | 7.0.2 | **Major behind** | Low (dev only) | `npm view` |
| @types/node | 22.20.8 | 26.6.12 | Major behind (tracks the Node 22 runtime; intentional) | Low | `npm view` |
| react-markdown, remark-gfm, @fontsource-variable/* | 10.1.0, 4.0.1, 5.3.1 | same | Current | Low | `npm outdated` |

`npm audit`: **0 vulnerabilities** (Verified).

### Runtimes, toolchains and CI actions

| Item | In use | Latest / EOL | Status | Verification |
|---|---|---|---|---|
| Rust toolchain (CI and release) | 1.99.1 (`.github/workflows/ci.yml:18`) | 1.100.1 (2026-11-25) | Minor behind | static.rust-lang.org channel manifest |
| Rust edition | 2024 | — | Current | `Cargo.toml:4` |
| MSRV | Not declared. Builds on 1.93.0. Fails on 1.88.0 because `uuid` requires 1.89. | — | Undeclared | Ran `cargo +1.93.0 check` and `cargo +1.88.0 check` |
| Node (Pages CI) | 22 (`pages.yml:47`) | EOL 2027-04-30 | Supported | nodejs/Release `schedule.json` |
| Node (`engines`) | `>=20.9.0` (`website/package.json:12`) | Node 20 EOL 2026-04-30 | **Admits an EOL runtime** | nodejs/Release `schedule.json` |
| Sandbox images | `debian:bookworm-slim` (built 2026-11-23), `rust:1.99.1-bookworm` (built 2026-11-05), digest-pinned (`src/shell.rs:18-21`) | — | Current, reproducible | `docker image inspect` |
| Python in coding image | 3.11.2 | EOL Unverified | Unverified | `docker run … python3 --version` |
| actions/checkout, upload-artifact (most workflows) | SHA-pinned v7.0.1, v7.0.2 | v7.0.1, v7.0.2 | Current; the SHAs match their tags | `gh api …/git/ref/tags` |
| `pages.yml` actions | `checkout@v4`, `setup-node@v4`, `configure-pages@v5`, `upload-pages-artifact@v3`, `deploy-pages@v4` | v7.0.1, v7.2.0, v6.0.0, v5.0.0, v5.0.1 | **1–3 majors behind and tag-pinned** | `gh api …/releases/latest` |

**Deprecated APIs:** None found. The code uses recent std APIs such as `File::try_lock` (`src/locking.rs:24`), `std::env::home_dir` (`src/auth.rs:110`) and let-chains. Clippy with `-D warnings` is clean. **Duplicate libraries for the same job:** None found.

---

## 4. AI Trace Scorecard

| # | Trace | Count | Severity | Sample references |
|---|---|---:|---|---|
| 1 | Hallucinations (packages, APIs, flags) | 0 | — | Every crate resolves on crates.io. All 16 sampled flags named in README/docs appear in `onetool --help`. All 11 slash commands exist in `src/session/repl.rs`. Documented limits match the code (`src/main.rs:65` ↔ `src/main.rs:214`, `src/shell.rs:261`). *Verified* |
| 2 | Fake implementations / stubs | 0 | — | Zero `TODO`/`FIXME`/`todo!`/`unimplemented!` in `src`, `tests` and `website/app`. *Verified (grep)* |
| 3 | Fake tests | 0 material | Low | 7 `assert!(Cli::try_parse_from(..).is_ok())` parse checks (e.g. `src/acceptance/workflow/automation.rs:9`) are shallow but legitimate. No `assert!(true)`. E2E tests drive real Docker. *Verified* |
| 4 | Copy-paste bloat | 2 | Medium | The `github-setup/templates/**` tree duplicates `.github/**` and has drifted (`templates/workflows/ci.yml:15` uses `checkout@v4`, while the live file pins a SHA). The test helper `fn project(files)` is duplicated (`src/shell/tests/files.rs:6`, `src/session/verify/preserved/tests.rs:10`). *Verified* |
| 5 | Session inconsistency | 2 | Low | Action pinning style differs between workflows (SHA pins vs `pages.yml:42-78` tags). Some tests are bare top-level `#[test]` in production files (`src/api.rs:134`, `src/main.rs:133`) while others use `mod tests` files. *Verified* |
| 6 | Noise comments | 0 | — | 490 comment lines (~2% of Rust). Sampled comments explain intent, e.g. `src/locking.rs:19`. No emoji logs. *Inferred (sampled)* |
| 7 | Over-defensive / over-abstracted | Low | Low | Validation is dense but purposeful: security boundaries and a strict model contract. No single-use factory or manager layers seen. *Inferred* |
| 8 | Versioned-file clutter | 0 | — | No `*_old`, `*_v2`, `backup` or similar files among the tracked files. *Verified* |
| 9 | Dead code | 0 found | — | Zero `#[allow(` or `#[expect(` attributes, so dead-code lints are active and clippy `-D warnings` passes. No commented-out code blocks. *Verified* |
| 10 | Silent error swallowing | 1 | Low | `src/api.rs:113-119` discards a model-catalog fetch error when the user names a model and falls back to unknown metadata. The `let _ = write!(stderr)` calls in `src/progress.rs:190,270` are idiomatic. *Verified* |
| 11 | Inconsistent dependency choices | 0 | — | — |
| 12 | Doc–code mismatch | 0 | — | No README or docs claim checked was false: 16 flags, 11 slash commands, and the turn, time and size limits. *Verified* |
| 13 | Generic naming | Low | Low | There are no `utils`, `helpers` or `common` modules. Some very short generic type and function names (`Scan` `src/project/sync.rs:488`, `Rules` `:438`, `Change` `:556`; `validate` defined 7×, `run` 6×) reduce greppability. *Verified (count)* |
| 14 | Hardcoded values | 4 | Medium | A model-window override of 828,000 for 5 hardcoded slugs (`src/api.rs:25-26`) replaces catalog values (the test fixture at `src/api.rs:137` reports 272,000; documented in `docs/runtime.md:60`). Candidate SHA `db9d9668…` is hardcoded in `.github/workflows/native-hosted.yml:55`. The turn, timeout and deadline limits are inline literals (`src/main.rs:214`, `src/shell.rs:261`). The routing prefix `"please "` is listed twice (`src/session/workflow/routing.rs:79,83`). *Verified* |

**Git history signal:** 57 commits between 2026-12-13 and 2026-12-16, all by one author. The largest commits are `7aa45d3` (+7,641 lines), `e4e3555` (+4,140, labelled `chore(release)` but carrying features) and `b504426` (`init`, +3,478). The repository tracks AI tooling config (`.wrongstack/project.json`) and a kanban log (`docs/kanban.md`). Roughly 11.5k lines of production Rust in 4 days points to agent-assisted generation. Commit messages are consistently good Conventional Commits. *Counts and sizes Verified (git log); the generation inference is Inferred.*

---

## 5. Top 10 Critical Issues

1. **Install path has integrity but no authenticity (Security, M).** `README.md:23` uses `irm https://raw.githubusercontent.com/ersinkoc/OneTool/main/install.ps1 | iex`, and `install.sh:55` runs `fetch SHA256SUMS …` from the same origin as the binary. A compromised `main` branch or release reaches every new install. *Why:* the checksum only proves the download was not corrupted, not who made it. *Fix:* sign releases (Sigstore/cosign or GitHub artifact attestations), verify the signature in both installers, and point the README at the pinned-tag installers instead of `main`. *Inferred.*

2. **Automatic write-back is the default (Security/UX, M).** `README.md:12`: "`onetool` automatically writes eligible changes to the current directory after each answer. Bash runs without approval." The write path itself is robust (`src/project/sync.rs:300` blocks dotfiles such as `.github` and credential names, and rejects links and hardlinks). However, a prompt-injected model can still plant code in `build.rs`, `Makefile` or test files, which then runs on the host. *Fix:* make `--mode edit` (approval before sync), or sync only after checks pass, the default for new sessions. *Inferred.*

3. **OAuth tokens stored in plaintext (Security, M).** `src/auth.rs:211-214` writes the refresh and access tokens to `~/.onetool/session.json` with `serde_json::to_writer`. Directory permissions are set to `0o700` only on Unix (`src/auth.rs:168`), and Windows relies on the profile's default ACLs. *Fix:* use the OS keychain through the `keyring` crate, with the file as a fallback. *Verified (code); risk Inferred.*

4. **`pages.yml` actions are tag-pinned and 1–3 majors behind (Security/Currency, S).** `.github/workflows/pages.yml:42` has `actions/checkout@v4`, and line 78 has `actions/deploy-pages@v4`. Every other workflow uses SHA pins. *Why:* a moving tag in a workflow with Pages deploy permissions is a supply-chain risk. *Fix:* pin to SHAs at the latest majors (v7, v7, v6, v5, v5). *Verified.*

5. **Orchestration lives in very long functions (Architecture, M).** `src/session.rs:522` `async fn run_session(` is 274 lines, `src/session/repl.rs:149` `fn dispatch(` is 205, and `src/session/workflow/routing.rs:13` `select` is 168. *Why:* these are the most-changed files (`src/session.rs` has been touched in 18 commits), so their review cost grows. *Fix:* extract the resume, export and validation phases, and turn the REPL command table into data plus one handler per command. *Verified (measured).*

6. **Keyword-based intent routing (Correctness, M).** `src/session/workflow/routing.rs:75-170` classifies tasks from the first word of English or Turkish prompts, and `"please "` appears twice in the prefix list (lines 79 and 83). Misrouting changes the workflow, for example Inspect vs Edit. *Fix:* keep the explicit `--mode` and `Read-only:` controls as the authority, treat routing as a hint, and add table tests of real prompts. *Inferred.*

7. **The duplicated `github-setup/templates` tree has drifted (Hygiene, S).** `github-setup/templates/workflows/ci.yml:15` has `uses: actions/checkout@v4`, while the live `.github/workflows/ci.yml:15` pins a SHA. Running `setup.py` could re-seed weaker workflows. *Fix:* generate the templates from `.github`, or delete them. *Verified.*

8. **A hardcoded per-slug context-window override (Maintainability, S).** `src/api.rs:25-26` has `"gpt-6.3-astra" | … => { Some(828_000) }`. It takes precedence over any catalog value and is documented in `docs/runtime.md:60`. The budget is compared against serialized request *bytes* × 4/5 (`src/agent.rs:208`), so it is conservative, and no overflow risk was shown. The concern is maintenance: model names hardcoded in a binary go stale with every new model. *Fix:* move overrides into user or config data, or use them only when the catalog has no value. *Inferred.*

9. **Website `engines` allows EOL Node, and Dependabot skips npm (Currency, S).** `website/package.json:12` has `"engines": { "node": ">=20.9.0" }` (Node 20 EOL 2026-04-30), and `.github/dependabot.yml` covers only `cargo` and `github-actions`. TypeScript is 5.9.3 against 7.0.2. *Fix:* set `>=22`, add an `npm` ecosystem entry for `/website`, and plan the TypeScript 7 upgrade. *Verified.*

10. **No MSRV or toolchain file; slow serial test suite (DX, S).** There is no `rust-version` in `Cargo.toml` and no `rust-toolchain.toml`. The crate builds on 1.93.0 but fails on 1.88.0 (`uuid@1.29.3 requires rustc 1.89.0`). The full suite takes about 9 minutes because CI runs it with `--test-threads=1`. *Fix:* add `rust-toolchain.toml` pinned to 1.99.1 (or `rust-version`), and split the Docker E2E tests into their own job. *Verified.*

---

## 6. Strengths (evidence-backed)

- **Sandbox hardening.** `src/shell.rs:164-197` uses `--network=none --read-only --cap-drop=ALL --security-opt=no-new-privileges --user=10001:10001 --pids-limit=64` with memory and CPU caps, and both images are pinned by digest (`src/shell.rs:18-21`). *Verified.*
- **OAuth done properly.** `src/auth.rs` implements PKCE S256, state and nonce checks, and RS256 JWT validation with issuer and audience checks and zero leeway. It rejects duplicate callback parameters, binds the callback to the loopback interface, stores credentials with atomic rename, and has a cross-process lock test (`rotation_and_exclusive_storage`). *Verified.*
- **Defensive host sync.** `src/project/sync.rs` rejects symlinks, hardlinks (on Windows), path changes after canonicalization, reserved Windows names (`src/project.rs:219-240`), dotfiles and credential-like names. It detects conflicts against the original bytes and re-checks before `persist_noclobber`. The in-container patcher (`src/file_tools.py`) uses `dir_fd` and `samestat` checks, with rollback for multi-file edits. *Verified (read).*
- **Tests are real.** 247 tests pass on a Windows host with a Linux Docker engine (`244 passed; 0 failed` in 521 s, plus 3 integration tests). Platform-gated tests were not compiled there. Acceptance tests run the actual CLI against real offline Docker with a loopback scripted model (`src/acceptance/workflow/quality.rs:1`). There are 0 ignored tests. *Verified (ran).*
- **Lint and format clean** under `cargo clippy --all-targets --all-features -- -D warnings` and `cargo fmt --check` with the pinned 1.99.1 toolchain, with zero lint suppressions. *Verified (ran).*
- **Dependencies are lean and current**, with no known vulnerabilities. CI uses `--locked`, least-privilege `permissions: contents: read` and `persist-credentials: false`. *Verified.*
- **Documentation matches the code** for every flag, command and limit sampled, and the docs disclose risks honestly (`README.md:12`; CONTRIBUTING calls coverage "a target, not a measured result"). *Verified.*

---

## 7. Action Plan

**Immediate (security)**
- SHA-pin and upgrade the `pages.yml` actions (#4).
- Add release signing or attestations and verify them in both installers. Recommend the pinned-tag installers in the README (#1).
- Delete or regenerate `github-setup/templates` (#8).

**Short term (1–2 weeks)**
- Make approval-before-sync (`--mode edit`) or verified-only publishing the default for new sessions (#2).
- Move tokens to the OS keychain (#3).
- Clamp the 828,000 override to the catalog value, and log when the catalog fetch fails (#5, `src/api.rs:116`).
- Add npm to Dependabot, set `engines.node >=22`, bump `three` and `next`, and plan the TypeScript 7 upgrade. Move CI to Rust 1.100.1 (#9).
- Add `rust-toolchain.toml` and `rust-version`, and split the Docker E2E tests into a separate parallel job (#10).
- Measure coverage (`cargo llvm-cov` is already referenced in CONTRIBUTING) and publish the number.

**Mid term (architectural)**
- Break up `run_session`, `dispatch` and `select` (#6). Consider a `lib.rs` + thin `main.rs` split so the acceptance suite can become `tests/` integration tests.
- Replace keyword routing with explicit modes plus a tested classifier table (#7).
- Name the inline limits (24 turns, 30 s, 900 s, 86,400 s) as constants shared by the help text and the code.

---

## 8. Scope & Limitations

- **Files:** 201 tracked files (99 `.rs`, about 23.6k Rust lines, roughly 11.5k production and 12.3k test by heuristic split; 10 `.tsx`, 9 `.py`, 12 `.ps1`, 18 `.yml`).
  - **Manual reading (about 20 files, ~10% of tracked files, ~8% of Rust lines):** `auth.rs` in full; substantial parts of `main.rs`, `api.rs`, `project/sync.rs`; excerpts of `project.rs` (~70 lines) and `session.rs` (~80 of 796 lines); `session/workflow/routing.rs`, `tools.rs`, `locking.rs`, `file_tools.py`, `install.ps1` and `website/app/page.tsx`; workflows `ci.yml`, `release.yml`, `pages.yml` and `native-hosted.yml`; README, Cargo and npm manifests.
  - **Outline or grep only:** `shell.rs`, `install.sh`, `agent.rs`, `session/repl.rs`, `project/review.rs` and most of `session/**`.
  - **Not reviewed:** the remaining `website/app/*.tsx` and CSS, PowerShell test scripts, `ideas.md`, `roadmap.md` and `docs/kanban.md`.
  - **Automated checks across 100% of the Rust code:** clippy, rustfmt, the full test suite, pattern scans and function-length measurement.
- **Tool runs vs audited commit:** clippy, fmt, the tests and the function-length scan started on `f75c0be` plus uncommitted changes. `git diff --stat f75c0be 3cb0612 -- src tests/*.rs Cargo.toml Cargo.lock` is empty, so the results apply to `3cb0612`. GitHub CI for `3cb0612` was still queued, so it is **Unverified**. The previous commit `a12227d` passed CI.
- **Tools that ran:**
  - `cargo +1.99.1 clippy`, `fmt --check` and `test` (Windows host, Docker Linux engine)
  - `cargo +1.93.0 check` and `cargo +1.88.0 check`
  - crates.io API, OSV batch API (with a positive control)
  - `npm outdated`, `npm audit`, `npm view`
  - `gh api` (action tags and releases), `gh run list`
  - `docker image inspect` and `docker run`
  - nodejs/Release `schedule.json`, the Rust stable channel manifest
- **Tools not available:** `cargo audit` and `cargo outdated` (OSV and the crates.io API were used instead). `website/node_modules` was incomplete, so the website was not built or type-checked. macOS and Linux native paths were not executed locally.
- **Unverified:** Python 3.11 EOL date; whether the 828,000-token override exceeds real server limits; the effectiveness of the Windows ACLs on `~/.onetool`.
- **Side effects:** the only write to the project tree is `QUALITY_REPORT.md`. Audit scratch files (scripts, logs and separate cargo target directories) were placed in the git-ignored `.temp_files/audit/`. The project's own `target/` was not touched.
- **Confidence: Medium-High.** Currency, lint, test and security-control findings are tool-verified. The architecture and readability scores rest on a ~10% manual sample of a codebase that changed during the audit.
