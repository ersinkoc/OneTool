# OneTool — Quality & Currency Audit

**Audited commit:** `7a4bd48` (`main`, clean tree) · **Date:** 2026-12-16 · **Mode:** read-only (this file is the only write)

This report replaces the earlier audit of `3cb0612`. Its findings were re-derived from scratch, not carried over. Several earlier findings no longer hold: plaintext tokens, floating Pages action tags and the Node 20 `engines` range are all fixed at `7a4bd48`.

Labels: **[V]** Verified (tool run, registry/API check or file read) · **[I]** Inferred (judgement from reading code).

---

## 1. Executive Summary

| | |
|---|---|
| **Overall score** | **75.8 / 100** |
| **Grade** | **B** (0.8 above the B/C line; a one-point drop in Tests, Security, Currency or Architecture makes it C) |
| **Verdict** | A disciplined, heavily tested Rust CLI with a strong Docker sandbox and very current dependencies. Its weaknesses are maturity (4 days of history, bulk commits), a few long orchestration functions, repeated inline limits, and installers on `main` that cannot install the release they pin. |
| **Production-ready?** | **Conditional.** Usable by early adopters on version-controlled projects. New synchronized sessions now default to approval before write-back (`src/session/startup.rs:62-71`) [V], but Bash still runs unapproved inside the sandbox, and prompts and tool output go to OpenAI (documented in `README.md:12`). The main-branch installers are broken for their pinned version (Issue #1), and the project has no track record beyond 4 days. |

---

## 2. Scorecard

| Category | Score | Weight | Weighted | Rationale |
|---|---:|---:|---:|---|
| Correctness & Reliability | 8 | 15 | 12.0 | No `unwrap`/`expect` in production paths (all 7 hits are in tests) [V]. Strict model-output validation, atomic writes with a re-check before persist. Two errors are swallowed silently (Issues #5, #6). |
| Architecture & Modularity | 7 | 12 | 8.4 | Clean module split (auth/api/shell/project/session), `cfg(test)` seams for keychain and account dir. Deductions: `run_session` 233 lines, `Session::task` 167 lines, single binary crate, default policy spread over three layers. |
| Readability & Consistency | 7 | 10 | 7.0 | Consistent naming and terse comments that explain *why*. 35 of 469 production functions exceed 50 lines and 10 exceed 80 [V, script]. Limits are repeated as literals. |
| Test Quality | 8 | 12 | 9.6 | 249 Rust tests pass, including Docker end-to-end runs; 29 + 1 Python tests pass [V]. Production line coverage 77.1% [V, llvm-cov], probably undercounted for code driven through subprocesses. Five session files show 0%. |
| Security | 8 | 12 | 9.6 | `--network=none`, read-only rootfs, `cap-drop=ALL`, non-root, digest-pinned images; PKCE + state + nonce + JWT; AES-GCM tokens with an OS-keychain key; SHA-pinned actions; attested releases [V]. Residual risks: plaintext fallback, Unix-only directory permissions, unapproved Bash. |
| Currency | 8 | 12 | 9.6 | 16 of 17 direct crates at latest, 1 a patch behind; all 7 actions at latest [V]. Rust 1.99 is EOL per upstream policy; TypeScript is a major behind; three transitive crates are flagged unmaintained. |
| Dependency Hygiene | 8 | 7 | 5.6 | 17 direct crates, lean feature sets, `--locked` build passes [V]. `keyring` pulls the `zbus` async stack (+771 lock lines in one commit). Duplicate `syn`/`windows-sys`. |
| Performance | 7 | 5 | 3.5 | Hard caps everywhere (8 MiB, 4,096 files, timeouts) [V]. The context-trim loop re-serializes the whole request on every iteration; lock acquisition polls every 25 ms; snapshots are full base64 copies. Not profiled. |
| Documentation Accuracy | 7 | 5 | 3.5 | 12 README limits checked against code, all match [V], and the default-policy claim is true [V]. But the installers on `main` contradict the README's "v0.0.11 predates attestations" (Issue #1). Docs are very voluminous (roadmap 63 KB). |
| AI Generation Traces | 7 | 10 | 7.0 | Code-level traces are rare: no stubs, fake tests, clutter, noise comments or `#[allow]`. Strong process signal: 58 commits in 4 days from one author, eight commits over 1.9k lines each. Plus repeated magic literals and duplicated test scaffolding. |
| **Total** | | **100** | **75.8** | |

---

## 3. Currency Table

Method key: **crates.io API** = `GET /api/v1/crates/<name>` on 2026-12-16; **npm** = `npm outdated` / registry; **GH API** = `gh api repos/<a>/releases/latest`; **OSV** = `api.osv.dev/v1/querybatch` over all 291 `Cargo.lock` packages. `cargo-outdated`/`cargo-audit` are not installed, and none were downloaded.

### Rust (direct)

| Dependency | In use (lock) | Latest | Status | Risk | Method |
|---|---|---|---|---|---|
| aes-gcm | 0.11.1 | 0.11.1 | Current | Low | crates.io API |
| anyhow | 1.0.105 | 1.0.105 | Current | Low | crates.io API |
| base64 | 0.23.1 | 0.23.1 | Current | Low | crates.io API |
| clap | 4.6.10 | 4.6.10 | Current | Low | crates.io API |
| httpdate | 1.0.3 | 1.0.4 | Minor behind (patch) | Low | crates.io API |
| ignore | 0.4.35 | 0.4.35 | Current | Low | crates.io API |
| jsonwebtoken | 12.0.0 | 12.0.0 | Current | Low | crates.io API |
| keyring | 4.2.0 | 4.2.0 | Current | Low (pulls unmaintained transitive crates, below) | crates.io API |
| reqwest | 0.13.5 | 0.13.5 | Current | Low | crates.io API |
| serde | 1.0.230 | 1.0.230 | Current | Low | crates.io API |
| serde_json | 1.0.157 | 1.0.157 | Current | Low | crates.io API |
| sha2 | 0.11.3 | 0.11.3 | Current | Low | crates.io API |
| tempfile | 3.27.0 | 3.27.0 | Current | Low | crates.io API |
| tokio | 1.54.2 | 1.54.2 | Current | Low | crates.io API |
| uuid | 1.29.3 | 1.29.3 | Current | Low | crates.io API |
| webbrowser | 1.2.8 | 1.2.8 | Current | Low | crates.io API |
| winapi-util (Windows) | 0.1.11 | 0.1.11 | Current (last release 2025-09) | Low | crates.io API |

### Rust (transitive, flagged)

| Crate | In use | Advisory | Status | Path |
|---|---|---|---|---|
| zvariant | 5.15.1 | RUSTSEC-2026-0370 "unmaintained" (2026-10-16) | Abandoned | keyring → zbus-secret-service-keyring-store / secret-service → zbus 5.19.0 (latest zbus 6.6.0) |
| zbus_names | 4.3.5 | RUSTSEC-2026-0371 "unmaintained" | Abandoned | same |
| zvariant_derive | 5.15.1 | RUSTSEC-2026-0372 "unmaintained" | Abandoned | same |

OSV found no other advisories among the 291 locked packages [V]. These three are maintenance notices, not exploitable vulnerabilities.

### Website (`website/package.json`)

| Dependency | In use | Latest | Status | Method |
|---|---|---|---|---|
| next | 16.5.1 | 16.5.2 | Minor behind (patch) | npm outdated + registry |
| react / react-dom | ^19.2 (lock 19.x) | 19.x | Current | npm outdated (not listed) |
| three | 0.180.0 | 0.187.0 | Minor behind (7 × 0.x minors, potentially breaking) | npm outdated |
| @types/three | 0.180.0 | 0.187.0 | Minor behind | npm outdated |
| typescript (dev) | 5.9.3 | 7.0.2 | Major behind | npm outdated + registry |
| @types/node (dev) | 22.20.8 | 26.6.12 | Major behind (intentionally matches `engines: >=22`) | npm outdated |
| @types/react (dev) | 19.3.3 | 19.3.4 | Patch behind | npm outdated |
| react-markdown, remark-gfm, @fontsource-variable/* | — | — | Current (not listed by `npm outdated`) | npm outdated |

`npm audit` reported 0 vulnerabilities, with and without dev dependencies [V].

### GitHub Actions — all at latest release [V, GH API]

checkout v7.0.1 · setup-node v7.2.0 · configure-pages v6.0.0 · upload-pages-artifact v5.0.0 · deploy-pages v5.0.1 · attest v4.2.2 · upload-artifact v7.0.2. All are pinned to full commit SHAs.

### Runtimes

| Runtime | Pinned | Latest | EOL status | Method |
|---|---|---|---|---|
| Rust | 1.99.1 (`rust-toolchain.toml:2`, CI, release) | 1.100.1 (2026-11-27) | 1.99 **EOL since 2026-11-12** (Rust supports only the latest stable) | static.rust-lang.org manifest + endoflife.date |
| Rust edition | 2024 | 2024 | Current | Cargo.toml |
| Node (Pages CI) | 22 (`pages.yml:47`), `engines >=22` | v26.15.0 LTS | 22 supported until 2027-04-30 | nodejs.org index + Release schedule |
| Python (github-setup) | "3.9+" (`github-setup/README.md:3`) | — | 3.9 **EOL 2025-10-31**: the stated floor is unsupported | endoflife.date |
| Docker images | `rust@sha256:e6f2…` / `debian@sha256:e67e…` (`src/shell.rs:18-21`) | — | Built 2026-11-05 / 2026-11-23 | `docker image inspect` |

**Lockfile:** `Cargo.lock` is present and consistent: `cargo clippy --locked` and `cargo test --locked` succeed [V]. `website/package-lock.json` is present. **Deprecated APIs:** none found in Rust (clippy `-D warnings` is clean) or in the website (no legacy lifecycles, `ReactDOM.render`, `getInitialProps`, `next/router` or `forwardRef`) [V, grep]. **Overlapping libraries:** none. There is one HTTP client, one async runtime and one hashing family.

---

## 4. AI Trace Scorecard

| # | Trace | Count | Severity | Sample references |
|---|---|---:|---|---|
| 1 | Hallucinations | 0 confirmed | Low | The OAuth contract (`/api/accounts/authorize`, token endpoint, scopes `chatgpt.tokens.use.direct`/`resource.invoke`, `dynamic_agent_client`, `ext_agent_host_id`, `agent_name_hint`) matches OpenAI's SIWC docs [V, web fetch; part of the sign-in page was read only as a summary]. The revoke path (`src/auth.rs` `logout`) and the JWKS URL are **Unverified**: the fetched pages don't state them. |
| 2 | Fake implementations | 0 | — | No `todo!`/`unimplemented!`/TODO/FIXME in sources [V]. The "simulated" model in `src/acceptance/workflow/quality.rs:1` is test-only. |
| 3 | Fake tests | 0 | — | No `assert!(true)`. All 13 assertion-free hits are fixture strings or tests that delegate to asserting helpers (e.g. `src/session/budget/tests.rs:54`) [V]. |
| 4 | Copy-paste bloat | 4 blocks | Low | Near-identical 15-line test-binary subprocess builders at `src/acceptance.rs:118`, `src/acceptance/turns.rs:18`, `src/acceptance/workflow/exits.rs:264`, `src/acceptance/workflow/automation/unattended.rs:12` |
| 5 | Session inconsistency | 2 | Low | The default policy is stated three ways: `WorkingMode` `#[default] Auto` (`src/session/mode.rs:9`), `Policy::Always` in `Session::new` (`src/session.rs:142`), and the real default `WorkingMode::Edit` → `Ask` (`src/session/startup.rs:66-71`). Schema version as a bare literal: `state.version = 3` (`src/session.rs:629`). |
| 6 | Noise comments | 0 | — | 497 comment lines in 24,176 Rust lines (2%). Sampled comments explain intent, e.g. `src/locking.rs:19`. No emoji logs. |
| 7 | Over-abstraction | 0 | — | No single-use factory/manager layers. The `vault` module split (`src/auth/storage.rs`) is a deliberate test seam. |
| 8 | Versioned-file clutter | 0 | — | `git ls-files` shows no `_old`/`_v2`/`backup`/`enhanced` names [V]. |
| 9 | Dead code | 0 found | Low | No `#[allow(dead_code)]`, clippy is clean, no commented-out code blocks [V]. Leftover untracked `github-setup/templates/` directory on disk only. |
| 10 | Silent error swallowing | 3 | Medium | `src/api.rs:113-119` (catalog error dropped); `src/auth/storage.rs` `migrate` (`if let Ok(key) = Protection::create()`, no warning); website `app/sculpture.tsx` `.catch(() => {})` (intentional, commented fallback) |
| 11 | Inconsistent dependency choices | 0 | — | — |
| 12 | Doc–code mismatch | 1 | High | `install.sh:4,68` / `install.ps1:33,109` require attestations for v0.0.11, which has none (Issue #1) |
| 13 | Generic naming | 0 | — | No `utils`/`helpers`/`common`/`manager` modules [V] |
| 14 | Hardcoded values | ~90 literal sites | Medium | `16384` ×12, `4096` ×15, `1024 * 1024` ×25, `Duration::from_secs(N)` ×27 in production code [V, grep]. E.g. `src/main.rs:183`, `src/agent.rs:270`, `src/project/sync.rs:162,525`, `src/shell.rs:230`. Bilingual EN/TR keyword lists in `src/session/workflow/routing.rs:41-82`. |

**Process signals** [V, git]: 58 commits, 2026-12-13 → 12-16, one author. Large commits: `7aa45d3` +7,641 lines, `e4e3555` +4,140, `b504426 init` +3,478, `4217ff6` +2,321, `e3abe91` +2,307. Conventional-commit messages with descriptive bodies. This pace is consistent with bulk AI-assisted generation; the code that resulted is nonetheless clean.

---

## 5. Top 10 Critical Issues

**1. Main-branch installers cannot install their pinned release** [V] · Effort **S**
- *Where:* `install.sh:4` `version=0.0.11` + `install.sh:68` `gh attestation verify "$file" …`; `install.ps1:33` `$version = '0.0.11'` + `install.ps1:109`.
- *Evidence:* the GitHub attestations API returns **404** for the v0.0.11 linux-x86_64 digest `sha256:2feda583…`. The v0.0.11 tag's `install.sh` has no attestation step (`git show v0.0.11:install.sh | grep -c attestation` → 0). `README.md:16` says "v0.0.11 predates artifact attestations".
- *Why it matters:* anyone running the installer from `main`, or a fork's raw URL, gets "Release attestation verification failed" every time. README users are unaffected because they use the tag-pinned script.
- *Fix:* skip attestation for versions below the first attested release, or bump the pinned version only when cutting an attested release. Add a CI check that the pinned version's assets have attestations.

**2. Rust toolchain pinned to an EOL release** [V] · Effort **S**
- *Where:* `rust-toolchain.toml:2` `channel = "1.99.1"`; repeated in `.github/workflows/ci.yml` and `release.yml` (`RUSTUP_TOOLCHAIN: '1.99.1'`).
- *Why:* 1.99 left support on 2026-11-12, so security fixes land only in 1.100.x. The version string is duplicated in about 6 places.
- *Fix:* bump to 1.100.1 and derive CI's toolchain from `rust-toolchain.toml` instead of repeating it.

**3. Long orchestration functions concentrate risk** [V, script] · Effort **M**
- *Where:* `src/session.rs:524` `run_session` (233 lines), `src/session.rs:242` `task` (167), `src/session/compact.rs:76` `fit_history` (147), `src/session/workflow.rs:519` `verify_answer` (134).
- *Why:* each mixes REPL events, policy checks, budget, I/O and checkpointing, and these are the code paths that decide host write-back.
- *Fix:* extract the REPL event handling (`src/session.rs:699-750`) and the per-step tool execution (`src/session.rs:323-382`) into named methods.

**4. Limits duplicated as magic literals** [V] · Effort **S–M**
- *Where:* `src/main.rs:183` `prompt.len() <= 16384`; `src/agent.rs:270` `command.len() <= 16384`; `src/project/sync.rs:162` and `:525` `4096`; `src/shell.rs:230` `&mut (32 * 1024 * 1024), &mut 4096`.
- *Why:* these limits are part of the documented contract (README tables). Changing one copy silently desynchronizes the docs, the model schema and enforcement.
- *Fix:* one `limits` module of named `const`s, with a test that asserts the README and schema strings reference them.

**5. Model-catalog failure is swallowed when a model is requested** [V] · Effort **S**
- *Where:* `src/api.rs:113-119` — `catalog.unwrap_or_default()…unwrap_or_else(|| Model::from_metadata(slug, &Value::Null))`.
- *Why:* an auth, network or 5xx error on `/models` is discarded, and the session proceeds with no context-window metadata. Budget trimming then falls back to defaults without telling the user.
- *Fix:* propagate non-"not found" errors, or at least print a warning with the cause.

**6. Silent and plaintext keychain fallbacks** [V] · Effort **S**
- *Where:* `src/auth/storage.rs` `migrate` (`&& let Ok(key) = Protection::create()`) ignores the failure silently. `save` writes tokens in plaintext with only a warning (`src/auth/storage.rs:125`). Directory hardening is `#[cfg(unix)]` only (`src/auth.rs:162-165`), so Windows `%USERPROFILE%\.onetool` keeps inherited ACLs. If the read-back in `Protection::create` mismatches (`:57`), the key written at `:53` is left orphaned in the keychain.
- *Why:* on headless Linux without Secret Service, refresh tokens stay on disk in plaintext indefinitely.
- *Fix:* add an opt-in or explicit `--allow-plaintext-tokens` flag, warn in `migrate` too, set a restrictive ACL on Windows, and remove the key when verification fails.

**7. Unmaintained transitive crates via `keyring`** [V] · Effort **S** (to track), **M** (to replace)
- *Where:* `Cargo.lock:2770` `zbus 5.19.0` → `zvariant`, `zbus_names`, `zvariant_derive` (RUSTSEC-2026-0370/0371/0372).
- *Fix:* follow `keyring`/`secret-service` for a move to zbus 6, and add `cargo deny check advisories` to CI so the next notice fails the build.

**8. No advisory/licence gate in CI** [V] · Effort **S**
- *Where:* `.github/workflows/ci.yml` runs fmt, clippy and tests only. Dependabot (`.github/dependabot.yml`) updates versions but doesn't flag unmaintained crates.
- *Fix:* add a `cargo deny` (or `cargo audit`) job.

**9. Prompt-mode routing uses substring keyword heuristics** [I] · Effort **M**
- *Where:* `src/session/workflow/routing.rs:41-82`, e.g. `"değiştirme"` (`:77`) and `"dokunma"` (`:79`) matched with `contains`.
- *Why:* substrings over-match ("değiştirmek" or "dokunmatik" trigger read-only mode). The failure direction is safe (more restrictive), but behaviour is opaque. The README already offers the explicit `Read-only:` prefix.
- *Fix:* match whole words or tokens, or rely on explicit `--mode`/prefixes.

**10. Coverage gaps in session entry paths** [V, llvm-cov] · Effort **M**
- *Where:* 0% measured line coverage for `src/session/startup.rs` (83 lines), `src/session/memory.rs` (200), `src/session/budget/config.rs` (68), `src/session/automation/export.rs` (93); 26% for `src/session/repl.rs` (399).
- *Why:* these files hold the policy defaults (Issue #3 context). Part of the gap is likely measurement: acceptance tests spawn `current_exe()` subprocesses whose profiles may not be merged (`src/acceptance.rs:118`).
- *Fix:* set `LLVM_PROFILE_FILE` for the child processes, or add in-process unit tests for `startup::validate`.

---

## 6. Strengths (evidence-backed)

- **Sandbox hardening** [V]: `src/shell.rs:159-200` sets `--network=none`, `--read-only`, `--cap-drop=ALL`, `no-new-privileges`, uid 10001, pids/memory/CPU caps and blanked proxy variables. Images are pinned by digest (`src/shell.rs:18-21`).
- **Host write-back is defensive** [V]: `src/project/sync.rs:565-640` re-reads the destination and compares it with the recorded original before an atomic `persist`/`persist_noclobber`. It refuses links, read-only files, truncation and ignored paths, and re-reads `.gitignore`/`.onetoolignore` from the host.
- **OAuth done properly** [V]: PKCE S256, `state`, `nonce`, ID-token validation against JWKS, a loopback-only redirect, account locking, a re-check that the account didn't change mid-sign-in (`src/auth.rs:212-286`). Tokens are now AES-256-GCM sealed with a per-login keychain key, and a tamper test is included (`src/auth/storage.rs`).
- **Strict model-output validation** [V]: `src/agent.rs:216-297` enforces one call per response, rejects replayed or oversize call IDs, bounds arguments and rejects unknown content. `src/api.rs:282-345` runs tools only from a complete `response.completed` event, never from deltas.
- **Tests are real** [V]: 249 Rust tests pass in 309 s, including offline Docker runs with scripted SSE models. Tests use a Unicode project path (`project Ω`) and check for tampered nonces. clippy `-D warnings` and `fmt --check` are clean. 77% production line coverage.
- **Supply chain** [V]: every action is SHA-pinned at its latest release, `persist-credentials: false`, minimal `permissions`. Releases are attested after the installer smoke test (`.github/workflows/release.yml:47-67`). Dependabot covers cargo, npm and actions.
- **Lean dependencies** [V]: 17 direct crates with `default-features = false` where it matters (`Cargo.toml`).

---

## 7. Action Plan

**Immediate (security and broken things)**
1. Fix the attestation-versus-version mismatch in both installers (Issue #1).
2. Bump Rust to 1.100.1 and stop duplicating the version in CI (Issue #2).
3. Harden the token fallback: warn in `migrate`, apply a Windows ACL, clean up orphaned keys (Issue #6).

**Short term (1–2 weeks)**
4. Add a `cargo deny` advisories/licences job (Issues #7, #8).
5. Centralize limits as named constants and test them against README and schema strings (Issue #4).
6. Propagate or announce model-catalog errors (Issue #5).
7. Merge subprocess coverage profiles and add unit tests for `startup`, `memory` and `budget/config` (Issue #10).
8. Website: TypeScript 7 and three 0.187 upgrade spike. Update the github-setup Python floor to a supported version.
9. Factor out the duplicated acceptance subprocess builder (Trace #4).

**Mid term (architectural debt)**
10. Split `run_session`, `task`, `fit_history` and `verify_answer` into smaller steps (Issue #3).
11. Make the default policy a single source of truth (Trace #5).
12. Consider a `lib` crate plus a thin `main.rs` to allow integration tests without the subprocess trick.
13. Replace substring routing with token matching or explicit modes (Issue #9).

---

## 8. Scope & Limitations

- **Coverage of review:** 142 tracked source files (`.rs/.py/.ts/.tsx/.mjs/.ps1/.sh`, 28,576 lines); Rust production code is about 13,430 lines and test code about 10,750.
  - *Fully read:* 10 files — `src/main.rs`, `src/auth/storage.rs`, `src/locking.rs`, `install.sh`, `.github/workflows/release.yml`, `.github/dependabot.yml`, `Cargo.toml`, `README.md`, `website/package.json`, `website/next.config.mjs`.
  - *Partially read (key functions):* about 16 files, including `src/session.rs` (lines 230-756), `src/auth.rs` (1-330), `src/api.rs` (105-360), `src/agent.rs` (200-320), `src/project/sync.rs` (1-60, 136-230, 436-641), `src/shell.rs` (150-260), `src/session/startup.rs`, `src/session/mode.rs`, `src/session/workflow/routing.rs`, `src/file_tools.py`, `.github/workflows/ci.yml`, `website/app/sculpture.tsx`.
  - That is roughly 2,400 deep-read production lines (~18% of Rust production code) plus 100% coverage by pattern scans (grep/script) and full-tree tool runs.
- **Tools that ran** [V]: `cargo fmt --check` (pass), `cargo clippy --locked --all-targets --all-features -D warnings` (pass), `cargo test --locked --all-targets --all-features` (249/249 pass, Windows host with Docker 29.10.1), `cargo llvm-cov` (85.2% total / 77.1% production lines), `tsc --noEmit` (pass), `python tests/test_native.py` (29 OK), `github-setup/test_setup.py` (1 OK), `npm outdated`, `npm audit` (0), OSV batch query (291 crates), crates.io / npm / GitHub / Rust / Node / endoflife.date APIs, `docker image inspect`, a function-length script.
- **Not run or unavailable:** `cargo-outdated`, `cargo-audit` and `cargo-deny` (not installed; substituted by registry and OSV queries); the macOS and Linux-only (`#[cfg(unix)]`) tests; the native installer tests; any performance profiling; the PowerShell test scripts under `tests/*.ps1`.
- **Unverified:** the OAuth revoke endpoint and JWKS URL (absent from the fetched docs); actual Windows ACLs on the account directory; whether the 0%-coverage files are truly untested or only unmeasured.
- **Confidence:** **Medium-High.** Currency, test and security-control findings are tool- or registry-verified. Architecture and readability scores rest on sampled reading of about 18% of production code.
