# Configuration

This page is the reference for the project file, the variables that scripts and agents get, and the folders switchyard uses.

## The project file

`.switchyard/config.json` is an optional file in your repository. It can be up to 256 KiB.

| Field | Type | Meaning |
|---|---|---|
| `setup` | String or list of strings | Commands that run in each new worktree, in order, before the agent starts. |
| `scripts` | List of `{ "name", "command" }`, or an object of names and commands | Run scripts for the **Scripts** tab. Up to 50, each name up to 60 characters. |

Settings in the app win over the file:

- Setup commands in **Project settings** replace the file's `setup` list entirely.
- A run script in **Project settings** replaces the one with the same name in the file. The others stay.

## Variables in every run

Agents, setup commands and run scripts all get these variables:

| Variable | Value |
|---|---|
| `SWITCHYARD_WORKSPACE_ID` | The workspace's ID. |
| `SWITCHYARD_BRANCH` | The workspace's branch. |
| `SWITCHYARD_ROOT_PATH` | The path of your own checkout of the repository. |
| `SWITCHYARD_PORT` | A port for this workspace, from 4100 to 13090. It's the same every time. switchyard doesn't check whether another program uses it. |

They also get the variables from **Project settings > Environment**. A name can contain letters, digits and underscores. It can't start with a digit or with `SWITCHYARD_`.

## Files and folders

| What | macOS | Linux |
|---|---|---|
| Database, settings and run output | `~/Library/Application Support/dev.switchyard.app` | `~/.local/share/dev.switchyard.app` |
| Logs | `~/Library/Logs/dev.switchyard.app` | `~/.local/share/dev.switchyard.app/logs` |
| Worktrees | `~/.switchyard/worktrees` | `~/.switchyard/worktrees` |
| Secrets | Keychain, under `dev.switchyard.app` | The desktop's keyring |

> [!WARNING]
> Don't delete a worktree folder by hand while its workspace is open. Uncommitted work in it is lost. Use **Discard** instead.
