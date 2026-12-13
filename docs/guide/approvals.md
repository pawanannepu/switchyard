# Answer requests and questions

Agents ask before they act. **Needs you** collects every request from every project in one list, so you can clear it in one go. This page shows how to answer, and how to choose what an agent may do without asking.

![The Needs you list with a command that waits for approval, the reason the agent gave, and what led up to it](images/needs-you.webp)

## Answer a request

1. Press <kbd>g</kbd> then <kbd>i</kbd> to open **Needs you**.
2. Select a request. You see the full command or diff, why the agent asks, and what it did just before.
3. Press <kbd>a</kbd> to approve or <kbd>d</kbd> to deny.

To tell the agent something with your answer, press <kbd>m</kbd> first. A denial with a reason usually gets you a better second attempt.

These keys work in the list:

| Key | Action |
|---|---|
| <kbd>j</kbd> and <kbd>k</kbd> | Move down and up |
| <kbd>a</kbd> | Approve, or send the answer you chose |
| <kbd>⇧</kbd><kbd>A</kbd> | Always allow, if the agent offers it |
| <kbd>d</kbd> | Deny |
| <kbd>m</kbd> | Add a message to your answer |
| <kbd>Return</kbd> | Open the workspace |

## Use "Always allow" with care

Some agents offer **Always allow**. Under the buttons, switchyard shows exactly what it covers, such as `npm test`. Read that line before you press <kbd>⇧</kbd><kbd>A</kbd>: the agent doesn't ask again for anything it matches.

## Choose how freely agents act

Each project has a default, and you can change it for one task in **New task**.

1. In the sidebar, open the project's menu and choose **Project settings**.
2. Under **Permissions**, choose a **Default permission mode**:

| Mode | What the agent does without asking |
|---|---|
| **Ask for each action** | Reads files. It asks before it edits or runs anything that needs permission. |
| **Accept file edits, ask for the rest** | Edits files in its worktree. |
| **Plan only, change nothing** | Reads and writes a plan. |
| **Never ask (use with care)** | Everything. The [sandbox](sandbox.md) still limits where it can write. |

The agent's own CLI decides which actions need permission, so the details differ a little between agents.

## Answer in the terminal instead

If you prefer the agent's own prompts, set **Where to answer** to **In the agent's own terminal**. The workspace still moves to **Needs you** when the agent asks.

## Look up an old answer

In **Needs you**, click **Answered**. The list shows what was asked, what you decided and when.

## What's next

- [What the sandbox allows](sandbox.md)
- [Review and merge](review.md)
