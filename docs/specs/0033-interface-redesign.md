# 0033. Interface redesign: status first, keyboard first, at home on the Mac

**Date**: 2026-12-13
**Status**: In Progress

## Summary

switchyard has to answer two questions at a glance: which agents need me, and what does each one do right now. The whole interface is laid out for that. Surfaces, text and buttons are neutral, and color means status and nothing else, so an agent that waits for you is the loudest thing on the screen. Every open workspace is in sight from every screen, in the sidebar under its project. What an agent asks can be read in full and answered where you see it: on the board, in the inbox, or in its workspace. It behaves like a Mac app: one bar that is title bar and toolbar at once, a complete menu bar, a window that comes back where it was, and a key for everything.

It builds on spec 0032, which makes the statuses and counts right, and on spec 0006, whose rules (tokens, in house components on native elements, one string catalog) stay. Where this spec and spec 0006 to 0025 differ on how something looks, this one wins.

Designed with the `macos-design-guidelines`, `desktop-app-design`, `emil-design-eng`, `apple-design` and `web-design-guidelines` skills (`.claude/skills/`).

## Requirements

### How it looks

- **AC-1**: Color means status. The main button is ink (near black in light, near white in dark). Blue is for keyboard focus, links, switches and what is new, never for decoration.
- **AC-2**: Every status has a sign with a shape of its own and one name, the same everywhere (`src/ui/status.tsx`), so color is never the only difference:

  | Status | Name | Sign | Tone |
  |---|---|---|---|
  | `needs_approval` | Needs approval | disc, exclamation mark | amber |
  | `needs_answer` | Has a question | disc, question mark | amber |
  | `waiting_input` | Needs you | disc, three dots | amber |
  | `agent_error` | Agent error | octagon, cross | red |
  | `failed` | Failed | octagon, cross | red |
  | `lost` | Interrupted | octagon, bolt | amber |
  | `running` | Working | turning ring | blue |
  | `starting`, `preparing` | Starting, Preparing | dashed ring, turning slowly | blue |
  | `queued` | Queued | dotted ring | gray |
  | `paused` | Paused | disc, two bars | gray |
  | `turn_done` | Your turn | disc, check | green |
  | `finished` | Finished | ring, check | green |
  | `stopped`, `idle` | Stopped, Idle | ring with a square, plain ring | gray |
  | `merged` | Merged | disc, branch | violet |
  | `discarded` | Discarded | struck ring | gray |

- **AC-3**: `tokens.test.ts` computes the contrast of every pair of colors the UI uses, in both themes: 4.5:1 for text, 3:1 for signs and the edges of fields. "Increase contrast" in System Settings makes secondary text and lines stronger.
- **AC-4**: What you do with the keyboard never animates. What arrives by itself or opens under the pointer does, for at most 260 ms, and can be interrupted. "Reduce motion" turns all of it off; the turning ring then stands still.
- **AC-5**: A terminal is dark in both themes, because agents choose their colors for a dark one.

### The window and the menu bar

- **AC-6**: The 52 point toolbar is the title bar: the window's own buttons sit in it, you drag the window by it, and a double click does what System Settings says. The content never sits under the buttons, also with the sidebar hidden.
- **AC-7**: The window opens where it was and as large as it was, kept in `window.json` in the data dir. When no screen shows its title bar any more, it opens centered at its usual size. It shows once the page is drawn, after 3 seconds at the latest, so it never opens blank. The smallest size is 760 x 480, and every screen works at it: panes that don't fit side by side go above each other (`e2e/window.spec.ts`).
- **AC-8**: The menu bar has the standard menus plus **Go** and **Agent**. The page tells the host which commands it can run now and what they are called now (`menu_state`); the others are disabled. Choosing one sends `host.command { id }` to the page, which runs the same command as the palette.
- **AC-9**: Every command is in the palette (⌘K) and has the same name there, in the menus and in the menu bar. Keys:

  | Where | Keys |
  |---|---|
  | Anywhere | ⌘K palette, ⌘N new task, ⇧⌘O add project, ⌘, settings, ⌃⌘S sidebar, ⌘0 go to the sidebar, ⇧⌘[ and ⇧⌘] previous and next workspace, `?` all shortcuts |
  | Go to | `g b` board, `g i` needs you, `g h` history, `g u` usage, `g a` agents |
  | Board | arrows or `h j k l` move, Enter opens, ⌘1 to ⌘9 open the first nine, ⇧⌘V cards or terminals |
  | Needs you | `j` and `k` move, `a` approve, ⇧A always allow, `d` deny, `m` add a message, Enter opens the workspace |
  | Workspace | ⌘1 to ⌘6 tabs, ⌘J type in the terminal, ⌘L message box, ⌘. interrupt, ⌘F find in the terminal, ⇧⌘M merge, ⌘O editor, ⇧⌘T terminal app |

  A key press goes to the page first. While you type, only keys with ⌘ act.

### The sidebar

- **AC-10**: New task and Search on top, then Board and Needs you with its count, then every project with its open workspaces under it: sign, title, and a blue dot for news you haven't seen. A project's count is how many of its workspaces need you. History, Usage, Agents and Settings follow. The last line says whether the engine runs and how many agents work or queue.
- **AC-11**: The sidebar can be hidden, resized (200 to 380 points) and its projects folded; this Mac remembers all three. The arrow keys walk its rows.

### The board

- **AC-12**: Columns are **Needs you** (whoever waits longest first), **Working** (newest first) and **Your turn** (latest first), plus **Closed** when you ask for it. An empty column keeps its place and says that it is empty. On a narrow window the columns stack.
- **AC-13**: A card says what the agent does, asks or is stuck on in one line, since when, how far it is through its own task list, and what it changed. A card can be answered in place only when it shows the whole request: a short one line command, an address, a folder, or one question with up to three short choices. Everything else says **Review** or **Answer** and opens the workspace.
- **AC-14**: **Terminals** shows up to 12 live terminals side by side. They are previews: they never resize the agent's terminal.

### Needs you

- **AC-15**: One list of everything that needs you, from every project: requests, questions, errors, failures and interrupted agents. The selected one shows what is asked in full (the command, the diff with its changed words marked, the question with its choices), why, what "always allow" would cover, and the last five things the agent said and did before it asked. Decided requests are one tab away, with who decided, where and when.

### A workspace

- **AC-16**: The toolbar says the task, the status, since when, and what it does now. Tabs are Terminal, Changes, Activity, Scripts, Pull request and Usage.
- **AC-17**: The bar at the bottom is the one place to answer: the request while there is one, else the message box, which says what a message will do now (send it, start the agent again with it, or why it can't have one). Enter sends, ⇧Enter makes a new line, and a draft stays with its workspace.
- **AC-18**: Activity tells the journal as a story: what belongs together is one line (a command with how it ended, files changed in a row, a request with its answer), scripts run under their own name, and days have headings.
- **AC-19**: **Merge** is off when there is nothing to merge. The counts are read again when you look at a workspace or come back to the window, so an edit by hand counts too.

### The rest

- **AC-20**: First run setup is four named steps in one dialog (your Mac, your agents, a project, a first task). It keeps what you chose when you go back, and prefers an agent that is signed in.
- **AC-21**: History shows what became of each task (merged, how many are open, discarded), filters by project and marks the words you searched for. Usage has a totals row, and shows cache figures only when an agent reported them.
- **AC-22**: Compare numbers agents that are the same ("Claude Code 1", "Claude Code 2"), and can't pick a winner that changed nothing.
- **AC-23**: A message that confirms something leaves after 6 seconds, counted only while you can see it and don't point at it. An error stays until you close it. Messages never cover the message box.
- **AC-24**: A screen that breaks says so, with **Try again** and the way back to the board, and leaves the rest of the app working. An address that leads nowhere says that too.
- **AC-25**: WCAG 2.2 AA with axe on every screen, menu and dialog in both themes (`e2e/accessibility.spec.ts`). Shortcuts are said in words ("Command K"), and a dialog gives the focus back to what opened it.

## Decision

- **Three columns, not a list with filters.** A column is a place, so you learn where to look; "Needs you" is always the first thing read.
- **The request is answered where it is shown, or not at all.** Approving something cut off is how a bad command gets through, so a card that can't show all of it only offers **Review**.
- **The title bar is ours, its buttons are the system's** (`titleBarStyle: Overlay`). It saves a whole row, and macOS still draws and handles the buttons. Cost: the host needs the permissions to drag and zoom its own window.
- **The menu bar belongs to the host, the commands to the page.** There is one list of commands; the host only knows their ids. Runner up: build the menu from the page (the page could then name menu items anything).
- **Plain CSS with tokens stays.** `color-mix()` is missing from WebKit on macOS 13.0 and 13.1, so tints are tokens of their own.
- **Places and sizes live on this Mac** (`localStorage`, `window.json`), not in the engine's settings: they belong to a screen, not to you.

## Consequences

**Positive**: what needs you is in view from every screen; every action has one name and one place; no new packages.
**Negative**: the board re-sorts as agents change, so a card can move while you reach for it. It glides to its new place, and the keyboard selection stays with the card.
**Neutral**: `styles.css` is gone; each feature keeps its styles beside its screens.
