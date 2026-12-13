# Supported agents

switchyard drives four agents out of the box, and any other command-line agent with a small config file. This page lists what each one supports.

## Built-in agents

| | Claude Code | Codex | Gemini CLI | OpenCode |
|---|---|---|---|---|
| Command | `claude` | `codex` | `gemini` | `opencode` |
| Live status | Yes | Yes | Yes | Yes |
| Approvals in **Needs you** | Yes | Yes | Yes | Yes |
| Resume a session | Yes | Yes | Yes | Yes |
| MCP servers | Yes | Programs only | Yes | Yes |
| Plugins | Yes | No | No | No |
| Reports cost | Yes | No | No | Yes |
| Sandbox | switchyard's | Its own | switchyard's | switchyard's |

## How switchyard finds them

switchyard reads the `PATH` from your login shell and runs each agent's version command. If you install an agent while the app is open, go to **Agents** and click **Check again**.

The list shows **Signed in** or **Not signed in** for Codex, whose CLI can answer that. For the others it shows **Installed**. If one isn't signed in, it tells you in its terminal when you start a task.

switchyard never reads an agent's login tokens.

## Choose a model

**New task** lists the models that your account can use, as the agent's own CLI reports them. **Default model** uses whatever the agent is set to. You can also type a name that isn't on the list, and switchyard passes it on as you typed it.

## Add another agent

You can run any agent that works in a terminal:

1. Go to **Agents** and click **Add custom agent**.
2. Change the template to match your agent's command.
3. Click **Save agent**.

Custom agents run in the same worktrees and the same sandbox. switchyard reads their status from text on their screen, so it's less precise than for a built-in agent. See [Custom agent configs](../agents/README.md) for every field.
