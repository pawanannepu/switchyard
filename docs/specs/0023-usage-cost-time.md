# 0023. Usage, cost and time tracking

**Date**: 2026-12-12
**Status**: In Progress

## Summary

Tokens come from the record each agent keeps of its own session, cost from what the agent itself reports, and time from the run's journal. Each run counts only what happened during it, so a resumed session is never counted twice. What an agent doesn't report stays "unknown", never estimated. Totals show per project, task, agent and workspace, for a chosen period, all computed locally.

## Requirements

- **AC-1**: The adapter contract has `Report::Usage(UsageReport)`: optional input, output, cache read and cache write tokens, cost in micro units and currency, for this run alone, cumulative; the last report wins field by field. Input leaves out what came from or went to a cache; output includes what the model thought.
- **AC-2**: Migration 8 adds spec 0002's `run_usage` table; the engine stores reports from a side channel off the run driver.
- **AC-3**: Claude Code, Codex and Gemini CLI keep a record of each session as JSON lines and name it in every hook's input. The adapter passes that on (`Report::Record`), the engine reads the file a second after each turn's end, every 30 s of work and at the run's end, and the adapter's `RecordReader` adds up the answers from the run's start on, each once. Subagents' records in the session's folder count too. Only these files are read, only for their numbers; nothing of them is stored or logged. OpenCode's plugin reports each answer's tokens and cost, subagents' included.
- **AC-4**: Cost: Claude Code's status line gives the session's running total, so a run's cost is what it added to the total it found. OpenCode reports it per answer. Both are at API prices. Codex and Gemini CLI report none. Claude's cost also covers short requests it makes in the background and doesn't record, so it can be a few percent above what its recorded tokens come to.
- **AC-5**: `usage.summary { group_by: project | task | agent | workspace, project_id?, workspace_id?, since? }` returns, per group, runs, runs that reported tokens, runs that reported a cost, how long the runs were open (to now for live runs; lost runs end at the engine restart, so their time is an upper bound), how long of that the agents worked (status `running` in the journal), and token and cost sums over the runs that reported them (absent when none did).
- **AC-6**: A Usage screen (`g u`) with group tabs and a period, and a Usage tab in each workspace, read again every 5 s while they show. Input shows all the model read, with the share that came from a cache. Figures only some runs reported show "≥" and how many did. The screen ends with a totals row.
- **AC-7**: Migration 15 puts earlier Claude Code rows right, whose cost was the whole session's on every run and whose tokens were the size of the context and of the last answer: the cost becomes what each run added, the tokens become unknown.

## Build plan

1. Contract variant, driver side channel, migration 8, store methods. (AC-1, AC-2)
2. Session records, Claude's status line, OpenCode's plugin. (AC-3, AC-4)
3. `usage.summary`; Usage screen and workspace tab. (AC-5, AC-6)
4. Migration 15. (AC-7)
