# 0032. Accurate agent activity, a terminal model in the engine, and clear approvals

**Date**: 2026-12-12
**Status**: In Progress

## Summary

The board has to be right about what every agent is doing, and one look has to say what you should do next. So "waiting for input" is split into what it really means: an agent needs your **approval**, has a **question**, hit an **error**, or simply **finished its turn**. One rule in the engine decides which workspaces need you, and every count in the app uses it. The facts come from each agent's own events (hooks, or a plugin for OpenCode), with the agent's screen, which the engine now keeps as a real terminal model, as the fallback for what no event reports. The same model gives an instant, exact picture when you open a terminal, and the last frame of an agent that ended. Approvals carry what is asked, why, the full command or diff, what "always allow" would cover, and questions you can answer in place.

Found by running five real agents at once (2026-12-12), then by driving Claude Code, Codex and OpenCode through every flow against a model server of our own (2026-12-13). Every item below was a real failure: OpenCode asked twice for each permission with raw screen bytes as the text; "Needs you" meant four different things in four places; pausing an agent killed it; a merge that would conflict stopped the agent first; Codex never ran our hooks.

## Requirements

### What an agent is doing

- **AC-1**: A live agent run has a phase: `working`, `approval`, `question`, `error` or `turn_done`. `approval` holds while any of its approvals is pending and wins over the rest. The phase, one line of detail (what it runs, asks or is stuck on) and when the phase began are kept in memory by the run's driver, and every change is broadcast as `workspace.changed`.
- **AC-2**: `DisplayStatus` gains `needs_approval`, `needs_answer`, `agent_error` and `turn_done`. `waiting_input` stays for an agent that waits without saying why.
- **AC-3**: A workspace **needs you** when its status is `needs_approval`, `needs_answer`, `agent_error`, `waiting_input`, `failed` or `lost`. The engine computes it (`Workspace.needs_you`). The board's column, the sidebar's badges, the inbox and the menu bar item all count exactly these workspaces. `turn_done`, `finished` and `stopped` are **ready for review**, never "needs you". `attention_at` only says "new since you looked", and never moves a workspace to another group.
- **AC-4**: Attention clears by itself when its cause is over: the agent works again, or the run restarts. It is raised once a phase has lasted 500 ms, because agents pass through some in an instant.
- **AC-5**: Claude Code and Codex report through their hooks; OpenCode through a plugin file in the launch dir, named in `OPENCODE_CONFIG_CONTENT`, that calls `sy-signal`; Gemini CLI through its hooks, and its screen for what those leave out (spec 0014). An agent that asks whether you trust the folder it starts in does so as a request like any other. Your own config files are never edited. Codex runs only hooks it trusts, so the adapter passes the trust record of exactly its own hooks for this run (`hooks.state` with Codex's own hash), never the flag that trusts every hook.
- **AC-6**: What no event reports is read from the screen: an interrupted turn, a permission answered or refused in the agent's own terminal (its approval is settled, so nothing stale stays in the inbox), and a trust question at start, which becomes an approval you can answer.
- **AC-7**: Pausing an agent shows `paused`, continuing goes on where it was, and neither ever ends the run.
- **AC-17**: While an agent tries a failed request again, its detail says why and which attempt it is ("529 Overloaded · trying again (2 of 10)"). When only you can fix it (HTTP 401, 402 or 403: a key that is no longer valid, or an account that can't pay), it is `agent_error` at the first attempt that says so, not after the last one. If an attempt works after all, it is `working` again.
- **AC-18**: A run that failed says why in one line (`end_detail`): what kept it from starting, or the last thing it said. The card, the workspace and the notification show it.
- **AC-19**: `run_created` carries `script`, the name of the script a run is for, so a script's run never reads as the agent's, and never changes the workspace's status.

### Talking to an agent

- **AC-20**: A message is typed into the agent's prompt as a paste with Enter on its own, so a line end never sends half of it, and control characters are left out. It is refused while the agent asks for something, because typed text would answer that, and while it still starts. `workspace.interrupt` ends the turn and leaves the agent running.
- **AC-21**: A message to an agent that isn't running starts it again in the same session with that message. An agent whose CLI takes no message along with a session to resume (OpenCode) gets it typed once the session is open (`Report::Send`). Gemini CLI gets every first prompt that way, after its trust question.

### The terminal

- **AC-8**: The engine keeps each live run's terminal (both screens, scrollback, cursor, modes) in step with its output and size. `run.attach` returns bytes that draw it exactly on an empty terminal of the returned `cols` and `rows`, instead of the last 2 MiB of raw output. Live output that follows continues it with no gap, even inside an escape sequence.
- **AC-9**: `run.screen { run_id }` returns the last frame a run drew, also after it ended: the last full screen frame when the program drew full screen. It survives an engine restart.
- **AC-10**: A resize by one client is told to the others (`run.resized`). A preview never resizes the agent's terminal. A run starts at the size of the terminal you looked at last (at least 80 x 20), so a full screen agent doesn't redraw itself when you open it.
- **AC-11**: Links in a terminal open in your browser through the app host, which accepts only `http` and `https`. A link whose text names another address asks first. A link an agent marks itself (OSC 8) keeps its address only while the terminal is attached: after `run.attach` its text is there, and plain addresses in it still open.
- **AC-22**: `run.detach` ends a client's stream for a run it no longer shows. An agent that writes faster than the engine can keep up with is slowed down (its terminal stops being read), so memory stays bounded and no output is lost from the log.

### Approvals

- **AC-12**: One approval per request, keyed by the agent's own request id, never a second one for a redraw.
- **AC-13**: An approval says what is asked (`summary`), why in the agent's words (`reason`) when it gave one, and the full detail. Kinds gain `question` (with its options), `plan`, `folder` (a path outside the workspace) and `trust`.
- **AC-14**: `approval.respond` gains `always` (allowed when the approval names what it would cover) and `answers` (for a question).
- **AC-15**: `approval.history` returns decided approvals, newest first, with who decided, where and when.

### Merging

- **AC-16**: A merge that can't succeed (a conflict, clashing uncommitted changes) changes nothing and leaves the agent running. The error names the files (`data.paths`), and from a conflict you can ask the agent to resolve it. A workspace with nothing to merge says so (`InvalidParams`) instead of making an empty merge.
- **AC-23**: `Workspace.changes` counts the files and lines a workspace changed against its base. It is counted again as the agent works, and when the workspace or its diff is read, so an edit by hand shows as well.
- **AC-24**: Two requests that change the same workspace, or merge into the same project, take turns, first come first served. A request that takes long (git, GitHub, detection, a diff) never holds up the others on its connection.

## Decision

- **Events first, screen second.** Hooks and plugins are exact, so they decide. The screen only fills the gaps they leave, and only once it has been quiet for a moment, so half drawn frames never count.
- **The terminal model is `avt`** (asciinema's, Apache-2.0) behind a port in `sy-core` (`Terminals`), implemented in `sy-infra`. It can write its state as escape codes, both screens and unfinished sequences included, which is what a late joiner needs. `vt100` keeps only the active screen; `alacritty_terminal` hides the inactive one.
- **The phase lives in memory**, not in the database: it only means something while the run is live, and a run never outlives its engine. The stored `waiting_input` status and its state machine stay as they are.
- **Migration 14** adds `run_frame` (the last screen and the size of each run) and `run.end_detail`. Protocol 1.5 is additive: a client of 1.4 keeps working, and the app works out what an older engine doesn't say.

## Consequences

**Positive**: every number agrees; opening a terminal costs kilobytes instead of megabytes; an ended agent shows where it stopped.
**Negative**: the screen rules know each agent's wording, which can change with its version. They only ever fill a gap, so a miss means an old status, not a wrong answer sent.
