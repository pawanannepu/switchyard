# 0028. Agent managed workspaces

**Date**: 2026-12-12
**Status**: In Progress

## Summary

An agent can hand work off to other agents: it creates a workspace with a task, checks on it, sends it a follow up, and closes it, through switchyard's own MCP server (`sy-mcp`), bundled beside the engine. The server talks to the engine on the user only socket, identified by the calling run's signal token, so every action is attributed to that agent and stays on this machine. Agent created tasks are ordinary tasks: the same limits and queue, the same sandbox, the same approvals. It's off until you turn it on per project. Decided in one pass; choices marked **Assumed** are the recommended option.

## Requirements

- **AC-1**: Project setting `agent.workspace_control` (default off). When on, every agent launched in that project gets the `switchyard` MCP server (stdio, `sy-mcp`), which reads `SWITCHYARD_SIGNAL_SOCKET` and `SWITCHYARD_SIGNAL_TOKEN` from the environment the agent passes on.
- **AC-2**: `sy-mcp` speaks MCP over stdio (`initialize`, `tools/list`, `tools/call`, `ping`) with tools `create_workspace { prompt, title?, agent?, base_ref? }`, `list_workspaces`, `workspace_status { workspace_id }`, `follow_up { workspace_id, text }`, `close_workspace { workspace_id }`.
- **AC-3**: Each tool calls one engine method `agentctl.*` with the token, on a connection that said hello as the new client kind `agent`, which may call only the stable methods and `agentctl.*`. The engine maps the token to its live run (the token dies with the run), checks the setting, and acts in the caller's own project, journaling with `actor: agent` and `actor_ref` the caller workspace.
- **AC-4**: Limits: an agent may act only on workspaces whose task it created (migration 13's `task.created_by_workspace`); a workspace created by an agent can't create more (**Assumed**: no recursion); at most 5 open agent created workspaces per caller. `close_workspace` discards (stop, remove the worktree and branch); merging stays yours.
- **AC-5**: Agent created workspaces show on the board like any other, marked with the agent that created them.

## Build plan

1. Migration 13, `ClientKind::Agent`, the gate, `agentctl.*`. (AC-3, AC-4)
2. `sy-mcp` crate and its bundling in `scripts/build-engine.mjs` and `tauri.bundle.conf.json`. (AC-2)
3. Launch hooks add the server when the setting is on; the project settings switch; the board mark. (AC-1, AC-5)
