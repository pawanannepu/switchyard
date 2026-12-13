# Changelog

Every release's notes. `pnpm release <version>` refuses a version without a section here.

## Unreleased

- A new interface: a board with a column each for what needs you, what is working and what waits for your turn, every open workspace in the sidebar, and a complete menu bar. The window comes back where it was.
- A status says what an agent really waits for: your approval, your answer, help with an error, or simply your next message. Every count in the app agrees.
- **Needs you** collects requests, questions, errors and failures from every agent. Each shows the full command or diff, why the agent asks, what led up to it, and what "always allow" would cover. Short requests can be answered on the board.
- A terminal opens at once and shows exactly what the agent drew, an agent that ended keeps its last screen, and ⌘F searches it.
- Gemini CLI's trust question, questions and plans are answered in switchyard like any other request, and an interrupted or refused turn no longer looks as if it still runs.
- A key that is no longer valid shows as an error at the first refusal, not after the last retry.
- A merge that can't succeed changes nothing and leaves the agent running. Ask the agent to resolve a conflict right there.
- **Usage** counts every token from the agents' own records, for Claude Code, Codex, Gemini CLI and OpenCode, shows how much came from a cache, and tells working time from waiting. A resumed session's cost no longer counts again with every run.
- Pausing an agent no longer ends it, and a message to an agent that ended starts it again in the same session.
- New task lists the models each agent can use right now.

## 0.1.0

First release for early users.

- Run Claude Code, Codex, Gemini CLI, OpenCode or any command line agent, each in its own git worktree.
- A board of every workspace with live status, a terminals view, and attention notifications.
- Line level review: reject hunks or lines, edit in place, comment back to the agent.
- Compare several agents on one task and merge the winner.
- Approvals inbox, worktree sandbox, setup and run scripts, environment variables and Keychain secrets.
- Crash safe resume, usage and time tracking, pull requests and CI status, prompt templates, MCP servers.
