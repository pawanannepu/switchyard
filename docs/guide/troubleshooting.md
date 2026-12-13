# Troubleshooting

Find the message or the symptom you see, and follow the steps under it.

## macOS says it can't verify switchyard

The app isn't signed with an Apple Developer ID, so macOS blocks the first launch. Open **System Settings > Privacy & Security**, and next to the message about switchyard, click **Open Anyway**. For every step, see [Install on macOS](install.md#install-on-macos).

If there's no **Open Anyway** button, try to open switchyard once more, then look again. macOS shows the button only after a blocked launch.

## switchyard doesn't find my agent

1. In a new terminal window, run the agent's version command, such as `claude --version`. If that fails, the agent isn't installed or isn't on your `PATH`.
2. If it works, go to **Agents** in switchyard and click **Check again**.

switchyard reads `PATH` from your login shell. If your shell takes too long to start, it searches only the usual folders. The welcome window says so under **Shell environment**. Look for slow commands in your shell's startup files, then check again.

## A task fails before the agent starts

A setup command failed. Open the workspace to read its output, then run the same command in the worktree: press <kbd>⇧</kbd><kbd>⌘</kbd><kbd>T</kbd> to open a terminal there. A common cause is a file that git ignores, such as `.env`, which isn't in a new worktree. See [Set up a project](project-setup.md#run-setup-commands-in-every-workspace).

## An agent can't write a file

If the error is `Operation not permitted` or `Read-only file system`, the sandbox stopped it. Add the folder under [Extra writable folders](sandbox.md#let-an-agent-write-somewhere-else).

## The merge is refused

- **Files conflict.** Click the button that asks your agent to resolve it. See [Resolve a conflict](review.md#resolve-a-conflict).
- **Your own changes are in the way.** Your checkout has uncommitted edits to the same lines. Commit or stash them, then click **Merge again**.
- **Merge is off.** The agent hasn't changed any files.

## Workspaces show "Interrupted"

The engine stopped while agents were working, usually because the computer restarted. Click **Resume all** on the board. See [Resume after a restart](limits.md#resume-after-a-restart).

## macOS asks about the Keychain after an update

The updated app needs your permission to read the secrets that the earlier version saved. Click **Always Allow**.

## Still stuck?

[Open an issue](https://github.com/pawanannepu/switchyard/issues) and describe what you did and what happened. [Exported diagnostics](privacy.md#share-a-problem) help.
