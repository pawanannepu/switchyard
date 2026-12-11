# 0022. Concurrency limits and the run queue

**Date**: 2026-12-12
**Status**: In Progress

## Summary

You can cap how many agents run at once, globally and per project. A task started over a limit gets its workspace and branch at once, but its agent run waits as Queued and starts on its own when a slot frees, first come first served. The board and status bar show what's running and what's queued, with each queued run's place in line. Decided in one pass; choices marked **Assumed** are the recommended option.

## Requirements

- **AC-1**: Global setting `limits.global_running` and project setting `limits.running` (positive integers; unset or 0 means no limit, as spec 0002 planned).
- **AC-2**: An agent run starts at once when both limits allow it and nothing is queued; otherwise its row is created `queued` and it waits in an in memory first in, first out queue. A run counts while `starting` or `running` (**Assumed**: one waiting for your input holds no slot, since it uses no CPU).
- **AC-3**: The queue is pumped when any run changes status, when a limit setting changes, and every 5 seconds; each queued run starts when its project's and the global limit allow, skipping (never reordering) runs whose project is full. A queued run stopped with `run.stop` leaves the queue. After an engine restart, runs still `queued` are rebuilt from their rows (prompt from `run.input` or the task, session from `resumes_run_id`) and queued again in order.
- **AC-4**: `queue.list` returns the queued runs in order with positions. The workspace card and header show Queued with its position; the status bar counts running and queued; Settings has the global limit and project settings the project limit.

## Build plan

1. `AgentRuns::start` launches an existing queued row (`StartRun.queued`). (AC-2)
2. Daemon queue: limits, admission, pump, restore, ticker; `queue.list`. (AC-1 to AC-4)
3. UI: limits in Settings and project settings, queue positions. (AC-4)
