<div align="center">

<img src="apps/desktop/src-tauri/icons/128x128@2x.png" width="112" alt="">

# switchyard

**Run several coding agents at once, each in its own git worktree.**

Hand out tasks, answer what the agents ask, review what they changed, and merge what you like, all in one window.

[![CI](https://github.com/pawanannepu/switchyard/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/pawanannepu/switchyard/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/pawanannepu/switchyard?color=e5161f&label=release)](https://github.com/pawanannepu/switchyard/releases/latest)
[![License: Apache 2.0](https://img.shields.io/badge/license-Apache--2.0-220507)](LICENSE)

[Website](https://pawanannepu.github.io/switchyard/) &nbsp;&nbsp; [Download](https://github.com/pawanannepu/switchyard/releases/latest) &nbsp;&nbsp; [Documentation](docs/user-guide.md) &nbsp;&nbsp; [Changelog](CHANGELOG.md)

<a href="docs/media/switchyard-demo.mp4"><img src="docs/media/demo-preview.webp" width="800" alt="Demo: two agents get the same prompt. One asks for permission and gets it. Both results are compared side by side, and the better one is merged."></a>

<sub>Claude Code and OpenCode redesign the same page. <a href="docs/media/switchyard-demo.mp4">Watch the full demo</a> (53 seconds, no sound).</sub>

</div>

## Why switchyard

One agent in one terminal is easy. With three, you're switching between windows to find out which one is stuck, and they're editing the same files.

switchyard gives each task its own folder and branch, and puts everything that needs you in one list. It's a desktop app for macOS and Linux that drives the agent CLIs you already have, signed in as you are. Nothing merges until you say so.

## What you can do

- **Run agents in parallel.** Each task gets a git worktree, so agents don't touch your checkout or get in each other's way.
- **See who needs you.** The board sorts work into *Needs you*, *Working* and *Your turn*. You get a notification when an agent is waiting.
- **Approve with the facts.** Every request shows the full command or diff, the agent's reason, and what led up to it.
- **Review line by line.** Undo a line, edit it yourself, or comment and send it back to the agent.
- **Compare agents.** Give one task to up to eight agents or models, and merge the best result.
- **Ship it.** Merge locally, or open a pull request, follow its CI, and hand a failing check back to the agent.
- **Close the window.** Agents run in a background engine, and keep working when the app is closed.

There's more: an OS sandbox, setup scripts, secrets in the keychain, prompt templates, MCP servers, a queue, and time, token and cost totals. The [user guide](docs/user-guide.md) covers all of it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/board-dark.webp">
  <img src="docs/guide/images/board.webp" alt="The switchyard board, with tasks sorted into Needs you, Working and Your turn">
</picture>

## Supported agents

| Agent | Live status | Approvals | Resume | Reports cost |
|---|:---:|:---:|:---:|:---:|
| [Claude Code](https://github.com/anthropics/claude-code) | ✓ | ✓ | ✓ | ✓ |
| [Codex](https://github.com/openai/codex) | ✓ | ✓ | ✓ | No |
| [Gemini CLI](https://github.com/google-gemini/gemini-cli) | ✓ | ✓ | ✓ | No |
| [OpenCode](https://opencode.ai) | ✓ | ✓ | ✓ | ✓ |
| [Any other CLI](docs/agents/README.md) | From its screen text | If you configure it | If you configure it | No |

## Install

You need git 2.38 or later, and at least one of these agents installed and signed in.

### macOS

Requires macOS 13 or later, on Apple silicon or Intel.

1. Download the `.dmg` from the [latest release](https://github.com/pawanannepu/switchyard/releases/latest), and drag **switchyard** to **Applications**.
2. Open it. macOS says it can't verify the app, because it isn't signed with an Apple Developer ID. Click **Done**.
3. Open **System Settings > Privacy & Security**, scroll to **Security**, and click **Open Anyway**.

You do this once. Later updates install from inside the app, and their signatures are verified first.

### Linux

Download the `.deb` or the AppImage from the [latest release](https://github.com/pawanannepu/switchyard/releases/latest). Both are for 64-bit Intel and AMD, and are less tested than the macOS app.

```bash
sudo apt install ./switchyard_*_amd64.deb
```

Install `bubblewrap` too, so agents run in a sandbox. There's no Windows version.

## Quick start

1. Press <kbd>⇧</kbd><kbd>⌘</kbd><kbd>O</kbd> and choose a git repository.
2. Press <kbd>⌘</kbd><kbd>N</kbd>, describe a small change, pick an agent, and click **Start task**.
3. When the card moves to **Needs you**, read the request and approve or deny it.
4. When it moves to **Your turn**, click **Review changes**.
5. Click **Merge**.

On Linux, use <kbd>Ctrl</kbd> in place of <kbd>⌘</kbd>. For a guided version with a practice project, see [Run your first task](docs/guide/first-task.md).

## Privacy

switchyard has no account, no server and no telemetry. It stores everything on your computer, and never reads your agents' login tokens. It connects to the network only to check for updates, which you can turn off, and for pull requests you open.

Your agents are separate programs, and send your prompts and code to their own providers, as they do in a terminal. The sandbox limits where an agent can write. It doesn't limit what it can read, or its network access. See [Privacy and security](docs/guide/privacy.md) and [The sandbox](docs/guide/sandbox.md).

## Build from source

You need [Rust](https://rustup.rs), Node.js 22 and pnpm 10. On Linux, also install the [Tauri system libraries](https://v2.tauri.app/start/prerequisites/#linux).

```bash
git clone https://github.com/pawanannepu/switchyard.git
cd switchyard
pnpm install
pnpm dev
```

switchyard is a Rust engine that runs the agents, and a [Tauri](https://tauri.app) app with a React interface that talks to it over a private socket:

| Folder | What's in it |
|---|---|
| [`crates/`](crates/) | The engine, the agent adapters and the protocol |
| [`apps/desktop/`](apps/desktop/) | The desktop app |
| [`apps/website/`](apps/website/) | The website, built from the docs in this repository |
| [`docs/`](docs/) | The user guide, the contributor guide and the design specs |

## Contributing

Bug reports, fixes and new agent adapters are welcome. [Contributing to switchyard](docs/contributing.md) explains the architecture, the tests and how to write an adapter. Before you open a pull request, run `pnpm check:all`, which runs the same checks as CI on macOS.

Found a bug? [Open an issue](https://github.com/pawanannepu/switchyard/issues), and attach **Help > Export Diagnostics…** if you can. It masks your secrets and username, and you see every file before you save it.

## License

[Apache License 2.0](LICENSE). Copyright 2026 the switchyard authors.

switchyard is an independent project. It isn't affiliated with or endorsed by the companies whose agents it runs.
