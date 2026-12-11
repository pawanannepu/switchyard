# 0014. Codex, Gemini CLI and OpenCode adapters

**Date**: 2026-12-12
**Status**: In Progress

## Summary

Three more agents run exactly like Claude Code: through their own installed and signed in CLI, interactive in the workspace terminal, each in its own crate under `crates/sy-adapters/` with one registration line in the engine and no core change. Codex and Gemini CLI report their status, messages and sessions through their own hook systems, wired to `sy-signal` for the run only (a `-c` config override for Codex, a system settings file for Gemini), never by editing your config. OpenCode has no stable hook interface yet, so its status comes from its output and a quiet timer. Decided in one pass; choices marked **Assumed** are the recommended option, made against each CLI's documentation as of 2026-12.

## Requirements (shared)

- **AC-1**: Each adapter launches through its CLI, interactive in the PTY, with the task prompt, the model option, the generic `permission_mode` (spec 0011) mapped to the CLI's flags, and resume from the agent's session id when the CLI has one.
- **AC-2**: Each reports `running`, `waiting_input`, and through its exit `finished` or `failed`; permission prompts are reported as approval requests (held hooks where the CLI supports them, else detected prompts answered by typing).
- **AC-3**: Detection asks the CLI (`--version`, and a login status command where there is one); no adapter reads a token or a config file.
- **AC-4**: No core code changes: a crate per adapter, plus one `adapters.register(...)` line each in `sy-daemon`.

## Codex (feature 15)

- Launch: `codex [-m <model>] [--ask-for-approval <policy>] [--sandbox <mode>] [-c projects."<worktree>".trust_level="trusted"] -c hooks=<inline TOML> [resume <session>] [<prompt>]`.
- Hooks (**Assumed**: Codex's Claude compatible hooks engine, configured through a `-c hooks=…` config layer): `SessionStart` (session ref), `UserPromptSubmit` (running, message), `Stop` (waiting, message), `PostToolUse` (running, commands and file changes), `PermissionRequest` held for the inbox with the Claude style decision reply.
- Permission mapping: `default` and `acceptEdits` → `--ask-for-approval on-request --sandbox workspace-write`; `plan` → `--sandbox read-only`; `bypassPermissions` → `--ask-for-approval never --sandbox workspace-write`.
- Sandbox: Codex confines its own commands with the same macOS mechanism, which can't nest, so the engine doesn't wrap Codex in its outer sandbox (launch hooks skip it for agents in `SELF_SANDBOXED`) and Codex always runs with at most `workspace-write`.
- Detection: `codex --version`, then `codex login status` (exit 0 is signed in).

## Gemini CLI (feature 16)

- Launch: `gemini [-m <model>] [--approval-mode default|auto_edit|yolo] [--resume <session>] -i <prompt>`, with `GEMINI_CLI_SYSTEM_SETTINGS_PATH` pointing at a settings file in the launch dir that holds the hooks.
- Hooks: `SessionStart` (session ref), `BeforeAgent` (running, message), `AfterAgent` (waiting, message), `AfterTool` (running, file changes and commands), `Notification` (a tool permission prompt becomes an approval request answered by typing: Enter approves the highlighted "allow once", Esc denies).
- Detection: `gemini --version`; sign in state is unknown (no status command).

## OpenCode (feature 17)

- Launch: `opencode [--model <provider/model>] [--agent plan] [--session <id>] --prompt <prompt>`, with `OPENCODE_CONFIG_CONTENT` setting its permission rules from the permission mode (`default`: edit and bash ask; `acceptEdits`: edit allow, bash ask; `bypassPermissions`: allow).
- Status (**Assumed**, `StatusSource::Patterns`): output means running; 4 seconds of quiet means waiting for input; a permission prompt in the output ("Permission required", "Allow once") is an approval request answered by typing (Enter allows once, Esc rejects).
- Detection: `opencode --version`.

## Build plan

1. Codex crate, Gemini crate, OpenCode crate, each with unit tests of its launch plan and decoder. (AC-1 to AC-3)
2. Register all three; launch hooks skip the outer sandbox for self sandboxing agents. (AC-4)

## Consequences

**Positive**: four first class agents on one contract.
**Negative**: CLI flags and hook payloads change between releases; each adapter is small enough to update in one place. OpenCode's status is best effort until it has hooks.
