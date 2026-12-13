# 0007. Core task loop: projects, worktrees, the Claude Code launch, diff and merge

**Date**: 2026-12-12
**Status**: In Progress

## Summary

This is the first real thread through every layer. You add a local git repository as a project. A task gets its own git worktree (a second checkout of the repo on its own branch) under `~/.switchyard/worktrees/`, and Claude Code starts there through its installed CLI, in a real terminal you watch live. When it's done you read the full diff, then merge it into the base branch or discard it, both behind a confirmation. Your main checkout is never written by the agent, and a merge into a branch that is checked out with uncommitted changes keeps those changes, refusing only when they clash with the merge.

Decided in one pass without a design conversation; choices marked **Assumed** are the recommended option.

**Changed by spec 0032**: what Claude Code reports (AC-6: a finished turn is "Your turn", not "Needs you", and its trust question is an approval you answer in the app), merging (AC-9: whether it can succeed is checked before the agent is stopped, and a workspace with nothing to merge is refused), messages (AC-12). **Changed by spec 0033**: the screens of AC-13.

## Requirements

**User stories**:
- As a developer, I want to add a repo and start a task with Claude Code in its own worktree, so my main checkout stays untouched.
- As a developer, I want to watch the agent live, read the diff, and merge or discard with one confirmed action.

**Acceptance criteria**:
- **AC-1**: `project.add { path, name?, base_branch? }` accepts any folder inside a git work tree, stores the canonical top level path (`git rev-parse --show-toplevel`, then `canonicalize`), names it after the folder unless given, and picks the base branch as: the given one, else `origin/HEAD`'s branch, else the current branch, else `main`. A path that isn't in a git repo returns `NotAGitRepo` unless `init` is given (AC-14); a bare repo returns `NotAGitRepo`; an already added repo returns `ProjectExists` with the existing project in `data`.
- **AC-2**: `project.list`, `project.archive`, `project.branches` work; archived projects are hidden unless asked for.
- **AC-3**: `task.create { project_id, prompt, title?, base_ref?, agents: [{ agent_id, options? }] }` (1 to 8 agents) creates the task and one workspace per agent in `preparing` at once, answers, and then prepares each workspace in the background: resolve `base_ref` (default the project's base branch) to a commit, `git worktree add -b <branch> <path> <commit>`, state `ready`, then start the agent run with the prompt. The title defaults to the prompt's first line, cut to 80 characters.
- **AC-4**: Branches are `<prefix><slug>-<4 hex of the workspace id>`, prefix from project setting `git.branch_prefix` (default `switchyard/`), slug from the title (lowercase ASCII, `-` separated, at most 40 chars). Worktrees live at `<worktrees root>/<project slug>-<project id 8 hex>/<branch slug>-<4 hex>`; the root is `SWITCHYARD_WORKTREES_DIR`, else `<data dir>/worktrees` when `SWITCHYARD_DATA_DIR` is set, else `~/.switchyard/worktrees` (**Assumed**: outside the repo and outside macOS protected folders, no spaces).
- **AC-5**: A failed preparation (bad ref, worktree add failure, unknown agent) leaves the workspace `discarded` with `error` set to the reason (a new nullable column), removes any half made worktree and branch, and journals a system `message` event. The UI shows it as Failed with the reason.
- **AC-6**: Claude Code launches through its installed CLI, interactive in the PTY: `claude --settings <launch dir>/settings.json [--permission-mode <mode>] [--model <model>] -- <prompt>`. The settings file wires hooks through `sy-signal`: `SessionStart` (session ref), `UserPromptSubmit` (running, user message), `Stop` (waiting for input, agent message), `Notification` for `permission_prompt`, `idle_prompt`, `elicitation_dialog` and `agent_needs_input` (waiting for input), `PostToolUse` (running; file changes for `Edit`, `Write`, `MultiEdit`, `NotebookEdit`, commands for `Bash`). The workspace trust prompt is detected in output and reported as waiting for input. Detection is unchanged (it never reads tokens).
- **AC-7**: `workspace.list { project_id?, include_closed? }` returns each workspace with its task title, agent, branch, display status, error, and latest agent run; `workspace.get` adds the task, project and every run. `workspace.changed { workspace }` is broadcast when a workspace is created, changes state, or gets a new run.
- **AC-8**: `workspace.diff { workspace_id }` returns every change in the worktree against the workspace's base commit: committed, staged, unstaged and untracked (not ignored) files, with renames detected, parsed into files, hunks and lines with old and new line numbers. Binary files are flagged without content. Output is capped at 4 MiB of patch text and 2000 files, with `truncated: true` beyond that.
- **AC-9**: `workspace.merge { workspace_id, strategy: "merge" | "squash", message?, delete_branch?, confirm: true }`: stops a live agent run, commits any uncommitted changes in the worktree (`switchyard: <title>`), then merges the branch into the project's base branch. The merge is computed with `git merge-tree --write-tree`; conflicts return `MergeConflict` with the conflicted paths and change nothing. If the base branch is checked out in a clean worktree, the merge runs there with `git merge`. If that checkout has uncommitted changes, the merge commit is made with `git commit-tree` and the checkout is fast forwarded to it (`git merge --ff-only`), which leaves files the merge doesn't touch exactly as they were, staged or not; edits to other lines of a merged file are combined (`--autostash`, after a trial `merge-tree` shows no conflict, and those edits come back unstaged). Only a real clash, or an untracked or ignored file in the way, returns `BaseDirty` with the files in `data.paths`, changing nothing. When the base isn't checked out, the new commit is made with `git commit-tree` and moved with `git update-ref` against the old value (`BaseMoved` if it changed). Then the worktree is removed, the branch deleted unless `delete_branch: false`, and the workspace becomes `merged` with `merged_commit`.
- **AC-10**: `workspace.discard { workspace_id, delete_branch?, confirm: true }` stops a live run, removes the worktree (`--force`), deletes the branch (default) and marks the workspace `discarded`.
- **AC-11**: Every destructive method refuses without `confirm: true` (`ConfirmRequired`). No git command ever runs in the main worktree except the merge of AC-9 and the read only checks before it. Every git call uses an argument array, `GIT_TERMINAL_PROMPT=0`, `LC_ALL=C`, the login `PATH`, and a 60 s timeout.
- **AC-12**: `workspace.follow_up { workspace_id, text }` types the text plus Enter into the live agent run, or, when none is live, starts a new agent run in the workspace that resumes the last session (`--resume <session ref>`) with the text as the prompt.
- **AC-13**: The UI: a projects sidebar with Add project (folder picker in the app, a path field in the dev bridge), a New task dialog (Cmd N), a workspace screen with header actions (Merge, Discard, follow up box) and tabs Terminal (live xterm, or the saved log for an ended run) and Changes (the diff, file list plus unified view), a board home listing workspaces.
- **AC-14**: A folder with no commits (outside any git repository, or in one right after `git init`) gets its first commit while it's added. `project.inspect { path }` writes nothing there and returns the base branch `project.add` would use, plus, only for such a folder, whether it is a repository already and what a first commit would hold: the file count, patterns worth ignoring that match files really there (installed packages, build output, `.env` files), and nested repositories. `project.add { path, base_branch?, init: { message?, ignore_suggested? } }` then runs `git init` on the base branch (default `init.defaultBranch`, else `main`; in an empty repository it only switches to the branch, default the current one), adds the suggested patterns to `.gitignore` when asked, keeps nested repositories out through `.git/info/exclude`, and commits everything, because tasks need a commit to branch from. Suggested files already staged are unstaged first. A failure puts the folder back as it was, including an empty repository's branch, index and exclude file. Without `init`, an empty repository is refused; with it, a project already added in that state gets its first commit and is returned. The home folder, its parents, and a repository git can't open are refused. Add project and first run setup show these fields only for such a folder; a repository with commits is added as before.

## Decision

**Chosen option**: the engine drives the system `git` CLI through a `Git` port in `sy-core` (implemented in `sy-infra`), with the use cases in a new `sy-core::tasks` module. Product tables and queries sit behind a second port, `AppStore`, implemented by the same `SqliteStore` thread, so the spine `Store` and its write queue stay as they are.

- Claude Code runs **interactive** in the PTY (**Assumed**), not headless: you can type into it, its own permission prompts still work, and a finished turn is `waiting_input`. Runner up: headless `claude -p` runs per turn (cleaner finished status, but no live terminal interaction).
- Merge via `merge-tree` plus `commit-tree` and `update-ref` when the base isn't checked out (**Assumed**): it never touches any working tree. Runner up: always a temporary worktree for the merge.
- Agents' trust prompt: shown live in the terminal; you accept it once per worktree (or trust the worktrees root in Claude Code).

**Implementation skills**: `rust-best-practices`, `tokio-patterns`, `rust-error-handling`, `rust-database`, `tauri-ipc`, `zustand`, `vercel-react-best-practices`.

## Feature design

**Data model**: migration `0004_workspace_error.sql`: `ALTER TABLE workspace ADD COLUMN error TEXT`. Everything else uses spec 0002's tables.

**Ports**: `Git` (blocking, run in `spawn_blocking`): `repo_info`, `resolve_commit`, `branches`, `default_branch`, `worktree_add`, `worktree_remove`, `branch_delete`, `status`, `diff_patch`, `untracked`, `commit_all`, `merge_tree`, `commit_tree`, `update_ref`, `merge_in_checkout`, `checked_out_branches`. `AppStore`: `board`, `set_workspace_error`.

**API surface**: `project.add`, `project.inspect`, `project.list`, `project.archive`, `project.branches`, `task.create`, `workspace.list`, `workspace.get`, `workspace.diff`, `workspace.merge`, `workspace.discard`, `workspace.follow_up`; notifications `project.changed`, `workspace.changed`. Errors: project block `ProjectNotFound -32020`, `NotAGitRepo -32021`, `ProjectExists -32022`, `GitFailed -32023`; task block `TaskNotFound -32030`, `WorkspaceNotFound -32031`, `WorkspaceClosed -32032`, `MergeConflict -32033`, `BaseDirty -32034`, `ConfirmRequired -32035`, `BaseMoved -32036`, `WorkspaceNotReady -32037`.

**Value sourcing**: base commit from `git rev-parse <base_ref>^{commit}` at preparation; display status from spec 0002's derived function (failed when `error` is set); branch prefix from `project_setting git.branch_prefix`; Claude permission mode from `project_setting approvals.default_mode` (feature 12) and the workspace's agent options; session ref from the `SessionStart` hook.

**Security model**: single user over the peer checked socket; repo paths are canonicalised; git never gets a shell string; the agent's cwd is its worktree.

## Build plan

1. Protocol types, errors, methods; migration 0004; `AppStore` in core and SQLite. (AC-1, AC-2, AC-5, AC-7)
2. `Git` port, diff parser in core; `GitCli` in infra. (AC-8, AC-9, AC-11)
3. `tasks` use cases: add project, create task with background preparation, list, diff, merge, discard, follow up. (AC-1 to AC-5, AC-7 to AC-12)
4. Claude adapter launch plus decoder. (AC-6)
5. Daemon handlers and composition. (all)
6. UI: projects, new task, board, workspace (terminal, changes, merge, discard, follow up). (AC-13)

## Consequences

**Positive**: a real end to end loop; the main checkout is safe by construction.
**Negative**: interactive Claude never "finishes" on its own; a finished turn reads as Your turn (spec 0032). The first run in each worktree asks whether you trust the folder.
**Neutral**: `AppStore` bypasses the degraded write queue; product writes fail fast while storage is degraded.
