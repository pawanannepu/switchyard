# 0024. Commit, pull requests and CI status through your own gh CLI

**Date**: 2026-12-12
**Status**: In Progress

## Summary

From a workspace you commit its changes, push its branch, and open a pull request. An agent drafts the title and description, and you edit them before anything is sent. Pushing always asks first. The forge work goes through your own signed in GitHub CLI (`gh`), so switchyard stores no forge token. Once a pull request is open, its CI checks show on the workspace and the board and refresh on their own; a failing check opens its log, and one action hands the failure back to the agent as a follow up. Decided in one pass; choices marked **Assumed** are the recommended option.

## Requirements (feature 28)

- **AC-1**: `workspace.commit { workspace_id, message }` stages everything in the worktree and commits it with your git identity and hooks; nothing to commit is not an error (`committed: false`).
- **AC-2**: `pr.draft { workspace_id }` asks Claude Code headless (`claude -p`, in the worktree, read only, 120 s) for a title and description from the commit log, the diff stat and up to 60 KiB of the diff; when Claude isn't installed or fails, it falls back to a template from the commit log and diff stat (**Assumed**: one drafting agent, Claude Code, the first class one; the template keeps it working everywhere). Nothing is sent anywhere by drafting except to your agent CLI.
- **AC-3**: `pr.push { workspace_id, remote?, confirm: true }` pushes the branch with upstream (`git push -u <remote> <branch>:<branch>`), never force; the default remote is `origin`. The UI confirms first, naming the remote and branch.
- **AC-4**: `pr.create { workspace_id, title, body, draft? }` runs `gh pr create --head <branch> --base <project base> --title … --body …` in the worktree, then reads the PR back with `gh pr view --json`; it's stored in migration 9's `pull_request` table and broadcast as `pr.changed`. Without `gh` (or signed out), it returns a clear error and the UI offers the forge's compare page link for the pushed branch instead.
- **AC-5**: `pr.get { workspace_id }` returns the workspace's pull request with its checks, its remotes, and whether `gh` is installed and signed in (`gh auth status`, never reading its token).

## Requirements (feature 29)

- **AC-6**: Every 60 seconds (and on `pr.refresh`), for each open pull request, the engine runs `gh pr view --json state,mergedAt` and `gh pr checks --json name,state,bucket,link`, stores the checks in migration 9's `ci_check` table, updates the state (open, merged, closed), and broadcasts `pr.changed` when anything changed.
- **AC-7**: The workspace shows a Pull request tab with the PR link, state and each check with its status; the board card shows a CI summary dot (passing, failing, pending). A check's link opens in your browser through the app host's `open_external` command (https only).
- **AC-8**: `pr.fix_check { workspace_id, check }` reads the failing run's log tail with `gh run view <id> --log-failed` (at most 20 KiB) and sends it to the agent as a follow up in the same workspace (the fix lands on the same branch and pull request).

## Build plan

1. `sy-infra::forge` (`gh` driver) and migration 9 tables with store methods. (AC-4 to AC-6)
2. `workspace.commit`, `pr.draft`, `pr.push`, `pr.create`, `pr.get`, `pr.refresh`, `pr.fix_check`; the CI poller and `pr.changed`. (AC-1 to AC-8)
3. Host `open_external`. (AC-7)
4. UI: Pull request tab (commit, draft and edit, push with confirmation, create), checks with logs and Fix, board CI dot. (AC-1 to AC-8)

## Consequences

**Positive**: no token in switchyard; your `gh` setup, SSO and credentials just work.
**Negative**: GitHub only for creating pull requests and CI; other forges get push and a compare link.
