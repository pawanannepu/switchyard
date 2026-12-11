# 0018. Editor and terminal handoff

**Date**: 2026-12-12
**Status**: In Progress

## Summary

From any workspace, one action opens its worktree in your editor and another opens a terminal there. The engine detects the editors and terminals installed in `/Applications` and `~/Applications`, you pick your favourites once in Settings, and the engine opens them with macOS `open -a`, never a shell string.

## Requirements

- **AC-1**: `handoff.apps` lists detected editors (Visual Studio Code, Cursor, Zed, Windsurf, Sublime Text, the JetBrains IDEs, Nova, Xcode, BBEdit) and terminals (Terminal, iTerm, Ghostty, Warp, WezTerm, Alacritty, kitty), each `{ id, name, path }`, plus the chosen ones from global settings `editor.app` and `editor.terminal` (default: the first detected editor, and Terminal).
- **AC-2**: `workspace.open { workspace_id, target: "editor" | "terminal", app? }` runs `/usr/bin/open -a <app path> <worktree>` for the chosen (or given) detected app. An app that isn't detected is refused; a closed workspace has no worktree to open.
- **AC-3**: The workspace header has Open in editor (Cmd O) and Open terminal (Cmd Shift T) buttons and palette commands; Settings has the two choices.

## Decision

Detection and opening are macOS specific, so they live in `sy-infra::handoff` (spec 0001's rule); the engine only ever opens a detected app's path, so a client can't make it run an arbitrary program.

## Build plan

1. `sy-infra::handoff`: known apps, detection, `open -a`. (AC-1, AC-2)
2. `handoff.apps`, `workspace.open`. (AC-1, AC-2)
3. Header buttons, palette commands, Settings choices. (AC-3)
