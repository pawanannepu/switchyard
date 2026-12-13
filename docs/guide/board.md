# Follow your agents

The board shows what every agent is doing, and puts the ones that wait for you first. This page covers the board, the sidebar and the view inside a workspace.

![The board with three columns: Needs you, Working and Your turn. Each card names a task, what the agent is doing and how many lines it changed](images/board.webp)

## Read the board

Each column answers one question: what does this agent want from you?

| Column | What's in it |
|---|---|
| **Needs you** | The agent can't continue without you. The one that has waited longest is on top. |
| **Working** | The agent is working, starting, paused or waiting in the queue. |
| **Your turn** | The agent finished what you asked. Read it, then reply, review or merge. |
| **Closed** | Merged and discarded work. To show it, turn on **Show merged and discarded** in the view options. |

A card says what the agent is doing now, for how long, how far it is through its own list of steps, and how many lines it changed. You can answer short requests on the card.

## Understand the statuses

| Status | What it means |
|---|---|
| **Needs approval** | The agent wants to do something, and asks first. |
| **Has a question** | The agent asks you to choose or to explain. |
| **Agent error** | The turn ended with an error, or there's a problem only you can fix, such as an expired key. |
| **Your turn** | The agent finished its turn and waits for your next message. |
| **Finished**, **Failed**, **Stopped** | The agent's program ended: normally, with an error, or because you stopped it. |
| **Interrupted** | The engine restarted while the agent was working. **Resume** continues the session. |

## Watch several terminals at once

Press <kbd>⇧</kbd><kbd>⌘</kbd><kbd>V</kbd> to switch the board from cards to live terminals, side by side. Press it again to go back.

## Work inside a workspace

Click a card to open its workspace. These tabs show its work, and <kbd>⌘</kbd><kbd>1</kbd> to <kbd>⌘</kbd><kbd>6</kbd> open them:

- **Terminal** is the agent's own terminal, live. Press <kbd>⌘</kbd><kbd>J</kbd> to type in it and <kbd>⌘</kbd><kbd>F</kbd> to search it.
- **Changes** is every change against the base branch. See [Review and merge](review.md).
- **Activity** lists what you and the agent said, the commands it ran, the files it changed and what you approved.
- **Scripts** starts your project's run scripts, such as a dev server.
- **Pull request** commits, pushes and follows CI. See [Open a pull request](pull-requests.md).
- **Usage** shows time, tokens and cost for this workspace.

## Send the agent a message

Press <kbd>⌘</kbd><kbd>L</kbd>, type your message, and press <kbd>Return</kbd>. For a new line, press <kbd>⇧</kbd><kbd>Return</kbd>.

- If the agent is working, it reads your message when it's done with what it's doing. To make it stop now, press <kbd>⌘</kbd><kbd>.</kbd>.
- If the agent's program has ended, your message starts it again in the same session.

## Get notified

switchyard sends a notification when an agent asks for permission, has a question, finishes or fails, even when the window is closed. The menu bar item shows how many workspaces need you.

To choose which notifications you get, open **Settings > Notifications**. To silence one project, open its menu in the sidebar and choose **Mute notifications**.

## What's next

- [Answer requests and questions](approvals.md)
- [Every keyboard shortcut](shortcuts.md)
