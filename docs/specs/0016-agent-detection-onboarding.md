# 0016. Agent detection and first run onboarding

**Date**: 2026-12-12
**Status**: In Progress

## Summary

The first time you open switchyard, a short guided flow checks your machine (git, the login environment, the sandbox), lists every supported agent as installed, signed in or missing with a hint to fix it, helps you add a first project, and starts a first task, in about two minutes. The Agents screen keeps the same detection one click away, plus the generic agent configs of spec 0015. Detection only ever asks each CLI. Decided in one pass; choices marked **Assumed** are the recommended option.

## Requirements

- **AC-1**: `system.check` returns `{ git: { ok, version?, message? }, login_env, sandbox }`: git is found on the login `PATH` and answers `--version` (2.38 or newer, for `merge-tree`), the login environment status (spec 0001), and the sandbox (spec 0010).
- **AC-2**: When global setting `onboarding.done` isn't `true`, the app opens the Welcome flow: 1. Your machine (system check, each failure with its fix), 2. Agents (every adapter with installed, signed in or missing, version, hint; Check again reads your login environment again and then asks every agent, `env.refresh` and `agent.detect`), 3. First project (folder picker), 4. First task (prompt, agent), which starts it and opens its workspace and sets `onboarding.done`. Going back keeps what you chose, and an agent that is signed in is picked first. Every step can be skipped, and Skip setup ends it (**Assumed**: onboarding is a dismissible flow, never a gate).
- **AC-3**: The Agents screen (sidebar, `g a`) shows the same detection table with Check again, plus generic agents: add (a JSON editor with the template and validation errors), edit, remove (confirmed), import from a `.json` file's text (paste), and copy a config to share.
- **AC-4**: Detection never reads tokens or agent config files: only the adapters' probes run (spec 0003).

## Build plan

1. `system.check`; `Git::version`. (AC-1)
2. Welcome flow with steps and `onboarding.done`. (AC-2)
3. Agents screen with detection and generic agent management. (AC-3, AC-4)

## Consequences

**Positive**: a new user reaches a running task without reading docs.
**Negative**: the flow depends on detection finishing; it shows progress and never blocks.
