# Workspaces

Running tasks, their environments, recovery, history and prompts. Back to the [index](index.md).

## Slice 1: Core task loop

### 8. Core task loop · in-progress
The thinnest real thread through every layer: add a local repo as a project, run one task with Claude Code in its own worktree, watch it live, review the diff, merge or discard. This is also the walking skeleton.
**Done when:** you add a git repo as a project; a task creates a new worktree and branch and starts Claude Code there through its installed CLI; output streams live into the workspace terminal with its status; you can read the full diff, then merge into the base branch or discard, both behind a confirmation; the agent never writes to your main checkout.
spec [0007](../specs/0007-core-task-loop.md), [0032](../specs/0032-agent-activity-screens-approvals.md), [0033](../specs/0033-interface-redesign.md) · code in `crates/sy-core/src/tasks/`, `crates/sy-core/src/git.rs`, `crates/sy-infra/src/git.rs`, `crates/sy-adapters/claude/`, `crates/sy-daemon/src/api/`, `apps/desktop/src/features/{work,board,workspace}/`
- [x] Design it (spec): `/architect core task loop`
- [x] Build it: `/develop core task loop`
  - [x] Protocol, migration 0004 and the AppStore port (AC-1, AC-2, AC-5, AC-7)
  - [x] Git port, diff parser and GitCli (AC-8, AC-9, AC-11)
  - [x] Task use cases: projects, worktrees, merge, discard, follow up (AC-1 to AC-12)
  - [x] Claude Code launch and hooks decoder (AC-6)
  - [x] UI: projects, new task, board, workspace terminal and changes (AC-13)
- [ ] Verify it: `/check verify core task loop` (skipped in the one pass build)
- [ ] Test it: `/test core task loop` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review core task loop`
- [ ] Document it: `/document core task loop`

## Slice 2: Run many safely

### 9. Parallel workspace board · in-progress
Many workspaces side by side, each with its own terminal and live status, so you can see everything running at a glance.
**Done when:** you can run several tasks at once, each in its own workspace; a board shows every workspace's status (running, waiting for input, finished, failed); you can switch between them by keyboard; the UI stays responsive with a dozen agents streaming at once.
spec [0008](../specs/0008-parallel-workspace-board.md), [0032](../specs/0032-agent-activity-screens-approvals.md), [0033](../specs/0033-interface-redesign.md) · code in `apps/desktop/src/features/board/`, `apps/desktop/src/shell/slots.tsx`
- [x] Design it (spec): `/architect parallel workspace board`
- [x] Build it: `/develop parallel workspace board`
  - [x] Grouped board, filters, keyboard navigation (AC-1, AC-2, AC-3, AC-6)
  - [x] Terminals grid with visibility based attach (AC-4, AC-5)
  - [x] Next and previous workspace (AC-3)
- [ ] Verify it: `/check verify parallel workspace board` (skipped in the one pass build)
- [ ] Test it: `/test parallel workspace board` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review parallel workspace board`
- [ ] Document it: `/document parallel workspace board`

### 10. Attention notifications · in-progress
Tell you the moment an agent needs you, so you don't have to watch every terminal.
**Done when:** you get an OS notification when an agent is waiting for input, finishes or fails; clicking it opens that workspace; the board shows an attention badge; you can mute notifications per project.
spec [0009](../specs/0009-attention-notifications.md), [0032](../specs/0032-agent-activity-screens-approvals.md) · code in `crates/sy-daemon/src/api/attention.rs`, `apps/desktop/src-tauri/src/notify.rs`, `crates/sy-client/src/relay.rs`, `apps/desktop/src/features/settings/`
- [x] Design it (spec): `/architect attention notifications`
- [x] Build it: `/develop attention notifications`
  - [x] Protocol: attention, mark seen, project settings, host navigate (AC-2, AC-4 to AC-6)
  - [x] Engine observer and mute rules (AC-1, AC-2)
  - [x] Host notifications, throttle, activation navigation (AC-3, AC-4)
  - [x] UI: seen, navigate, mute, settings (AC-5, AC-6)
- [ ] Verify it: `/check verify attention notifications` (skipped in the one pass build)
- [ ] Test it: `/test attention notifications` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review attention notifications`
- [ ] Document it: `/document attention notifications`

## Slice 3: Project environment

### 13. Setup & run scripts · in-progress
Reusable per project scripts, so every fresh worktree is ready to run before the agent starts.
**Done when:** a project's setup script runs automatically in each new worktree before the agent starts, and its failure is shown clearly and stops the task; saved run scripts (a dev server, tests) start from the workspace with one action; scripts are versioned with the project's settings.
spec [0012](../specs/0012-setup-run-scripts.md) · code in `crates/sy-core/src/scripts.rs`, `crates/sy-daemon/src/launch.rs`, `crates/sy-daemon/src/api/scripts.rs`, `apps/desktop/src/features/{project,workspace}/`
- [x] Design it (spec): `/architect setup & run scripts`
- [x] Build it: `/develop setup & run scripts`
  - [x] StartRun kind and adapter override, ScriptAdapter, script resolution (AC-1 to AC-3)
  - [x] Setup scripts in preparation and the workspace environment (AC-3, AC-5)
  - [x] workspace.scripts, workspace.run_script, project.scripts (AC-4)
  - [x] Project scripts section and workspace Scripts tab (AC-6)
- [ ] Verify it: `/check verify setup & run scripts` (skipped in the one pass build)
- [ ] Test it: `/test setup & run scripts` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review setup & run scripts`
- [ ] Document it: `/document setup & run scripts`

### 14. Environment variables & secrets · in-progress
Per project environment variables and secrets, available to scripts and agents, kept safe.
**Done when:** per project variables are passed to setup scripts, run scripts and agent processes; secrets live in the OS secure storage, never in plain text on disk; secrets never appear in logs or diagnostics and are masked in the UI.
spec [0013](../specs/0013-environment-variables-secrets.md) · code in `crates/sy-core/src/secrets.rs`, `crates/sy-infra/src/secrets.rs`, `crates/sy-daemon/src/envvars.rs`, `apps/desktop/src/features/project/EnvSection.tsx`
- [x] Design it (spec): `/architect environment variables & secrets`
- [x] Build it: `/develop environment variables & secrets`
  - [x] Migration 5, AppStore env methods, Secrets port and keychain store (AC-1, AC-7)
  - [x] env.set, env.list, env.delete (AC-2, AC-3)
  - [x] Launch variables with scrubber registration (AC-4, AC-5)
  - [x] Project Environment section (AC-6)
- [ ] Verify it: `/check verify environment variables & secrets` (skipped in the one pass build)
- [ ] Test it: `/test environment variables & secrets` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review environment variables & secrets`
- [ ] Document it: `/document environment variables & secrets`

## Slice 6: Recovery and first release

### 23. Crash safe resume · in-progress
After an app crash or restart, you pick up exactly where you were.
**Done when:** after a crash or restart, every workspace reappears with its correct status; agent processes left behind are found and reattached or stopped cleanly; you can resume or restart any task; no worktree or branch is left broken.
spec [0020](../specs/0020-crash-safe-resume.md) · code in `crates/sy-daemon/src/repair.rs`, `crates/sy-core/src/tasks/mod.rs`, `apps/desktop/src/features/workspace/resume.tsx`
- [x] Design it (spec): `/architect crash safe resume`
- [x] Build it: `/develop crash safe resume`
  - [x] Startup repair pass (AC-1)
  - [x] Resume, restart and resume all (AC-2, AC-3, AC-5)
  - [x] Board banner, header actions, palette (AC-4)
- [ ] Verify it: `/check verify crash safe resume` (skipped in the one pass build)
- [ ] Test it: `/test crash safe resume` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review crash safe resume`
- [ ] Document it: `/document crash safe resume`

## Slice 9: History

### 30. Task history & lifecycle controls · in-progress
A persistent, searchable record of every task, plus full control over a task's life.
**Done when:** every task keeps its conversation, commands run and files changed; you can search and reopen past tasks; you can pause, stop, resume and restart a task from its workspace or the board.
spec [0025](../specs/0025-task-history-lifecycle.md), [0033](../specs/0033-interface-redesign.md) · code in `crates/sy-infra/migrations/0010_search.sql`, `crates/sy-daemon/src/api/history.rs`, `crates/sy-daemon/src/pause.rs`, `apps/desktop/src/features/history/`, `apps/desktop/src/features/workspace/ActivityTab.tsx`
- [x] Design it (spec): `/architect task history & lifecycle controls`
- [x] Build it: `/develop task history & lifecycle controls`
  - [x] Migration 10 search index, search and unarchive (AC-1, AC-2)
  - [x] history.search, archive, unarchive, delete (AC-2, AC-3)
  - [x] Pause and continue (AC-5)
  - [x] History screen, Activity tab, lifecycle actions (AC-4 to AC-6)
- [ ] Verify it: `/check verify task history & lifecycle controls` (skipped in the one pass build)
- [ ] Test it: `/test task history & lifecycle controls` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review task history & lifecycle controls`
- [ ] Document it: `/document task history & lifecycle controls`

## Slice 10: Prompts

### 31. Prompt templates · in-progress
Saved prompts per project, so common tasks start in one step.
**Done when:** you can save, edit and delete prompt templates per project, with variables you fill in when starting a task; starting a task (or a comparison) from a template works from the command palette.
spec [0026](../specs/0026-prompt-templates.md) · code in `crates/sy-core/src/templates.rs`, `crates/sy-daemon/src/api/templates.rs`, `apps/desktop/src/features/templates/`, `apps/desktop/src/features/project/TemplatesSection.tsx`
- [x] Design it (spec): `/architect prompt templates`
- [x] Build it: `/develop prompt templates`
  - [x] Migration 11, template store and methods, task template id (AC-1, AC-2, AC-4)
  - [x] Variable parsing in engine and UI (AC-3)
  - [x] Templates section, fill dialog, palette commands (AC-5)
- [ ] Verify it: `/check verify prompt templates` (skipped in the one pass build)
- [ ] Test it: `/test prompt templates` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review prompt templates`
- [ ] Document it: `/document prompt templates`

