# 0025. Task history, search and lifecycle controls

**Date**: 2026-12-12
**Status**: In Progress

## Summary

Every task keeps its conversation, the commands its agent ran and the files it changed (spec 0002's journal). A History screen searches all of it, archived tasks included, and reopens any task. From a workspace or the board you can pause, continue, stop, resume and restart its agent; tasks can be archived, brought back, and permanently deleted behind a typed confirmation. Decided in one pass; choices marked **Assumed** are the recommended option.

## Requirements

- **AC-1**: Migration 10 adds an FTS5 index over each task's title and prompt and every `message` event's text (spec 0002's plan), kept current by triggers and backfilled once.
- **AC-2**: `history.search { query?, project_id?, include_archived?, limit? }` returns tasks, best match first (or newest first with no query), each with a snippet around the match, its project, its open, merged and total workspace counts, and whether it's archived. Query words match as prefixes (`auth*`); quotes and operators in your text are escaped.
- **AC-3**: `task.archive`, `task.unarchive` (spec 0002's unarchive), and `task.delete { task_id, confirm: true }`: delete first discards the task's open workspaces (worktrees and branches), archives it, deletes its rows (spec 0002, AC-9) and removes its run logs.
- **AC-4**: A workspace's Activity tab lists its journal in order: your prompts and follow ups, the agent's messages, commands it ran, files it changed, status changes, approvals, with times. What belongs together is one line, and scripts run under their own name (spec 0033, AC-18).
- **AC-5**: `workspace.pause` sends SIGSTOP to the agent's process group and `workspace.unpause` sends SIGCONT; a paused workspace shows Paused (**Assumed**: kept in engine memory, since an engine restart ends the run anyway). Stopping a paused run continues it first, so its graceful stop works. Pause, Continue, Stop, Resume and Restart are in the workspace's and the board card's menu, the menu bar's Agent menu, and the palette.
- **AC-6**: The History screen (`g h`) has the search box, a project filter, archived tasks toggle, and per task what became of it, Open, Archive or Restore, and Delete. The words you searched for are marked.

## Build plan

1. Migration 10 and the search and unarchive store methods. (AC-1, AC-2)
2. `history.search`, `task.archive`, `task.unarchive`, `task.delete`. (AC-2, AC-3)
3. Pause and continue with the paused overlay. (AC-5)
4. History screen, Activity tab, lifecycle actions. (AC-4 to AC-6)
