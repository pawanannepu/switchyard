# Control

Keeping many agents safe, approved and within limits. Back to the [index](index.md).

## Slice 2: Run many safely

### 11. Worktree sandbox & destructive action guard · in-progress
Keep each agent confined to its own worktree, and make sure nothing destructive happens to your repository without your confirmation.
**Done when:** an agent process cannot write outside its worktree; destructive actions (discarding a workspace, deleting a branch, force operations, overwriting uncommitted changes) always ask first; a killed or crashed agent can't leave the repo in a broken state; tests cover each guard with the fake agent.
spec [0010](../specs/0010-worktree-sandbox-guard.md) · code in `crates/sy-infra/src/sandbox.rs`, `crates/sy-daemon/src/launch.rs`, `crates/sy-infra/src/git.rs`, `apps/desktop/src/features/project/`
- [x] Design it (spec): `/architect worktree sandbox & destructive action guard`
- [x] Build it: `/develop worktree sandbox & destructive action guard`
  - [x] Sandbox port and macOS sandbox-exec profile (AC-1, AC-3)
  - [x] Per run policy from the worktree, git dir, agent dirs and project settings (AC-1, AC-2)
  - [x] Confirmed destructive methods and stale lock clearing (AC-4 to AC-6)
  - [x] engine.info sandbox, header chip, project settings screen (AC-2, AC-7)
- [ ] Verify it: `/check verify worktree sandbox & destructive action guard` (skipped in the one pass build)
- [ ] Test it: `/test worktree sandbox & destructive action guard` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review worktree sandbox & destructive action guard`
- [ ] Document it: `/document worktree sandbox & destructive action guard`

### 12. Approvals inbox · in-progress
Every agent's permission requests in one place, so you can approve across all agents without hunting through terminals.
**Done when:** permission requests from all running agents appear in one inbox with what's being asked and by which agent; you can approve or deny from there by keyboard; the answer reaches the agent through its official CLI; each project has a default permission mode.
spec [0011](../specs/0011-approvals-inbox.md), [0032](../specs/0032-agent-activity-screens-approvals.md), [0033](../specs/0033-interface-redesign.md) · code in `apps/desktop/src/features/approvals/`, `crates/sy-daemon/src/launch.rs`
- [x] Design it (spec): `/architect approvals inbox`
- [x] Build it: `/develop approvals inbox`
  - [x] Project permission mode and approval route at launch (AC-4)
  - [x] Approvals store, inbox screen, keyboard, sidebar count (AC-1 to AC-3)
  - [x] Workspace banner and project settings section (AC-4, AC-5)
- [ ] Verify it: `/check verify approvals inbox` (skipped in the one pass build)
- [ ] Test it: `/test approvals inbox` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review approvals inbox`
- [ ] Document it: `/document approvals inbox`

## Slice 7: Limits and cost

### 26. Concurrency limits & queue · in-progress
Clear limits on how many agents run at once, so a big batch doesn't overload your machine.
**Done when:** you can set a global and a per project limit on running agents; tasks over the limit wait in a visible queue and start when a slot frees; the board shows what's running and what's queued.
spec [0022](../specs/0022-concurrency-limits-queue.md) · code in `crates/sy-daemon/src/queue.rs`, `apps/desktop/src/features/work/queue.ts`, `apps/desktop/src/features/settings/LimitSettings.tsx`
- [x] Design it (spec): `/architect concurrency limits & queue`
- [x] Build it: `/develop concurrency limits & queue`
  - [x] Queued run launch in AgentRuns (AC-2)
  - [x] Limits, FIFO admission, pump, restore, queue.list (AC-1 to AC-4)
  - [x] Limit settings and queue positions in the UI (AC-4)
- [ ] Verify it: `/check verify concurrency limits & queue` (skipped in the one pass build)
- [ ] Test it: `/test concurrency limits & queue` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review concurrency limits & queue`
- [ ] Document it: `/document concurrency limits & queue`

### 27. Usage, cost & time tracking · in-progress
See what each task, agent and project costs in time, tokens and money.
**Done when:** each task records running time, and token usage and cost when its agent's CLI reports them; totals show per task, per agent and per project; when an agent doesn't report usage, it's shown as unknown, never guessed; all of it stays local.
spec [0023](../specs/0023-usage-cost-time.md) · code in `crates/sy-adapter-api/src/contract.rs`, `crates/sy-daemon/src/api/usage.rs`, `apps/desktop/src/features/usage/`
- [x] Design it (spec): `/architect usage, cost & time tracking`
- [x] Build it: `/develop usage, cost & time tracking`
  - [x] Usage report in the contract, driver channel, migration 8 (AC-1, AC-2)
  - [x] Claude status line usage (AC-3)
  - [x] usage.summary, Usage screen and workspace tab (AC-4, AC-5)
- [ ] Verify it: `/check verify usage, cost & time tracking` (skipped in the one pass build)
- [ ] Test it: `/test usage, cost & time tracking` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review usage, cost & time tracking`
- [ ] Document it: `/document usage, cost & time tracking`

