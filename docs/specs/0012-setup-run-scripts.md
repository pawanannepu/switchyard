# 0012. Setup and run scripts

**Date**: 2026-12-12
**Status**: In Progress

## Summary

Each project can define setup scripts that run in every new worktree before the agent starts (install dependencies, copy a local config), and named run scripts you start from a workspace with one action (a dev server, the tests). Scripts live in the project settings, so they're versioned like every other setting, and can also come from a `.switchyard/config.json` file your team commits. A script runs like an agent run: in a real terminal, with its output saved, inside the same sandbox. A failing setup stops the task and shows why. Decided in one pass; choices marked **Assumed** are the recommended option.

## Requirements

- **AC-1**: Project settings `scripts.setup` (a command, or a list run in order) and `scripts.run` (a list of `{ name, command }`) hold a project's scripts; each change bumps `settings_revision` and journals `project_setting_changed` (**Assumed**: settings rather than spec 0002's `script` table, so scripts version with the settings, as the scope asks).
- **AC-2**: The repository file `.switchyard/config.json` (`{ "setup": string | string[], "scripts": [{ "name", "command" }] | { name: command } }`) is read from the worktree at preparation and from the main checkout for display. Settings win: a settings `scripts.setup` replaces the file's, and a settings run script replaces the file's of the same name.
- **AC-3**: After the worktree is made and before the workspace is `ready`, each setup script runs in order as a `setup` run (kind `setup`, `run.input` holding its name), with `<login shell> -c <command>` in the worktree. A non zero exit, or more than `scripts.setup_timeout_ms` (default 20 minutes), stops there: the workspace fails with "Setup script <name> failed (exit N)" and its log stays readable.
- **AC-4**: `workspace.scripts { workspace_id }` lists the setup and run scripts with their source and which run scripts are running; `workspace.run_script { workspace_id, name }` starts one as a `run_script` run (several may run at once; starting one that is already running returns the live run). `run.stop` stops it.
- **AC-5**: Every script and agent run gets `SWITCHYARD_WORKSPACE_ID`, `SWITCHYARD_BRANCH`, `SWITCHYARD_ROOT_PATH` (the main checkout) and `SWITCHYARD_PORT` (a stable per workspace port in 4100 to 13090, step 10) in its environment.
- **AC-6**: The UI: a Scripts section in project settings (edit setup and run scripts, see the repository file's), a Scripts tab in the workspace (start, stop, watch each script's terminal), setup output shown while the workspace prepares.

## Decision

Scripts reuse the agent run machinery through a built in `ScriptAdapter` (`sy-core::scripts`): the PTY, the saved log, the live terminal, stop, the sandbox, limits. `StartRun` gains `kind` and an adapter override. A script is a command line you wrote, so it runs through your shell's `-c`; the engine never builds a shell string from other input.

## Build plan

1. `StartRun.kind` and adapter override; `ScriptAdapter`; script resolution. (AC-1 to AC-3)
2. Launch hooks: run setup scripts in `prepare`, workspace environment for every run. (AC-3, AC-5)
3. `workspace.scripts`, `workspace.run_script`. (AC-4)
4. UI: project settings section, workspace Scripts tab, setup terminal while preparing. (AC-6)

## Consequences

**Positive**: every worktree is ready before the agent starts; scripts are visible and stoppable like agents.
**Negative**: a slow setup delays the agent; the timeout bounds it.
