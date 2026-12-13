# 0008. Parallel workspace board: grouped cards, a live terminals grid and keyboard switching

**Date**: 2026-12-12
**Status**: In Progress

## Summary

The board shows every open workspace at once, grouped by what it needs from you (needs you, working, ready to review, closed), each with its live status. A second view puts the live terminals of up to 12 running agents side by side. You move between workspaces entirely by keyboard. Decided in one pass; choices marked **Assumed** are the recommended option.

**Changed by specs 0032 and 0033**: the groups are Needs you (the engine's `needs_you`, spec 0032, AC-3), Working, Your turn and Closed, and they are columns (spec 0033, AC-12). Unseen attention no longer moves a card. The project filter is the project's own board, opened from the sidebar.

## Requirements

- **AC-1**: Several tasks run at once, one workspace each; the board lists every open workspace (and, when asked, merged and discarded ones) with its status badge, title, branch, agent and project.
- **AC-2**: Cards sit in four groups in this order: Needs you (`waiting_input`, `failed`, `lost`, a preparation error, or unseen attention), Working (`queued`, `preparing`, `starting`, `running`, `paused`), Ready to review (everything else that is open), Closed.
- **AC-3**: Keyboard: arrow keys or `h j k l` move between cards (a grid aware roving focus), Enter opens one, Cmd 1 to 9 open the first nine, Cmd Shift ] and [ go to the next and previous workspace from anywhere, `g b` goes to the board.
- **AC-4**: A Terminals view shows the live terminal of every running workspace in a grid (at most 12 attached at once; off screen ones detach), each titled with its status and a link to open it. You can type into one.
- **AC-5**: Responsiveness with a dozen agents streaming: a `run.status` re-reads only that workspace (coalesced 120 ms); cards subscribe to their own row; terminal bytes never pass through React state.
- **AC-6**: A project filter (sidebar or the board's select) and a task filter (`/task/$id`) show the same board for one project or one task.

## Decision

Board state lives in the work store (spec 0007), keyed by workspace id. The terminals grid reuses `RunTerminal` with an `IntersectionObserver`, so only visible terminals stay attached (**Assumed**, the 12 stream load check of spec 0001 already proves the rendering budget).

## Build plan

1. Groups, filters, keyboard navigation, Cmd 1 to 9 (AC-1, AC-2, AC-3, AC-6), done with spec 0007's board.
2. Next and previous workspace commands (AC-3).
3. Terminals view with visibility based attach (AC-4, AC-5).

## Consequences

**Positive**: everything running is visible in one place and reachable without a mouse.
**Negative**: a detached terminal is drawn again when it scrolls back into view (kilobytes since spec 0032).
