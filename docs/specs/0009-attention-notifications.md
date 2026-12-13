# 0009. Attention notifications: attention marks in the engine, OS notifications from the app host

**Date**: 2026-12-12
**Status**: In Progress

## Summary

When an agent needs you (it is waiting for input, asks for permission, finishes or fails), the engine marks that workspace as wanting attention and tells every client. The app host turns that into a macOS notification, even with the window closed. Activating the app from the notification opens that workspace. The board shows an attention badge until you look at the workspace. You can mute notifications per project, or turn kinds of them off. Decided in one pass; choices marked **Assumed** are the recommended option.

**Changed by spec 0032**: what an agent waits for raises attention, not `waiting_input` alone. `reason` gains `question` (its switch is `notifications.waiting_input`), `turn_done` (`notifications.finished`) and `agent_error` (`notifications.failed`), and a notification carries the detail (what is asked, or what went wrong). Attention is raised once the phase has lasted 500 ms and clears by itself when its cause is over. It means "new since you looked", and never decides the group a card is in (AC-5 here).

## Requirements

- **AC-1**: When an agent run enters `waiting_input`, `finished` or `failed`, or an approval is requested on it, the engine sets `workspace.attention_at` (spec 0007's column) and broadcasts `workspace.changed`. Script runs never raise attention.
- **AC-2**: Unless muted, the engine also broadcasts `workspace.attention { workspace_id, project_id, title, project_name, agent_id, reason }` with `reason` in `waiting_input`, `approval`, `finished`, `failed`. Muted means: project setting `notifications.muted` is `true`, or global `notifications.enabled` is `false`, or the global setting for that reason (`notifications.waiting_input`, `notifications.approval`, `notifications.finished`, `notifications.failed`) is `false`.
- **AC-3**: The app host posts an OS notification for each `workspace.attention` (title: the reason, body: the task title and project), at most one per workspace per 10 seconds. It never posts while the window is focused on that workspace's screen, which the UI reports with the host command `focus_workspace`.
- **AC-4**: Activating the app (clicking the notification, the Dock icon or the menu bar item) within 60 seconds of a notification opens that workspace: the host sends `host.navigate { workspace_id }` to the UI (**Assumed**: the Tauri notification plugin has no desktop click callback, so activation is the signal).
- **AC-5**: `workspace.mark_seen { workspace_id }` sets `seen_at`; the badge (a dot plus a "Needs you" grouping) clears when `seen_at` is after `attention_at`. Opening a workspace marks it seen, and so does attention that arrives while you are on it.
- **AC-6**: `project.settings { project_id }` and `project.setting_set { project_id, key, value }` read and write allowlisted project settings (`notifications.`, `git.`, `approvals.`, `limits.`, `scripts.`, `agent.`, `editor.`), journaled with the existing `project_setting_changed` event. The project menu has Mute notifications; Settings has the global switches.

## Decision

Attention is decided once, in the engine, from the committed journal events every client already relies on, so the board, the menu bar and notifications agree. Only the app host talks to the OS (spec 0001). The relay gets a tap so the host sees notifications as it forwards them, unchanged.

## Build plan

1. Protocol: `workspace.attention`, `workspace.mark_seen`, `project.settings`, `project.setting_set`, `host.navigate`. (AC-2, AC-4, AC-5, AC-6)
2. Engine observer on committed events and approval notices; mute rules. (AC-1, AC-2)
3. Host: notification plugin, relay tap, throttle, focus tracking, activation navigation. (AC-3, AC-4)
4. UI: mark seen, navigate on `host.navigate`, mute in the project menu, notification settings. (AC-5, AC-6)

## Consequences

**Positive**: one source of truth for "needs you".
**Negative**: activation based navigation can open the workspace when you activate the app for another reason within a minute of a notification.
**Neutral**: notifications only behave correctly in the signed app (spec 0001).
