# Review and merge

Read what an agent changed, send back what isn't right, and merge what is. You can do all of it without leaving switchyard.

![The Changes tab with a diff, and a comment written under one of the changes](images/review.webp)

## Read the changes

Open a workspace and press <kbd>⌘</kbd><kbd>2</kbd>, or click **Review changes** on its card. The **Changes** tab shows everything that differs from the base branch: commits, uncommitted edits and new files.

For each change you have four choices:

- **Accept** marks it as read. It's a note to yourself, and changes no files.
- **Reject** undoes it in the worktree. To undo only some lines, select them first.
- **Comment** leaves a note for the agent.
- **Edit** lets you change the lines yourself.

These keys work in the diff:

| Key | Action |
|---|---|
| <kbd>j</kbd> and <kbd>k</kbd> | Next and previous change |
| <kbd>]</kbd> and <kbd>[</kbd> | Next and previous file |
| <kbd>a</kbd>, <kbd>r</kbd>, <kbd>c</kbd>, <kbd>e</kbd> | Accept, reject, comment, edit |

## Send your comments

Comment on as many changes as you like, then click **Send 3 comments to the agent** (the number matches yours). The agent gets them as one message, with the file and lines for each.

## Try the code

To run the change before you merge it, do one of the following:

- In the **Scripts** tab, start a [run script](project-setup.md#add-run-scripts).
- Press <kbd>⌘</kbd><kbd>O</kbd> to open the worktree in your editor, or <kbd>⇧</kbd><kbd>⌘</kbd><kbd>T</kbd> to open it in your terminal app.

## Merge

1. Click **Merge**, or press <kbd>⇧</kbd><kbd>⌘</kbd><kbd>M</kbd>.
2. Optional: Select **Squash into one commit**.
3. Optional: To keep the branch, clear **Delete the branch after merging**.
4. Confirm.

switchyard commits anything the agent left uncommitted, merges the branch into the base branch, stops the agent and removes the worktree.

## Resolve a conflict

If the merge would conflict, switchyard changes nothing and lists the files. The agent keeps running. Click **Ask Claude Code to resolve it** (the button names your agent). The agent merges the base branch into its own branch, fixes the conflicts and runs your checks. Then you merge again.

If your own checkout has uncommitted changes to the same lines, switchyard refuses the merge and names the files. Commit or stash them, then click **Merge again**.

## Discard

To throw the work away, open the workspace's menu and choose **Discard**. To keep the branch, clear **Also delete the branch**.

> [!WARNING]
> Discarding deletes the worktree and everything uncommitted in it. You can't undo it.

## What's next

- [Open a pull request](pull-requests.md) instead of merging
- [Compare several agents](compare.md) on one task
