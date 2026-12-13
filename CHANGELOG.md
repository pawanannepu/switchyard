# Changelog

Every release's notes. `pnpm release <version>` refuses a version without a section here.

## 0.1.0

First release for early users.

- Run Claude Code, Codex, Gemini CLI, OpenCode or any command line agent, each in its own git worktree. New task lists the models each agent can use right now.
- A board with a column each for what needs you, what is working and what waits for your turn. Every open workspace is in the sidebar, and the menu bar and command palette reach every action.
- **Needs you** collects requests, questions, errors and failures from every agent. Each shows the full command or diff, why the agent asks, what led up to it, and what "always allow" would cover. Short requests can be answered on the board.
- Live terminals that show exactly what the agent drew, keep the last screen of an agent that ended, and search with ⌘F.
- Line level review: reject hunks or lines, edit in place, comment back to the agent.
- Merge, or open a pull request and follow its CI. A merge that can't succeed changes nothing and leaves the agent running, so you can ask it to resolve the conflict.
- Compare several agents on one task and merge the winner.
- A sandbox that keeps each agent's writes in its worktree, setup and run scripts, environment variables, and secrets in the Keychain.
- Pause an agent without ending it, message one that ended to start it again in the same session, and resume after a restart.
- **Usage** counts every token from the agents' own records, shows how much came from a cache, and tells working time from waiting.
- Task history, prompt templates, MCP servers, a limit on how many agents run at once, and signed automatic updates.

On macOS this release isn't signed with an Apple Developer ID, so macOS blocks the first launch. The [README](https://github.com/pawanannepu/switchyard#install) shows how to open it. The Linux packages are new and less tested than macOS.
