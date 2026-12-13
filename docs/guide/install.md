# Install switchyard

Install the app, get past the first-launch warning on macOS, and check that switchyard finds your agents. It takes about five minutes.

## Before you begin

You need the following:

- A Mac with macOS 13 or later (Apple silicon or Intel), or a 64-bit Intel/AMD Linux desktop.
- git 2.38 or later. To check, run `git --version`.
- At least one agent CLI, installed and signed in.

If you don't have an agent yet, install one:

| Agent | Install command |
|---|---|
| Claude Code | `npm install -g @anthropic-ai/claude-code` |
| Codex | `npm install -g @openai/codex` |
| Gemini CLI | `npm install -g @google/gemini-cli` |
| OpenCode | `curl -fsSL https://opencode.ai/install \| bash` |

Run the agent once in a terminal and sign in. switchyard starts the same CLI with the same account, so there's nothing to sign in to a second time.

## Install on macOS

1. Download the `.dmg` file from the [latest release](https://github.com/pawanannepu/switchyard/releases/latest). One file covers Apple silicon and Intel.
2. Open the `.dmg` file and drag **switchyard** to **Applications**.
3. Open switchyard from **Applications**. macOS says that it can't verify the app.
4. Click **Done**. Don't move the app to the Trash.
5. Open **System Settings > Privacy & Security**, and scroll down to **Security**.
6. Next to the message about switchyard, click **Open Anyway**, and confirm with your password or Touch ID.

macOS remembers your choice, so you do this once.

> [!NOTE]
> macOS shows this warning because the app isn't signed with an Apple Developer ID. Updates are protected separately: switchyard verifies the signature of every update before it installs it.

## Install on Linux

The Linux packages are newer and less tested than the macOS app. Both are on the [latest release](https://github.com/pawanannepu/switchyard/releases/latest) page.

To install the Debian or Ubuntu package, run the following command in the folder with the download:

```bash
sudo apt install ./switchyard_*_amd64.deb
```

To run the AppImage instead, make it executable first:

```bash
chmod +x switchyard_*_amd64.AppImage
./switchyard_*_amd64.AppImage
```

Install `bubblewrap` as well. Without it, agents run outside a sandbox. See [The sandbox](sandbox.md#linux).

## Finish the setup

On the first launch, switchyard checks your computer in four short steps:

1. **Your Mac** checks git, your shell's environment and the sandbox.
2. **Agents** lists each agent as installed, signed in or missing. If one is missing, the list shows the command that installs it.
3. **First project** adds a folder. If the folder isn't a git repository yet, you can make it one here.
4. **First task** starts an agent on a change you describe.

You can skip any step. When macOS asks whether switchyard may send notifications, click **Allow**, so you hear when an agent needs you.

## Check that it works

Click **Agents** in the sidebar. Your agent shows a green check and its version. If it's missing, see [switchyard doesn't find my agent](troubleshooting.md#switchyard-doesnt-find-my-agent).

## Update

switchyard looks for updates every six hours. When one is ready, open **Settings > Updates** and click **Install**, then **Restart**. Agents keep running while the app restarts.

To check by hand, click **Check now**. To stop the automatic check, clear **Check for updates automatically**.

## Uninstall

1. Merge or discard your open workspaces, then quit switchyard.
2. Move **switchyard** from **Applications** to the Trash. On Debian and Ubuntu, run `sudo apt remove switchyard`.
3. Optional: To delete your history and settings too, delete the folders listed in [Files and folders](configuration.md#files-and-folders).

Your repositories stay as they are. Branches you kept are ordinary git branches.

## What's next

- [Run your first task](first-task.md)
- [How switchyard works](how-it-works.md)
