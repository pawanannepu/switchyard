# switchyard user guide

switchyard runs AI coding agents side by side. Each task gets its own git worktree (a separate checkout on its own branch), so agents never write to your main checkout and never step on each other. You watch them live, answer their questions, review their changes, and merge what you like.

## Install and first run

1. Install switchyard (see the [README](../README.md)). You need git 2.38 or newer, and at least one agent CLI installed and signed in: Claude Code, Codex, Gemini CLI or OpenCode, or any command line agent you describe yourself.
2. On first launch the Welcome flow checks your Mac (git, your shell's environment, the sandbox), lists every agent as installed, signed in or missing with a hint to fix it, then helps you add a first project and start a first task. Every step can be skipped.
3. Allow notifications when macOS asks, so you hear when an agent needs you.

switchyard never reads an agent's login tokens. It asks each CLI whether it's installed and signed in.

## Quickstart

1. **Add a project**: click **+** next to Projects in the sidebar (or ⌘⇧O) and choose a folder inside a git repository.
2. **Start a task**: ⌘N, describe the change, pick an agent (and optionally a model), and start. switchyard creates a worktree under `~/.switchyard/worktrees/` on a new `switchyard/…` branch, runs any setup scripts, and starts the agent there.
3. **Watch it**: the workspace's Terminal tab is the agent's live terminal; you can type into it.
4. **Review**: the Changes tab shows every change against the base.
5. **Finish**: Merge (into the project's base branch), open a pull request, or Discard.

## Projects

A project is one local git repository. Its settings (sidebar, a project's menu, Project settings) hold the branch prefix, notifications, the sandbox, permission mode, scripts, environment variables, MCP servers, templates, agent control and the concurrency limit. Archiving a project hides it; its history stays.

## The board

The board shows every open workspace, grouped by what it needs: **Needs you**, **Working**, **Ready to review**, and (when shown) **Closed**. Each card has the status, title, branch, agent and project, plus an attention dot, a CI mark and a queue position when they apply.

- Arrow keys or `h j k l` move between cards; Enter opens one; ⌘1 to ⌘9 open the first nine.
- The **Terminals** view puts the live terminals of running agents side by side.
- ⌘⇧] and ⌘⇧[ go to the next and previous workspace from anywhere.

## A workspace

The header shows the status, title, agent, branch and project, with **Merge**, Open in editor (⌘O), Open terminal (⌘⇧T), Pause, Resume, Restart, and a menu with Stop and Discard. The tabs:

- **Terminal**: the agent's live terminal, or an ended run's saved output. Earlier runs (follow ups, resumes, setup) are in the run picker.
- **Changes**: every change against the base: committed, uncommitted and new files. Per hunk: **Accept** marks it reviewed, **Reject** undoes it in the worktree (or only the lines you tick), **Comment** leaves a note, **Edit** changes the lines in place. Send your comments to the agent as one message. Keys: `j` `k` hunks, `[` `]` files, `a` accept, `r` reject, `c` comment, `e` edit.
- **Activity**: the conversation, commands the agent ran, files it changed, status changes and approvals.
- **Scripts**: start and stop run scripts and watch their output.
- **Pull request**: commit, draft a title and description with the agent, push (always asked first), open the pull request, and follow its CI checks. A failing check opens its log, and **Ask the agent to fix** sends the log back as a follow up.
- **Usage**: time, tokens and cost for this workspace.

Type into **Message the agent** (⌘↩ to send) to follow up. If the agent's run ended, switchyard starts a new run that resumes its session.

**Merging** commits anything uncommitted in the worktree, then merges the branch into the base branch (a merge commit, or squashed), removes the worktree and, unless you untick it, deletes the branch. A merge that would conflict changes nothing; ask the agent to rebase. If the base branch is checked out with uncommitted changes, switchyard refuses rather than risk them.

## Comparing agents

In New task, **Add another agent** adds more agent and model slots (up to 8). The task opens the **Compare** screen: one column per agent with status, time, files and lines changed and the agent's last message. **Pick as winner** merges that workspace and, after you confirm, discards the others.

## Approvals

When an agent asks permission to run a command, edit a file, fetch a URL or use an MCP tool, the request lands in the **Approvals** inbox (`g i`) and as a banner on its workspace. `j` and `k` move, `a` approves, `d` denies, `m` adds a message. Your answer goes back through the agent's own CLI. Each project picks a default permission mode (ask for each action, accept edits, plan only, or never ask) and whether approvals come to the inbox or stay in the agent's terminal.

## Notifications

You get a notification when an agent waits for input, asks permission, finishes or fails, even with the window closed. Activating switchyard right after opens that workspace. Mute a project from its menu, or choose which kinds you get in Settings.

## The sandbox

On macOS, agents run in a sandbox that lets them write only to their worktree, the repository's git data, temporary folders and their own config folders; your main checkout and the rest of your disk are read only to them. Add folders a tool needs under Project settings, Sandbox. On Linux the same policy uses bubblewrap when it's installed. Codex uses its own sandbox.

## Setup and run scripts

In Project settings, **Scripts**: setup commands run in every new worktree before the agent starts (a failure stops the task and its output stays readable); run scripts start from a workspace's Scripts tab. Your team can commit scripts in `.switchyard/config.json`:

```json
{ "setup": ["pnpm install"], "scripts": [{ "name": "dev", "command": "pnpm dev" }] }
```

Every run gets `SWITCHYARD_WORKSPACE_ID`, `SWITCHYARD_BRANCH`, `SWITCHYARD_ROOT_PATH` and `SWITCHYARD_PORT` (a stable port per workspace).

## Environment variables and secrets

Project settings, **Environment**: variables for scripts, agents or both. Tick **Secret** to keep a value in your Keychain only; switchyard never shows it again and keeps it out of its logs and diagnostics.

## Templates

Project settings, **Templates**: saved prompts with variables like `{{file}}` or `{{file:src/main.rs}}`. Start one from the command palette ("Start from template"), fill in the variables, then pick one agent or several.

## MCP servers and plugins

Project settings, **MCP servers and plugins**: configure each once and switch it on or off. Each agent that supports them gets them through its own config. Reference secrets as `{ "secret": "NAME" }`.

## Agents managing workspaces

Turn on **Let agents manage workspaces** in a project, and its agents get switchyard's own MCP server: they can start another workspace with a task, check on it, message it and discard it. Agent created tasks follow the same limits, sandbox and approvals; merging stays with you.

## Custom agents

The **Agents** screen lists every agent with its detection, and lets you add any command line agent with a JSON config. See [docs/agents](agents/README.md).

## History

**History** (`g h`) searches every task, its prompt and what the agents said, archived ones included. Open, archive, restore or permanently delete a task from there.

## Limits and the queue

Settings has a global limit on agents running at once, and each project can have its own. Tasks over a limit wait as **Queued** with their place in line and start when a slot frees.

## Usage

**Usage** (`g u`) totals time, tokens and cost per project, task or agent for a period. Tokens and cost appear only when the agent's CLI reports them; otherwise they're shown as unknown, never estimated.

## Resume after a restart

Agents keep running when you close or quit the window. If the engine itself restarts, interrupted workspaces show **Interrupted**: **Resume** continues the agent's own session, **Restart** starts it fresh, and **Resume all** on the board does every one.

## Updates

switchyard checks for updates every six hours (switch it off in Settings). Each update's signature is verified before it's installed, the previous version is kept until the new one starts, and restarting never stops your agents.

## Keyboard

Press `?` for every shortcut, and ⌘K for the command palette, which reaches every action.

| Keys | Action |
|---|---|
| ⌘K | Command palette |
| ⌘N | New task |
| ⌘⇧O | Add project |
| `g b`, `g i`, `g h`, `g u`, `g a` | Board, Approvals, History, Usage, Agents |
| ⌘, | Settings |
| ⌘⇧] / ⌘⇧[ | Next / previous workspace |
| ⌘1, ⌘2 | Terminal, Changes (in a workspace) |
| ⌘⇧M | Merge |
| ⌘. | Stop the agent |

## Privacy

Everything stays on your machine: the engine listens only on a private local socket, there's no account and no telemetry. Diagnostics (Help, Export diagnostics) are saved only where you choose, after you've seen what's in them.
