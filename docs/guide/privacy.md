# Privacy and security

switchyard has no account, no server and no telemetry. This page says what it stores, what it sends, and how to report a problem without sharing too much.

## What stays on your computer

- Your code. Worktrees are ordinary folders on your disk.
- Your history: prompts, agent messages, commands, approvals and terminal output, in a database that only your user account can read.
- Your secrets, in the system's keychain.

The app talks to the engine over a private socket on your computer. Neither of them listens on the network.

## What leaves it

switchyard itself connects to the network only for these things:

- **Update checks.** Every six hours it asks GitHub whether there's a later version. You can turn this off in **Settings > Updates**.
- **Pull requests.** When you push or open a pull request, it uses your own git and GitHub CLI.

Your agents are separate programs. They send your prompts and the parts of your code they read to their own providers, as they do when you run them in a terminal. Their privacy terms apply.

## Share a problem

1. Choose **Help > Export Diagnostics…**.
2. Read what's in each file. switchyard masks secrets, your home folder, your username and host names. Repository paths and branch names stay readable.
3. Clear the files you don't want to share, then click **Save…**.

The bundle holds logs and system facts. It never holds your database, your history or your terminal output, and it isn't sent anywhere. Attach it to a [GitHub issue](https://github.com/pawanannepu/switchyard/issues) yourself if you want to.
