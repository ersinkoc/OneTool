# GitHub setup for ersinkoc/OneTool

Run from a full clone with a clean working tree, Python 3.9+ and GitHub CLI signed in to github.com as a repository admin. No extra Python packages. Review `setup.py` and the tracked `.github/` files first. The tool checks `origin`, repository identity, admin permission and the default branch (`main`). API access to security settings may require additional account permissions.

| Action | PowerShell | Linux / macOS |
| --- | --- | --- |
| Preview | `./github-setup/setup.ps1 -DryRun` | `sh github-setup/setup.sh --dry-run` |
| Apply | `./github-setup/setup.ps1 -Apply` | `sh github-setup/setup.sh --apply` |
| Preview main rules | `./github-setup/setup.ps1 -DryRun -ProtectMain` | `sh github-setup/setup.sh --dry-run --protect-main` |
| Apply main rules | `./github-setup/setup.ps1 -Apply -ProtectMain` | `sh github-setup/setup.sh --apply --protect-main` |

**No flags means preview.** Preview performs GitHub reads but writes neither files nor repository settings. Apply recomputes the plan and acts immediately. It never commits, pushes or publishes a release.

## First pass

- **Remote, immediate:** updates the description, merges topics, enables issues, discussions, squash merging, automatic deletion of merged branches, private vulnerability reporting, Dependabot alerts and automated security fixes. Other merge methods and the wiki are unchanged. Edit `SETTINGS` or `TOPICS` before preview to change the defaults. GitHub allows 20 topics; exceeding this stops setup.
- **Local only:** never seeds `.github/`; restore missing files from Git. If CI exists, adds CI, release, download and license badges to a standard OneTool README without existing image markup. Existing files are kept, including any release workflow. Also check for similar workflows with other names to avoid duplicate builds. The root PR template remains in use.
- **After merge:** CI runs formatting, Clippy, tests with Docker and three native builds with installer checks. Dependabot checks Cargo and Actions weekly. Issue forms, generated release note categories and CODEOWNERS become active on the default branch. The optional manual `release.yml` creates five candidate artifacts and checksums, **not** a public release. Review runner availability and the Rust version before enabling. Downloaded artifacts may need executable permissions restored.

Inspect `git status --short --untracked-files=all`, review new files and `git diff -- README.md`, then commit the intended changes on a branch and open a PR. If a scope or repository policy blocks an operation, resolve it and preview again. Never share credentials or private logs.

## Optional second pass

Only after merging and seeing successful push CI on the current `main` commit, preview `-ProtectMain`. This separate mode only proposes an additive ruleset: prevent deletion and force pushes, and require the up-to-date `OneTool checks` status. It does not impose reviewer counts or replace existing rules. It can block direct pushes including yours. Confirm the job runs on PRs before applying. A matching ruleset name is left untouched.

## Recovery

Before applying, the script saves affected settings, the planned file list and any README being modified under `~/OneTool-setup-backups/setup-*/`. Existing GitHub configuration files are never replaced. Changes are **not transactional**: a failure may leave earlier changes applied. Preview again to see what remains. To undo, compare the backup to current settings in GitHub, restore only the intended values, remove only newly created files you have reviewed and merge README changes manually. Remove the added `OneTool main CI` ruleset in Settings → Rules if necessary. Do not overwrite later edits.
