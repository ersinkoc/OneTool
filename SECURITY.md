# Security and privacy

## Reporting

Do not post sensitive details in public issues or pull requests. Check the [repository security page](https://github.com/ersinkoc/OneTool/security) for **Report a vulnerability**. If private reporting is unavailable, ask the maintainer for a private channel without disclosing details.

Include the affected version or commit, operating system, impact and a minimal example using synthetic files. Never attach credentials, private code, raw checkpoints or unsanitized output. No response deadline or backport policy is currently promised.

## What leaves your machine

- The CLI sends prompts and tool results to OpenAI. A tool can print any file in the imported snapshot. Offline Docker limits the tools’ network access, not the CLI’s.
- Login and model access require connectivity. Docker may download pinned images before starting a container.
- `/diff`, `/output`, `/history`, `/plan`, `/verify` and tool previews can expose private data on screen or in logs. `--tool-details off` hides automatic previews, not model input or saved data.

## What stays on disk

`~/.onetool/session.json` contains account data. Checkpoints, pre-edit backups and archives under `~/.onetool/sessions/session-NAME/` can include project contents and conversation history. These files are **unencrypted**. Keep the directory private. `onetool logout` removes local tokens and revokes the refresh grant, not the client registration or saved projects.

## Working with projects

Bash runs without approval in Linux Docker. The host CLI applies eligible additions and edits automatically after each answer in a synced session. Use version control, review the [import filters and recovery rules](docs/workspace.md) and inspect changes before running them locally. Ignore rules are not a secret scanner.

Use `onetool --isolated` for a blank project without automatic publication. `onetool run --source DIR` shares a read-only copy, not a confidential one. Share only files you intend to expose to the model.
