# Limits, pausing and resuming

Keep agents from using up your computer or your subscription, pause one without losing its place, and see what each one used.

## Limit how many agents run at once

1. Open **Settings > Limits**.
2. Enter a number in **Agents running at once**. An empty field means no limit.

Tasks over the limit show **Queued** with their place in line, and start by themselves when an agent finishes. You can set a separate limit for one project under **Project settings > Limits**.

## Pause, interrupt or stop an agent

Open the workspace's menu, and choose one:

| Action | What happens | How to continue |
|---|---|---|
| **Interrupt** (<kbd>⌘</kbd><kbd>.</kbd>) | The agent stops what it's doing now. The session stays open. | Send a message. |
| **Pause** | The agent's program freezes where it is. | Choose **Continue**. |
| **Stop agent** | The agent's program ends. The worktree stays. | Choose **Resume**, or send a message. |

## Resume after a restart

Closing the window or quitting the app doesn't stop your agents. Restarting your computer does. Their workspaces then show **Interrupted**:

- **Resume** continues the agent's own session, with everything it remembers.
- **Restart** starts the agent again without the earlier session.
- **Resume all**, on the board, resumes every one.

The files in the worktree are safe in either case.

## See time, tokens and cost

Press <kbd>g</kbd> then <kbd>u</kbd> to open **Usage**. It adds up runs, working time, tokens and cost for a period, by project, task or agent.

- **Working time** leaves out the time an agent waited for you.
- **Tokens** come from each agent's own record. Most input is usually read from a cache, which costs far less, so the share is shown below the total.
- **Cost** is what the agent reports. Claude Code and OpenCode report it at API prices, even if you pay with a subscription. Codex and Gemini CLI don't report a cost.

switchyard shows what an agent doesn't report as unknown. It never estimates.

## Find old work

Press <kbd>g</kbd> then <kbd>h</kbd> to open **History**. You can search every task, its prompt and what the agent said. From there you can open, archive or delete a task.

## What's next

- [Follow your agents](board.md)
- [Files and folders](configuration.md#files-and-folders)
