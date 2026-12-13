# 0019. Compare agents and pick a winner

**Date**: 2026-12-12
**Status**: In Progress

## Summary

One task can fan out to several agents or models, each in its own worktree (spec 0007's `task.create` with 2 to 8 agents). A Compare screen puts them side by side: status, agent and model, time, files and lines changed, with their diffs one click away. Picking a winner merges it into the base branch, marks the others not chosen, and after a confirmation stops them and removes their worktrees and branches.

## Requirements

- **AC-1**: New task can add agent slots (agent plus model) up to 8; a task with 2 or more opens the Compare screen at `/task/$taskId`.
- **AC-2**: The Compare screen shows one column per workspace: status, agent and model, elapsed time (start to end, or to now while running), files changed and lines added and removed (from `workspace.diff`), the latest agent message when the agent reported one, and View changes and Open buttons. Columns refresh as statuses change. Agents with the same name and model are numbered, and one that changed nothing can't be picked.
- **AC-3**: `workspace.pick_winner { workspace_id, strategy?, confirm: true }` requires a task with 2 or more workspaces: it sets the winner's outcome to `winner` and every other workspace's to `not_chosen` (spec 0002's journaled outcome), merges the winner exactly like `workspace.merge`, then discards every other open workspace (stop, remove worktree, delete branch). A merge failure (conflict, dirty base) changes no outcome and discards nothing.
- **AC-4**: The pick is confirmed first, naming how many workspaces will be discarded.

## Build plan

1. `Tasks::pick_winner` and `workspace.pick_winner`. (AC-3)
2. Compare screen and route. (AC-1, AC-2, AC-4)
