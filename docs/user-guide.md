# switchyard user guide

switchyard runs AI coding agents side by side. Each task gets its own git worktree (a separate checkout on its own branch), so agents never write to your main checkout and never step on each other. You watch them live, answer their questions, review their changes, and merge what you like.

## Install and first run

1. Install switchyard (see the [README](../README.md#install), which also shows how to get past the macOS warning on the first launch). You need git 2.38 or newer, and at least one agent CLI installed and signed in: Claude Code, Codex, Gemini CLI or OpenCode, or any command line agent you describe yourself.
2. On first launch a short setup checks your Mac (git, your shell's environment, the sandbox), lists every agent as installed, signed in or missing with a hint to fix it, then helps you add a first project and start a first task. Every step can be skipped.
3. Allow notifications when macOS asks, so you hear when an agent needs you.

switchyard never reads an agent's login tokens. It asks each CLI whether it's installed and signed in.

## Quickstart

1. **Add a project**: click **+** next to Projects in the sidebar (or ⇧⌘O) and choose a folder. A folder that isn't a git repository yet can become one right there.
2. **Start a task**: ⌘N, describe the change, pick an agent (and optionally a model and how freely it may act), and start. switchyard creates a worktree under `~/.switchyard/worktrees/` on a new `switchyard/…` branch, runs any setup scripts, and starts the agent there.
3. **Watch it**: the board says what each agent does in one line. Open one to see its live terminal; you can type into it.
4. **Answer it**: when an agent asks something, its card moves to **Needs you**. Answer there, in the **Needs you** list, or in its workspace.
5. **Review**: the Changes tab shows every change against the base.
6. **Finish**: Merge (into the project's base branch), open a pull request, or Discard.

## Projects

A project is one local git repository. Its settings (sidebar, a project's menu, Project settings) hold the branch prefix, notifications, the sandbox, permission mode, scripts, environment variables, MCP servers, templates, agent control and the concurrency limit. Archiving a project hides it; its history stays.

## The board

The board has a column for each thing a workspace can want from you:

- **Needs you**: the agent can't go on without you. Whoever waits longest is on top.
- **Working**: agents that work, start, wait in the queue or are paused.
- **Your turn**: the agent finished what you asked. Read it, then reply, review or merge.
- **Closed**: merged and discarded ones, when you turn on **Show merged and discarded** in the view options.

A card says what the agent does right now, since when, how far it is through its own task list, and what it changed. When a card shows a whole request, such as a short command, you can approve or deny it right there. Longer ones have a **Review** button.

| Sign | Means |
|---|---|
| Needs approval | It wants to do something and asks first |
| Has a question | It asks you to choose or to answer |
| Agent error | The turn ended on an error, or only you can fix what is wrong, such as a key that is no longer valid |
| Your turn | It finished its turn and waits for your next message |
| Finished, Failed, Stopped | Its program ended: as it should, with an error, or because you stopped it |
| Interrupted | The engine restarted while it worked. Resume goes on where it was |

- Arrow keys or `h j k l` move between cards; Enter opens one; ⌘1 to ⌘9 open the first nine.
- **Terminals** (⇧⌘V) puts the live terminals of running agents side by side.
- ⇧⌘] and ⇧⌘[ go to the next and previous workspace from anywhere.

The sidebar lists every open workspace under its project on every screen. The number beside a project is how many of its workspaces need you; a blue dot means news you haven't seen. ⌃⌘S hides the sidebar.

## A workspace

On top are the task, its status, what the agent does now, **Merge**, and a menu with Open in editor (⌘O), Open in terminal app (⇧⌘T), Interrupt (⌘.), Pause, Stop, Resume, Restart, Copy branch name, Copy folder path and Discard. The tabs (⌘1 to ⌘6):

- **Terminal**: the agent's live terminal, or the last screen of one that ended. ⌘F searches it, and web addresses open in your browser. Earlier runs (follow ups, resumes, setup) are in the run picker.
- **Changes**: every change against the base: committed, uncommitted and new files. Per hunk: **Accept** marks it reviewed, **Reject** undoes it in the worktree (or only the lines you tick), **Comment** leaves a note, **Edit** changes the lines in place. Send your comments to the agent as one message. Keys: `j` `k` hunks, `[` `]` files, `a` accept, `r` reject, `c` comment, `e` edit.
- **Activity**: what happened, in order: what you and the agent said, the commands it ran and how they ended, the files it changed, what it asked and what you answered. Show only messages, commands, files or requests when the list is long.
- **Scripts**: start and stop run scripts and watch their output.
- **Pull request**: commit, draft a title and description with the agent, push (always asked first), open the pull request, and follow its CI checks. A failing check opens its log, and **Ask the agent to fix** sends the log back as a follow up.
- **Usage**: time, tokens and cost for this workspace.

The bar at the bottom is where you answer. While the agent asks something, it shows the request. Otherwise it's a message box (⌘L): Enter sends, ⇧Enter makes a new line. An agent that works reads your message when it's done with what it's doing. One that ended starts again in the same session with your message.

**Merging** commits anything uncommitted in the worktree, then merges the branch into the base branch (a merge commit, or squashed), removes the worktree and, unless you untick it, deletes the branch. A merge that would conflict changes nothing and leaves the agent running: switchyard lists the files, and **Ask … to resolve it** hands the conflict to the agent. Uncommitted changes in your own checkout of the base branch stay as they are; only when they touch the same lines does switchyard refuse and name the files. **Merge** is off while there is nothing to merge.

## Comparing agents

In New task, **Add another agent** adds more agent and model slots (up to 8). The task opens the **Compare** screen: one column per agent with status, time, files and lines changed and the agent's last message. **Pick as winner** merges that workspace and, after you confirm, discards the others.

## Needs you

**Needs you** (`g i`) lists everything that waits for you, from every project: permission to run a command, edit a file, fetch a URL, use an MCP tool or a folder outside the workspace, questions, plans, errors, and agents that failed or were interrupted.

Select one to see all of it: the full command or the diff, why the agent asks, what it did just before, and what **Always allow** would cover. Then:

| Keys | Action |
|---|---|
| `j` `k` | Move through the list |
| `a` | Approve, or send the answer you chose |
| `A` | Always allow, where the agent offers it |
| `d` | Deny |
| `m` | Add a message that goes with your answer |
| Enter | Open the workspace |

Your answer goes back through the agent's own CLI, and an answer you give in the agent's terminal counts here too. **Answered** lists what was decided, when and where.

Each project picks how freely its agents may act (ask for each action, accept file edits, plan only, or never ask) and whether requests come here or stay in the agent's terminal. You can choose something else for one task in New task.

## Notifications

You get a notification when an agent asks for permission, has a question, is done, fails or hits an error, even with the window closed. It says what is asked or what went wrong. Activating switchyard right after opens that workspace. Mute a project from its menu in the sidebar, or choose which kinds you get in Settings.

The menu bar item shows how many workspaces need you.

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

The **Agents** screen lists every agent with its detection, and lets you add any command line agent with a JSON config. See [docs/agents](agents/README.md). Installed a new agent, or changed your `PATH`? **Check again** reads your shell's environment again and looks for every agent.

## History

**History** (`g h`) searches every task, its prompt and what the agents said, archived ones included, in one project or all of them. Each task says what became of it. Open, archive, restore or permanently delete a task from there.

## Limits and the queue

Settings has a global limit on agents running at once, and each project can have its own. Tasks over a limit wait as **Queued** with their place in line and start when a slot frees.

## Usage

**Usage** (`g u`) totals runs, working time, tokens and cost per project, task or agent for a period. Working time leaves out the time an agent waited for you. Input counts everything the model read; the line below it says how much came from a cache, which costs far less. Tokens come from each agent's own record of its session. Cost is what Claude Code and OpenCode report, at API prices, also when a subscription pays for it; Codex and Gemini CLI report none. What an agent doesn't report is shown as unknown, never estimated.

## Resume after a restart

Agents keep running when you close or quit the window. If the engine itself restarts, interrupted workspaces show **Interrupted** and sit under Needs you: **Resume** continues the agent's own session, **Restart** starts it fresh, and **Resume all** on the board does every one.

## Updates

switchyard checks for updates every six hours (switch it off in Settings). Each update's signature is verified before it's installed, and restarting never stops your agents. On macOS the previous version is kept until the new one starts, and comes back by itself if the new one can't.

If you keep secrets in switchyard, macOS may ask after an update whether the new version may use them in your Keychain. Choose **Always Allow**.

## Keyboard

Press `?` for every shortcut, and ⌘K for the command palette, which finds any workspace and reaches every action. The menu bar lists them too.

| Keys | Action |
|---|---|
| ⌘K | Command palette |
| ⌘N | New task |
| ⇧⌘O | Add project |
| `g b`, `g i`, `g h`, `g u`, `g a` | Board, Needs you, History, Usage, Agents |
| ⌘, | Settings |
| ⌃⌘S, ⌘0 | Show or hide the sidebar, go to the sidebar |
| ⇧⌘] / ⇧⌘[ | Next / previous workspace |
| ⇧⌘V | Cards or terminals (on the board) |
| ⌘1 to ⌘6 | The tabs of a workspace |
| ⌘J, ⌘L | Type in the terminal, write to the agent |
| ⌘. | Interrupt the agent |
| ⌘F | Find in the terminal |
| ⌘O, ⇧⌘T | Open in your editor, in your terminal app |
| ⇧⌘M | Merge |

## Privacy

Everything stays on your machine: the engine listens only on a private local socket, there's no account and no telemetry. Diagnostics (Help, Export diagnostics) are saved only where you choose, after you've seen what's in them.
