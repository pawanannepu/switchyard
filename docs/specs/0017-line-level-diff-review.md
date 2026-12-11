# 0017. Line level diff review: reject hunks and lines, edit in place, comments back to the agent

**Date**: 2026-12-12
**Status**: In Progress

## Summary

You review a workspace's changes file by file and hunk by hunk. Each hunk, or a selection of its lines, can be accepted (marked reviewed) or rejected (undone in the worktree). You can edit lines in place, and leave line comments that go back to the agent as one follow up message. Everything works by keyboard, and the diff refreshes while the agent keeps working. Decided in one pass; choices marked **Assumed** are the recommended option.

## Requirements

- **AC-1**: `workspace.hunk { workspace_id, path, old_path?, change, hunk, lines?, confirm: true }` rejects a hunk, or only the selected line indexes of it: the engine builds a patch where unselected added lines become context and unselected removed lines are dropped, then `git apply --reverse --recount` in the worktree. A file that changed since the diff was read fails with `GitFailed` and changes nothing. Rejecting a new untracked file's only hunk deletes the file.
- **AC-2**: Accepting marks a hunk reviewed in the UI (kept per workspace in local storage by a hash of its file, header and lines); reviewed hunks are dimmed and counted (**Assumed**: review marks are a reading aid, not stored in the engine).
- **AC-3**: `workspace.file_read { workspace_id, path }` and `workspace.file_write { workspace_id, path, content, expected_sha }` read and write a text file inside the worktree only: the path is relative, with no `..`, not under `.git`, resolved through symlinks to stay inside the worktree; at most 2 MiB; a write whose `expected_sha` (a content hash of what was read) no longer matches fails, so an agent's newer edit is never overwritten. Editing a hunk replaces its new side lines in the file.
- **AC-4**: Migration 7 adds spec 0002's `review_comment` table. `review.comments { workspace_id }`, `review.comment_add { workspace_id, path, line_start, line_end, side, body }`, `review.comment_update { comment_id, body?, state? }`, `review.comment_delete { comment_id }`, and `review.send { workspace_id }`, which sends every draft comment as one follow up (file, lines, the quoted lines, the comment) through `workspace.follow_up` and marks them sent with the run.
- **AC-5**: Keyboard in the Changes tab: `j` and `k` (or `n` and `p`) move between hunks, `[` and `]` between files, `a` accepts, `r` rejects (confirmed), `c` comments on the hunk's last changed line, `e` edits the hunk, Shift and arrow keys select lines for a partial reject.
- **AC-6**: The diff refreshes when the agent's run changes status and every 5 seconds while it runs.

## Build plan

1. Core: partial patch builder; `GitCli::apply_patch` (spec 0007's port). Daemon `workspace.hunk`. (AC-1)
2. Worktree file read and write with confinement and the hash check. (AC-3)
3. Migration 7, comment store methods, `review.*`, `review.send`. (AC-4)
4. UI review layer on the diff view: hunk actions, line selection, comment threads, edit dialog, keyboard, refresh. (AC-2, AC-5, AC-6)

## Consequences

**Positive**: precise review without leaving the app.
**Negative**: partial rejects depend on `git apply` matching the current file exactly; the UI refreshes and asks you to try again when it doesn't.
