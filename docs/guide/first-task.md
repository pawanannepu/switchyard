# Run your first task

In this tutorial you give an agent a small change, answer its questions, review the result and merge it. It's for anyone who has [installed switchyard](install.md), and takes about ten minutes.

You work in a throwaway project, so nothing here can touch your own code.

## Create a practice project

In a terminal, run the following commands:

```bash
mkdir ~/greeter && cd ~/greeter
echo 'console.log("Hello, world");' > index.js
git init -b main && git add . && git commit -m "Say hello"
```

## Add it to switchyard

1. In switchyard, press <kbd>⇧</kbd><kbd>⌘</kbd><kbd>O</kbd>.
2. Click **Choose folder…** and select the `greeter` folder in your home folder.
3. Click **Add project**.

`greeter` appears under **Projects** in the sidebar.

## Start an agent

1. Press <kbd>⌘</kbd><kbd>N</kbd> to open **New task**.
2. Describe the change:

   ```text
   Let index.js take a name: `node index.js Ada` prints "Hello, Ada".
   Without a name it still prints "Hello, world". Run both to check.
   ```

3. Choose your agent. Leave the other fields as they are.
4. Click **Start task**.

![The New task window with a prompt, a project, a branch to start from, permissions and two agents](images/new-task.webp)

switchyard creates a separate folder on a new branch and starts the agent there. The task's card appears on the board under **Working**.

## Answer the agent

After a moment the card moves to **Needs you**, because the agent wants to edit a file or run a command.

1. Read the request. The card shows the whole command when it's short. For anything longer, click **Review**.
2. If you agree, click **Approve**. If you don't, click **Deny**, and tell the agent what to do instead.

Expect two or three requests for this task. Each one works the same way.

## Review the change

When the agent is done, the card moves to **Your turn**.

1. On the card, click **Review changes**.
2. Read the diff. Green lines are new, red lines are gone.
3. Point at the change and click **Comment**. Type `Greet with "Hi" instead of "Hello".`, and click **Add comment**.
4. Click **Send 1 comment to the agent**.

The agent goes back to work on the same branch. When the card returns to **Your turn**, the diff shows the new greeting.

## Merge it

1. Click **Merge**, and confirm.
2. In your terminal, run the result:

   ```bash
   cd ~/greeter && node index.js Ada
   ```

   ```text
   Hi, Ada
   ```

Your change is on `main`. switchyard stopped the agent, and removed the extra folder and its branch.

## What's next

- Start three tasks at once, and watch them on [the board](board.md).
- Give one task to two agents, and [keep the better result](compare.md).
- [Set up your own project](project-setup.md), so every workspace installs its dependencies by itself.
