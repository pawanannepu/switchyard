# Review

Reviewing, comparing and shipping what agents produce. Back to the [index](index.md).

## Slice 5: Review and compare

### 20. Line level diff review · in-progress
A built in diff viewer where you review, comment on, edit, accept or reject changes line by line.
**Done when:** you review a workspace's changes file by file; you can accept or reject each hunk or line, edit lines in place, and leave line comments that go back to the agent as a follow up; all of it works by keyboard; the diff updates while the agent keeps working.
spec [0017](../specs/0017-line-level-diff-review.md) · code in `crates/sy-core/src/review.rs`, `crates/sy-infra/src/worktree_files.rs`, `crates/sy-daemon/src/api/review.rs`, `apps/desktop/src/features/workspace/ReviewLayer.tsx`
- [x] Design it (spec): `/architect line level diff review`
- [x] Build it: `/develop line level diff review`
  - [x] Partial reject patch and workspace.hunk (AC-1)
  - [x] Confined worktree file read and write (AC-3)
  - [x] Migration 7, review comments, review.send (AC-4)
  - [x] Review layer UI, keyboard, live refresh (AC-2, AC-5, AC-6)
- [ ] Verify it: `/check verify line level diff review` (skipped in the one pass build)
- [ ] Test it: `/test line level diff review` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review line level diff review`
- [ ] Document it: `/document line level diff review`

### 21. Editor & terminal handoff · in-progress
One click to open a workspace in your own editor or a terminal at its worktree.
**Done when:** from any workspace, one action opens the worktree in your chosen editor, and another opens a terminal there; the editor is configurable and detected where possible.
spec [0018](../specs/0018-editor-terminal-handoff.md) · code in `crates/sy-infra/src/handoff.rs`, `crates/sy-daemon/src/api/handoff.rs`, `apps/desktop/src/features/workspace/handoff.tsx`
- [x] Design it (spec): `/architect editor & terminal handoff`
- [x] Build it: `/develop editor & terminal handoff`
  - [x] App detection and open -a (AC-1, AC-2)
  - [x] handoff.apps and workspace.open (AC-1, AC-2)
  - [x] Header buttons, palette commands, Settings (AC-3)
- [ ] Verify it: `/check verify editor & terminal handoff` (skipped in the one pass build)
- [ ] Test it: `/test editor & terminal handoff` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review editor & terminal handoff`
- [ ] Document it: `/document editor & terminal handoff`

### 22. Compare agents & pick a winner · in-progress
Give the same task to several agents or models, compare their results side by side, then merge the winner.
**Done when:** one task fans out to several agents or models, each in its own worktree; you see their diffs, status and time side by side; you pick a winner and merge it; the other worktrees and branches are cleaned up after a confirmation.
spec [0019](../specs/0019-compare-pick-winner.md), [0033](../specs/0033-interface-redesign.md) · code in `crates/sy-core/src/tasks/mod.rs`, `apps/desktop/src/features/compare/`
- [x] Design it (spec): `/architect compare agents & pick a winner`
- [x] Build it: `/develop compare agents & pick a winner`
  - [x] Several agent and model slots in New task (AC-1)
  - [x] pick_winner use case and method (AC-3)
  - [x] Compare screen with diff stats, time and agent messages (AC-2, AC-4)
- [ ] Verify it: `/check verify compare agents & pick a winner` (skipped in the one pass build)
- [ ] Test it: `/test compare agents & pick a winner` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review compare agents & pick a winner`
- [ ] Document it: `/document compare agents & pick a winner`

## Slice 8: Pull requests and CI

### 28. Commit & pull request creation · in-progress
Commit, push and open a pull request with an agent written description, using your own signed in tools.
**Done when:** you can commit a workspace's changes, push its branch and open a pull request; an agent drafts the title and description and you edit them before anything is sent; pushing always asks first; switchyard stores no forge tokens.
spec [0024](../specs/0024-pull-requests-ci.md) · code in `crates/sy-infra/src/forge.rs`, `crates/sy-daemon/src/api/pr.rs`, `apps/desktop/src/features/workspace/PullRequestTab.tsx`
- [x] Design it (spec): `/architect commit & pull request creation`
- [x] Build it: `/develop commit & pull request creation`
  - [x] gh driver and migration 9 (AC-4, AC-5)
  - [x] Commit, agent draft, confirmed push, pr.create (AC-1 to AC-5)
  - [x] Pull request tab with editable draft (AC-1 to AC-5)
- [ ] Verify it: `/check verify commit & pull request creation` (skipped in the one pass build)
- [ ] Test it: `/test commit & pull request creation` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review commit & pull request creation`
- [ ] Document it: `/document commit & pull request creation`

### 29. CI status · in-progress
See each pull request's CI checks on its workspace and the board.
**Done when:** a workspace with an open pull request shows its CI checks as they update; a failing check opens its log; you can hand a failure back to the agent as a follow up task.
spec [0024](../specs/0024-pull-requests-ci.md) · code in `crates/sy-daemon/src/api/pr.rs`, `apps/desktop/src-tauri/src/pick.rs`, `apps/desktop/src/features/workspace/PullRequestTab.tsx`
- [x] Design it (spec): `/architect ci status`
- [x] Build it: `/develop ci status`
  - [x] CI poller, pr.refresh, pr.changed (AC-6)
  - [x] Checks on the tab and board, open_external for logs (AC-7)
  - [x] pr.fix_check follow up (AC-8)
- [ ] Verify it: `/check verify ci status` (skipped in the one pass build)
- [ ] Test it: `/test ci status` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review ci status`
- [ ] Document it: `/document ci status`

