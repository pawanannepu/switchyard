// What a workspace's status means to you (spec 0032, AC-3). The engine says
// which workspaces need you; the board, the sidebar, the status bar and the
// inbox all count with the functions here, so they can't disagree.

import type { DisplayStatus, Workspace } from "@switchyard/protocol";

/** What a workspace wants from you, most urgent first. */
export const GROUPS = ["attention", "active", "done", "closed"] as const;
/** One of {@link GROUPS}. */
export type Group = (typeof GROUPS)[number];

const GROUP_OF: Record<DisplayStatus, Group> = {
  needs_approval: "attention",
  needs_answer: "attention",
  agent_error: "attention",
  waiting_input: "attention",
  failed: "attention",
  lost: "attention",
  queued: "active",
  preparing: "active",
  starting: "active",
  running: "active",
  paused: "active",
  turn_done: "done",
  finished: "done",
  stopped: "done",
  idle: "done",
  merged: "closed",
  discarded: "closed",
};

/** Sorts statuses by what they want from you, most urgent first. */
export function compareStatus(a: DisplayStatus, b: DisplayStatus): number {
  const rank = (s: DisplayStatus) => GROUPS.indexOf(GROUP_OF[s]) + (s === "discarded" ? 1 : 0);
  return rank(a) - rank(b);
}

/** The agent can't go on without you. */
export function needsYou(ws: Workspace): boolean {
  // An engine from before 1.5 doesn't say, so its status has to.
  return ws.needs_you ?? GROUP_OF[ws.status] === "attention";
}

/**
 * News you haven't seen. An agent that needs you says so with its sign
 * already, so only the others get a dot for it.
 */
export function hasNews(ws: Workspace): boolean {
  return ws.attention_at != null && !needsYou(ws);
}

/** Which board group a workspace sits in. */
export function groupOf(ws: Workspace): Group {
  if (needsYou(ws)) return "attention";
  const group = GROUP_OF[ws.status];
  // It failed and you have seen it: nothing is left to do about it.
  return group === "attention" ? "closed" : group;
}

/** How many workspaces there are of each kind. */
export interface Counts {
  /** Neither merged nor discarded. */
  open: number;
  needsYou: number;
  running: number;
  queued: number;
}

/** Count workspaces, of one project or of all. */
export function countWorkspaces(workspaces: Iterable<Workspace>, projectId?: string): Counts {
  const counts: Counts = { open: 0, needsYou: 0, running: 0, queued: 0 };
  for (const ws of workspaces) {
    if (projectId !== undefined && ws.project_id !== projectId) continue;
    if (groupOf(ws) !== "closed") counts.open += 1;
    if (needsYou(ws)) counts.needsYou += 1;
    if (ws.status === "running" || ws.status === "starting") counts.running += 1;
    if (ws.status === "queued") counts.queued += 1;
  }
  return counts;
}
