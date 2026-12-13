# Compare several agents

Give the same task to two or more agents, read the results side by side, and merge the one you like. It helps when a task has more than one good answer, or when you want to find out which model suits your code.

## Start a comparison

1. Press <kbd>⌘</kbd><kbd>N</kbd> and describe the task.
2. Choose the first agent and its model.
3. Click **Add another agent**, and choose the second. You can add up to eight.
4. Click **Start 2 agents**.

Each agent works in its own workspace, so they don't see each other's work. You can use the same agent twice with different models.

## Pick the winner

When they're done, click **Compare** in either workspace.

![The Compare screen: two agents side by side, each with its time, files, lines and a summary of what it did](images/compare.webp)

1. Read each agent's summary, and compare the time, the files and the lines changed.
2. Click **Review changes** to read a diff.
3. Click **Pick as winner** on the one you want, and confirm.

switchyard merges the winner into the base branch. It stops the other agents, and removes their worktrees and branches.

> [!TIP]
> Every agent in a comparison uses tokens from your account. Two agents cost about twice as much as one.

## What's next

- [See what each agent used](limits.md#see-time-tokens-and-cost)
- [Save the prompt as a template](project-setup.md#save-prompts-as-templates)
