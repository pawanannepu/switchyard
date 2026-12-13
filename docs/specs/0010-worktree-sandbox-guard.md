# 0010. Worktree sandbox and destructive action guard

**Date**: 2026-12-12
**Status**: In Progress

## Summary

Every agent runs inside an operating system sandbox that lets it write only to its own worktree, the repository's git data, temporary folders and the agent's own config and cache folders. Your main checkout and the rest of your disk are read only to it. Every action that could lose work (merge, discard, deleting a branch, rejecting changes) asks first, and the engine refuses it without an explicit confirmation. A killed agent can't leave the repo broken: stale git locks are cleared before switchyard touches the worktree again. Decided in one pass; choices marked **Assumed** are the recommended option.

## Requirements

- **AC-1**: On macOS every agent run is spawned through `/usr/bin/sandbox-exec -p <profile>` (**Assumed**: the same mechanism Claude Code's own sandbox uses). The profile allows everything except file writes, and allows writes only under: the worktree, the repository's git common dir, `/private/tmp`, `/private/var/folders`, `/dev`, the agent config and cache dirs and those of the package managers they run (`~/.claude`, `~/.claude.json*`, `~/.codex`, `~/.gemini`, `~/.opencode`, `~/.config`, `~/.local`, `~/.cache`, `~/.npm`, `~/.bun`, `~/.pnpm-store`, `~/.yarn`, `~/.cargo/registry`, `~/.cargo/git`, `~/.rustup/tmp`, `~/go/pkg`, `~/.gradle`, `~/.m2`, `~/Library/Caches`, `~/Library/Logs`, `~/Library/pnpm`, `~/Library/Application Support/Claude`), `~/.switchyard/worktrees`, and any absolute paths in project setting `sandbox.writable` (array of strings). The lists are `AGENT_HOME_DIRS` in `crates/sy-daemon/src/launch.rs` and `profile` in `crates/sy-infra/src/sandbox.rs`.
- **AC-2**: Project setting `sandbox.enabled` (default `true`) turns it off for one project; the workspace header shows a Sandboxed or Not sandboxed chip with the reason. Where the OS has no sandbox (other platforms until feature 35), runs start unsandboxed and the chip says so.
- **AC-3**: Paths in the profile are canonical (symlinks resolved) and escaped for SBPL string literals; a path that can't be represented is left out (never widened).
- **AC-4**: Destructive methods refuse without `confirm: true` with `ConfirmRequired`: `workspace.merge`, `workspace.discard`, `workspace.hunk` with action `reject` (feature 20), `workspace.pick_winner` (feature 22), `pr.push` (feature 28), `task.delete` (feature 30). The UI always confirms them first, with destructive styling, and discard deletes the branch only when ticked.
- **AC-5**: The engine never runs a force operation: no `push --force`, no `reset --hard` outside a failed merge's own `merge --abort` or `reset --merge`, no `branch -D` except discard and merge with confirmation. A merge into a checked out base with uncommitted changes is refused (`BaseDirty`, spec 0007).
- **AC-6**: Before switchyard runs git in a worktree after its runs have stopped (merge, hunk review, commit), a stale `index.lock` older than 10 seconds in that worktree's git dir is removed, so an agent killed mid commit never blocks you.
- **AC-7**: `engine.info` gains `sandbox: { available, kind }`.

## Decision

A `Sandbox` port in `sy-core` (`wrap(spawn, policy) → spawn`), implemented in `sy-infra` as `MacSandbox`; the engine's launch hooks build the policy per run. Network and reads stay open: agents need their APIs and your toolchains. Because the whole `~/.switchyard/worktrees` folder is writable, the sandbox protects your checkout and the rest of your disk, not one task's worktree from another's. Codex confines its own commands and isn't wrapped (spec 0014).

## Build plan

1. `Sandbox` port and `SandboxPolicy` (done with spec 0007's launch changes). (AC-1)
2. `MacSandbox` profile builder with canonical, escaped paths. (AC-1, AC-3)
3. Launch hooks: policy from the worktree, git common dir, agent dirs and `sandbox.writable`; `sandbox.enabled`. (AC-1, AC-2)
4. Stale lock clearing in `GitCli`. (AC-6)
5. `engine.info.sandbox`, the header chip, project switch. (AC-2, AC-7)

## Consequences

**Positive**: an agent can't touch your main checkout or home folder files.
**Negative**: `sandbox-exec` is deprecated by Apple (still shipped and used by major tools); a tool an agent runs that writes elsewhere fails until you add the path to `sandbox.writable`.
