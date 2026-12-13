# switchyard

Run and manage many AI coding agents at once. Hand out tasks in parallel, each in its own git worktree, then review, compare and merge the results in one place.

switchyard drives the agents you already use, as they're installed and signed in on your machine, and never touches their login tokens:

- Claude Code
- Codex
- Gemini CLI
- OpenCode
- any command line agent, through a small JSON config ([docs/agents](docs/agents/README.md))

## Install

Download the latest macOS release (Apple silicon and Intel, macOS 13 or newer) from the releases page, open the DMG and drag switchyard to Applications. Linux packages (`.deb`, AppImage) are on the same page. Windows is in progress.

You need git 2.38 or newer and at least one agent CLI installed and signed in. The first launch checks both and walks you through a first task.

## Quickstart

1. Open switchyard and add a git repository as a project.
2. Press ⌘N, describe a task, pick an agent, and start it.
3. Watch it work in the workspace terminal; answer what it asks on the board or under Needs you.
4. Review the Changes tab: reject a hunk, edit a line, or comment back to the agent.
5. Merge into your base branch, or open a pull request.

## Learn more

- [User guide](docs/user-guide.md): every feature, keyboard shortcuts, privacy.
- [Contributing](docs/contributing.md): architecture, writing an adapter, tests, releases.
- [Changelog](CHANGELOG.md)

Everything runs locally. switchyard has no account, no telemetry and no server.
