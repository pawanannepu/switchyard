# 0023. Usage, cost and time tracking

**Date**: 2026-12-12
**Status**: In Progress

## Summary

Every agent run's time comes from its own start and end. Tokens and cost come only from what the agent's CLI reports; when it reports nothing, switchyard shows "unknown" and never estimates. Totals show per project, task, agent and workspace, for a chosen period, all computed locally.

## Requirements

- **AC-1**: The adapter contract (version 2) gains `Report::Usage(UsageReport)` with optional input, output, cache read and cache write tokens, cost in micro units and currency, cumulative per run; the last report wins field by field.
- **AC-2**: Migration 8 adds spec 0002's `run_usage` table; the engine stores reports from a side channel off the run driver.
- **AC-3**: Claude Code reports usage through its status line hook (`cost.total_cost_usd`, and token totals when the hook input carries them) (**Assumed**: the status line is the only place interactive Claude exposes running cost). Adapters without a source report nothing.
- **AC-4**: `usage.summary { group_by: project | task | agent | workspace, project_id?, workspace_id?, since? }` returns, per group, runs, runs that reported, total time (to now for live runs; lost runs end at the engine restart, so their time is an upper bound), and token and cost sums only over reporting runs (absent when none reported).
- **AC-5**: A Usage screen (`g u`) with group tabs and a period, and a Usage tab in each workspace; partly reported groups show "≥" and "N of M runs reported usage". The screen ends with a totals row, and cache tokens show only where an agent reported them.

## Build plan

1. Contract variant, driver side channel, migration 8, store methods. (AC-1, AC-2)
2. Claude status line usage. (AC-3)
3. `usage.summary`; Usage screen and workspace tab. (AC-4, AC-5)
