# 0027. MCP servers and agent plugins

**Date**: 2026-12-12
**Status**: In Progress

## Summary

You configure MCP servers and agent plugins once per project, turn each on or off, and every agent that supports them gets them at launch through its own official config mechanism: Claude Code through `--mcp-config` and its settings file, Codex through `-c mcp_servers…` overrides, Gemini CLI through its settings file, OpenCode through its config content. Agents that can't take one are marked. A secret in a server's environment or headers is a reference to a project secret (spec 0013), resolved from the Keychain only at launch. Decided in one pass; choices marked **Assumed** are the recommended option.

## Requirements

- **AC-1**: Migration 12 adds spec 0002's `extension` table (`id` `ext_`, `project_id`, `kind` `mcp_server` or `plugin`, `name`, `config` JSON, `enabled`, timestamps, `UNIQUE(project_id, kind, name)`).
- **AC-2**: An MCP server config is `{ "type": "stdio", "command", "args"?, "env"? }` or `{ "type": "http", "url", "headers"? }`; an `env` or header value is a string or `{ "secret": "<project variable name>" }`, which must name a project secret, never a literal secret value (**Assumed**). A plugin config is `{ "plugin": "<name>@<marketplace>" }` for Claude Code's `enabledPlugins` (**Assumed**: the only agent with a plugin system today).
- **AC-3**: `extension.list { project_id }`, `extension.save { project_id, extension_id?, kind, name, config, enabled }` (name `[A-Za-z0-9_-]`, 1 to 64), `extension.delete { extension_id }`.
- **AC-4**: At launch, the enabled extensions become the generic agent options `mcp_servers` (Claude's `mcpServers` shape, secrets resolved) and `plugins`; Claude Code writes them to `mcp.json` (`--mcp-config`) and the settings file's `enabledPlugins`; Codex to `-c mcp_servers.<name>.…`; Gemini CLI to its settings file's `mcpServers`; OpenCode to its `mcp` config. The generic adapter ignores them.
- **AC-5**: Project settings has an Extensions section listing each extension with an on and off switch, add and edit (a JSON editor), delete, and which agents support its kind.

## Build plan

1. Migration 12, store methods, `extension.*`. (AC-1 to AC-3)
2. Launch: resolve and add to options; each adapter maps them. (AC-4)
3. Extensions section. (AC-5)
