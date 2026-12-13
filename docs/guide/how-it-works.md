# How switchyard works

This page explains what happens between the moment you start a task and the moment you merge it. Read it if you want to know where your code is and what an agent can reach.

## Tasks and workspaces

A **project** is one git repository on your computer. A **task** is something you want done in it. When you start a task, switchyard creates a **workspace** for each agent that works on it.

A workspace has three parts:

- A git worktree: a separate folder with its own checkout of your code.
- A branch, such as `switchyard/limit-requests-per-client-7548`.
- An agent, running in its own terminal inside that folder.

Because each agent has its own folder and branch, five agents can edit the same file at the same time. Your own checkout doesn't change until you merge.

Worktrees share one git history, so creating one takes seconds, not a full clone. They're in `~/.switchyard/worktrees/`. A worktree holds only the files that git tracks. Files that git ignores, such as `node_modules` or `.env`, aren't there, so use a [setup script](project-setup.md#run-setup-commands-in-every-workspace) to create them.

## The life of a workspace

1. **Prepared.** switchyard creates the worktree from the branch you chose, then runs the project's setup commands.
2. **Working.** The agent reads, edits and runs commands. You watch its terminal live, and can type into it.
3. **Needs you.** The agent stops and asks. It continues when you answer.
4. **Your turn.** The agent is done with what you asked. You reply, review or merge.
5. **Merged or discarded.** switchyard stops the agent and removes the worktree. The conversation and the commands stay in **History**.

If there's a limit on how many agents run at once, a new workspace waits as **Queued** before it starts. See [Limits, pausing and resuming](limits.md).

## Two processes

switchyard is two programs:

- **The engine** (`switchyardd`) runs your agents, calls git and keeps the history in a local database.
- **The app** is the window. It shows what the engine does, and sends it your decisions.

You can close the window, quit the app or install an update while agents work, because they run in the engine. When you open the app again, it picks up where the agents are now. If no agent runs and no window is open for five minutes, the engine exits.

The two talk over a socket on your computer that only your user account can open. Nothing listens on the network.

## Your agents, unchanged

switchyard doesn't contain an AI model, and doesn't call one. It starts the agent CLI you installed, in a terminal, signed in as you are. What an agent sends to its provider, and what that costs, is between the agent and your account.

switchyard learns what an agent is doing from the agent's own hooks: it's working, it wants permission, it's done. Your answer goes back the same way. You can also answer in the agent's terminal, and switchyard notices.

## What's next

- [Follow your agents on the board](board.md)
- [What the sandbox allows](sandbox.md)
