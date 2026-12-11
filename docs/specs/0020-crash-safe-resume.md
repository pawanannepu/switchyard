# 0020. Crash safe resume

**Date**: 2026-12-12
**Status**: In Progress

## Summary

The app can crash or quit without touching an agent (spec 0001). When the engine itself restarts, every run it was supervising becomes Interrupted, and the processes it left behind are stopped (specs 0002 and 0004). This feature finishes the picture: a startup repair pass leaves no worktree or branch half made, and every interrupted workspace offers Resume (a new run that continues the agent's own session) or Restart (a fresh run with the task's prompt), one at a time or all at once. Decided in one pass; choices marked **Assumed** are the recommended option.

## Requirements

- **AC-1**: At engine start, after spec 0002's recovery: every workspace the recovery discarded from `preparing` gets its leftover worktree and branch removed and the error "Interrupted while preparing: the engine restarted"; every open workspace whose worktree folder is gone gets the error "The worktree folder is missing" (its branch stays); every open worktree has a stale `index.lock` cleared (spec 0010, AC-6); `git worktree prune` runs once per project.
- **AC-2**: `workspace.resume { workspace_id }` starts a new agent run that resumes the newest agent run's session (`resumes_run_id`, the adapter's resume flag) with the prompt "Continue where you left off."; it fails with a clear message when the agent can't resume or reported no session. `workspace.restart { workspace_id }` stops any live run and starts a fresh run with the task's prompt.
- **AC-3**: `workspace.resume_all` resumes every open workspace whose newest agent run is `lost` and resumable, and restarts the rest of those, returning how many of each. **Assumed**: never automatic; the UI offers it.
- **AC-4**: The UI shows a banner on the board when workspaces were interrupted ("N agents were interrupted when the engine restarted") with Resume all, and Resume and Restart on each interrupted workspace's header and in the palette.
- **AC-5**: Reattaching to a process a dead engine left is not offered (**Assumed**, spec 0004's decision: the PTY's owner died, so the process can't be driven again); resuming the agent's own session is the supported path.

## Build plan

1. Startup repair pass. (AC-1)
2. `Tasks::resume`, `Tasks::restart`; `workspace.resume`, `workspace.restart`, `workspace.resume_all`. (AC-2, AC-3)
3. Board banner, header actions, palette. (AC-4)
