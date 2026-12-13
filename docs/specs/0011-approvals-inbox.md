# 0011. Approvals inbox and per project permission mode

**Date**: 2026-12-12
**Status**: In Progress

## Summary

Every permission request from every running agent lands in one inbox: what is asked (a command, a file edit, a URL, an MCP tool), by which agent, in which workspace. You approve or deny from there by keyboard, optionally with a message, and the answer goes back to the agent through its own CLI's hook (spec 0003's approval machinery). Each project picks a default permission mode, which the agent gets at launch. Decided in one pass; choices marked **Assumed** are the recommended option.

**Changed by specs 0032 and 0033**: the screen is **Needs you** and lists everything that waits for you, not requests alone: questions you answer in place, errors, failures and interrupted agents too. A request shows why it is made, what "always allow" would cover and what led up to it, and decided ones stay readable (spec 0032, AC-12 to AC-15; spec 0033, AC-15). The banner of AC-5 is the bar at the bottom of the workspace (spec 0033, AC-17).

## Requirements

- **AC-1**: The Approvals screen lists pending approvals oldest first with the agent, workspace title, project, kind, summary and the detail (command with its folder, a file edit's diff, a URL, an MCP server and tool with input). New requests appear live (`approval.requested`), answered ones leave (`approval.decided`).
- **AC-2**: Keyboard: `j` and `k` (or arrows) move, `a` approves, `d` denies, `m` focuses a message box (sent with the next decision), Enter opens the workspace. Every action also has a button and a palette command. The sidebar shows the pending count.
- **AC-3**: The answer reaches the agent through its official CLI: the held hook replies (Claude Code: the `PermissionRequest` decision JSON). An approval answered in the agent's own terminal shows as decided there.
- **AC-4**: Project setting `approvals.default_mode` (`default`, `acceptEdits`, `plan`, `bypassPermissions`; **Assumed** default `default`) is passed to each launch as the agent option `permission_mode` unless the task set its own. Project setting `approvals.route` (`inbox` default, or `terminal`) becomes the agent option `approvals`; with `terminal` the agent asks in its own terminal only.
- **AC-5**: The workspace screen shows a banner for its pending approvals with Approve and Deny.

## Decision

The inbox is a UI over spec 0003's `approval.list` and `approval.respond`; the engine change is only the launch defaults in its launch hooks. Adapters read the generic options `permission_mode` and `approvals` and map them to their CLI.

## Build plan

1. Launch hooks merge `approvals.default_mode` and `approvals.route` into the agent options. (AC-4)
2. Approvals store (list on connect, live updates), the inbox screen with keyboard, sidebar count, palette commands. (AC-1, AC-2, AC-3)
3. Workspace banner; project settings section. (AC-4, AC-5)

## Consequences

**Positive**: one place to unblock every agent.
**Negative**: `bypassPermissions` skips every prompt; the settings screen says so.
