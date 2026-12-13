# 0014. Codex, Gemini CLI and OpenCode adapters

**Date**: 2026-12-12
**Status**: In Progress

## Summary

Three more agents run exactly like Claude Code: through their own installed and signed in CLI, interactive in the workspace terminal, each in its own crate under `crates/sy-adapters/` with one registration line in the engine and no core change. Codex and Gemini CLI report their status, messages and sessions through their own hook systems, wired to `sy-signal` for the run only (a `-c` config override for Codex, a system settings file for Gemini), never by editing your config. OpenCode reports through a small plugin in the run's launch dir (since spec 0032). Decided in one pass; choices marked **Assumed** are the recommended option, made against each CLI's documentation as of 2026-12.

## Requirements (shared)

- **AC-1**: Each adapter launches through its CLI, interactive in the PTY, with the task prompt, the model option, the generic `permission_mode` (spec 0011) mapped to the CLI's flags, and resume from the agent's session id when the CLI has one.
- **AC-2**: Each reports when it works and what it waits for (spec 0032, AC-1), and through its exit `finished` or `failed`; permission prompts are reported as approval requests (held hooks where the CLI supports them, else detected prompts answered by typing).
- **AC-3**: Detection asks the CLI (`--version`, and a login status command where there is one); no adapter reads a token or a config file.
- **AC-4**: No core code changes: a crate per adapter, plus one `adapters.register(...)` line each in `sy-daemon`.
- **AC-5**: `agent.models { agent_id, project_id? }` asks the agent's own CLI which models it can use now and answers `{ models: [{ id, name?, description? }], problem?, takes_model }`. switchyard ships no model names and the engine remembers none. Claude Code answers its SDK's `initialize` request (hooks and MCP servers off, no prompt, no saved session), Codex prints `codex debug models` (the entries its own picker shows), Gemini CLI answers ACP's `session/new`, OpenCode prints `opencode models`. The command runs like a detection probe (listed programs only, argument array, cwd `agent-runtime/`), plus the project's agent variables, with at most 30 s and 4 MiB of output. Every listed id is one the adapter's `launch` accepts. No list means `problem` says why, in the agent's own words where it has some, and that text is never logged. It is answered from its own task, so later requests on the connection don't wait. New task and first run setup ask whenever an agent or project is chosen, show the models in a filterable list, and take any other name you type (without spaces); changing the agent clears the model. A model only a repository's own agent config adds is not listed, because nothing in the repository runs before a task starts.

## Codex (feature 15)

- Launch: `codex [-m <model>] [--ask-for-approval <policy>] [--sandbox <mode>] -c projects={"<worktree>"={trust_level="trusted"}} -c hooks=<inline TOML> [resume <session>] [<prompt>]`. The override also carries the trust record Codex would save for exactly these hooks, because it runs no other (spec 0032, AC-5).
- Hooks (**Assumed**: Codex's Claude compatible hooks engine, configured through a `-c hooks=…` config layer): `SessionStart` (session ref), `UserPromptSubmit` (running, message), `Stop` (waiting, message), `PostToolUse` (running, commands and file changes), `PermissionRequest` held for the inbox with the Claude style decision reply.
- Permission mapping: `default` and `acceptEdits` → `--ask-for-approval on-request --sandbox workspace-write`; `plan` → `--sandbox read-only`; `bypassPermissions` → `--ask-for-approval never --sandbox workspace-write`.
- Sandbox: Codex confines its own commands with the same macOS mechanism, which can't nest, so the engine doesn't wrap Codex in its outer sandbox (launch hooks skip it for agents in `SELF_SANDBOXED`) and Codex always runs with at most `workspace-write`.
- Detection: `codex --version`, then `codex login status` (exit 0 is signed in).

## Gemini CLI (feature 16)

- Launch: `gemini [-m <model>] [--approval-mode default|auto_edit|plan|yolo] [--resume <session>]`, with `GEMINI_CLI_SYSTEM_SETTINGS_PATH` pointing at a settings file in the launch dir that holds the hooks. The prompt is typed once its input box is there: given with `-i`, Gemini CLI starts on it while its trust question is still open, so the next key answers the wrong dialog.
- Trust: Gemini CLI runs nobody's hooks in a folder you haven't trusted, so the trust question is read off the screen and becomes a `trust` request (spec 0032, AC-5). "Always" trusts the parent folder, which holds every workspace of the project. Gemini CLI then restarts itself in the same terminal. After a no it still works, and the screen alone gives its status, with its permission prompts as "waits for an answer in its terminal".
- Hooks: `SessionStart` (session ref), `BeforeAgent` (running, message), `AfterAgent` (waiting, message), `BeforeTool` (what it does), `AfterTool` (file changes, commands with their exit code), `Notification` (a permission request, a question or a plan).
- Requests: it reports requests it makes together all at once, but shows one dialog at a time. The decoder keeps them in line and passes on only the one on the screen, so a key always answers the request you saw. Lists take a digit: `1` allow once, `2` allow for this session ("always"). A no is Esc, which ends its turn; a message with the no is typed after it. Questions and plans are answered with the keys of their own forms.
- Ends without words: for an interrupt, a no or an error, `AfterAgent` says nothing useful or doesn't run. The screen then says which it was (`✕ [API Error: …]`, `Request cancelled.`).
- Not reported: retries after a rate limit, which Gemini CLI doesn't show, and the exit code of a command whose output is over 256 KiB.
- Checked against Gemini CLI 0.43 with a stand-in for its model service.
- Detection: `gemini --version`; sign in state is unknown (no status command).

## OpenCode (feature 17)

- Launch: `opencode [--model <provider/model>] [--agent plan] (--prompt <prompt> | --session <id>)`, with `OPENCODE_CONFIG_CONTENT` setting its permission rules from the permission mode (`default`: edit and bash ask; `acceptEdits`: edit allow, bash ask; `bypassPermissions`: allow) and naming our plugin. It ignores `--prompt` when it opens a session, so the message for a resumed one is typed once that is open (spec 0032, AC-21).
- Status: the plugin (`switchyard.js` in the launch dir) listens to OpenCode's own events and calls `sy-signal`: its status, messages, tool calls, task list, usage and session, and its permission requests and questions, whose answers it carries back. Only until the plugin has reported anything does the screen decide ("esc interrupt": working; its prompt box and 4 seconds of quiet: your turn).
- Detection: `opencode --version`.

## Build plan

1. Codex crate, Gemini crate, OpenCode crate, each with unit tests of its launch plan and decoder. (AC-1 to AC-3)
2. Register all three; launch hooks skip the outer sandbox for self sandboxing agents. (AC-4)

## Consequences

**Positive**: four first class agents on one contract.
**Negative**: CLI flags and hook payloads change between releases; each adapter is small enough to update in one place. An OpenCode that doesn't load the plugin falls back to its screen.
