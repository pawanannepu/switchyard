# 0015. Generic CLI adapter: any command line agent from a small JSON config

**Date**: 2026-12-12
**Status**: In Progress

## Summary

You can add any command line agent by describing it in a small JSON config: the program, its arguments with placeholders for the prompt and model, how the prompt is given, and how to tell its status from its output (text that means it's working, waiting, or asking permission, plus a quiet timer). It then runs, streams and reports status like a first class agent, with fewer details where the CLI gives less. Configs are stored in the engine, can be exported and imported as JSON files, and the repository carries example configs, starting with pk. Decided in one pass; choices marked **Assumed** are the recommended option.

## Requirements

- **AC-1**: A config is `{ name, program, args?, prompt?: "arg" | "type" | "none", resume_args?, version_args?, models_args?, env?, status?: { running?, waiting?, approval?, quiet_ms?, approve_keys?, deny_keys?, session_prefix? }, stop_keys?, success_codes? }`. `args` and `resume_args` may use `{prompt}`, `{model}`, `{cwd}` and `{session}` (an arg that names an empty placeholder is dropped). `program` is a bare name found on the login `PATH` or an absolute path; nothing else runs.
- **AC-2**: `prompt: "arg"` (default) substitutes the prompt into the args; `"type"` types it into the terminal once the agent is running (`initial_input`, with Enter); `"none"` gives no prompt.
- **AC-3**: Status comes from what its terminal shows (spec 0032): any `running` text on the screen means working; any `waiting` text, or a screen unchanged for `quiet_ms` (default 3000, 0 turns it off), means it waits for you; a new `approval` text that stands still raises an approval request with the rows around it, answered by typing `approve_keys` (default `y\r`) or `deny_keys` (default `n\r`). One that leaves the screen was answered in the terminal. The exit is finished for `success_codes` (default `[0]`), failed otherwise. A line starting with `session_prefix` reports the next word as the session ref, enabling resume through `resume_args`.
- **AC-4**: Migration 6 adds spec 0002's `agent` table (`id` `gen_…`, `kind`, `config`, `detection`, `detected_at`). `agent.add { config }`, `agent.update { agent_id, config }`, `agent.remove { agent_id }` and `agent.config { agent_id }` manage generic agents; each is registered at once (and at every engine start) and detection runs for it. `agent.list` marks them `generic: true`.
- **AC-5**: Detection runs `program` with `version_args` (default `--version`); installed when it runs, signed in unknown. With `models_args`, `agent.models` (spec 0014, AC-5) runs `program` with them and reads one model per line: the id, then optionally a tab and a name; lines of prose are skipped. An agent whose `args` have no `{model}` reports `takes_model: false`.
- **AC-6**: The Agents screen adds, edits (in a JSON editor with validation errors shown), removes, imports and exports configs. `docs/agents/pk.json` and `docs/agents/README.md` hold example configs to share.

## Decision

A `GenericAdapter` crate (`sy-adapters/generic`) holds one parsed config per instance; the adapter registry (now shared and mutable) gets one instance per stored config. Status is pattern and quiet based, the same `StatusSource::Patterns` path OpenCode uses. **Assumed**: plain substring patterns, not regular expressions, so configs stay easy to write and cheap to match.

## Build plan

1. Generic adapter crate with config validation, placeholders, prompt modes and the pattern decoder. (AC-1 to AC-3, AC-5)
2. Migration 6, `AppStore` agent methods, load at startup, the `agent.*` methods, `generic` in `agent.list`. (AC-4)
3. Agents screen editor, import and export; example configs. (AC-6)

## Consequences

**Positive**: any CLI agent works today, including your own.
**Negative**: pattern based status is only as good as the patterns; the defaults favour "waiting" after quiet output.
