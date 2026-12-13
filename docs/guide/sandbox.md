# The sandbox

switchyard runs agents in a sandbox from your operating system, which limits where they can write. This page says what it allows, what it doesn't cover, and how to change it.

## What an agent can write to

An agent can create, change or delete files only in these places:

- Its own worktree.
- The repository's git data, so it can commit.
- Temporary folders and system caches.
- The config and cache folders that agents and package managers use in your home folder, such as `~/.claude`, `~/.codex`, `~/.config`, `~/.cache` and `~/.npm`.
- `~/.switchyard/worktrees`, which holds all of switchyard's worktrees.
- Folders you add yourself.

Everything else is read-only to the agent, including your own checkout. An attempt to write there fails with a permission error, whatever you approved.

## What it doesn't cover

> [!IMPORTANT]
> The sandbox limits writing. It doesn't limit reading or the network. An agent can read files that your user account can read, and can connect to the internet.

Each agent works in its own worktree, but the sandbox doesn't stop it from writing to another task's worktree. For anything sensitive, keep the permission mode on **Ask for each action**, and read each request before you approve it.

## Let an agent write somewhere else

Some tools write outside the worktree, for example to a shared build cache. To allow a folder:

1. Open **Project settings > Sandbox**.
2. Under **Extra writable folders**, enter one absolute path per line.

The change applies to agents you start from then on.

## Turn it off

In **Project settings > Sandbox**, clear **Run agents in the sandbox**. Agents in this project can then write wherever you can. The workspace header says **Not sandboxed**.

## How it works on each system

### macOS

switchyard uses `sandbox-exec`, which is part of macOS. There's nothing to install.

### Linux

switchyard uses `bubblewrap`. To install it on Debian or Ubuntu, run `sudo apt install bubblewrap`. If it's missing or can't start, agents run without a sandbox, and the workspace header says **Not sandboxed**.

### Codex

Codex has a sandbox of its own, and two of them can't be nested. switchyard leaves that one in charge.
