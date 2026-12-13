// What became of a task (spec 0025, spec 0033): the status of each of its
// workspaces, the one that matters most first.

import type { DisplayStatus, TaskHitInfo, Workspace } from "@switchyard/protocol";
import { strings } from "../../strings.ts";
import { compareStatus } from "../work/status.ts";

const t = strings.work.history;

/**
 * Those still open say themselves how they are, as it changes; the engine
 * counted the others. `workspaces` are all that the page knows.
 */
export function outcomes(hit: TaskHitInfo, workspaces: Iterable<Workspace>): DisplayStatus[] {
  const statuses: DisplayStatus[] = [];
  for (const ws of workspaces) {
    const open = ws.state === "preparing" || ws.state === "ready";
    if (open && ws.task_id === hit.task.id) statuses.push(ws.status);
  }
  const discarded = hit.workspaces - hit.open_workspaces - hit.merged_workspaces;
  for (let i = 0; i < hit.merged_workspaces; i += 1) statuses.push("merged");
  for (let i = 0; i < discarded; i += 1) statuses.push("discarded");
  return statuses.sort(compareStatus);
}

/** The statuses in words: "Merged", or "3 workspaces: 1 merged, 2 discarded". */
export function describeOutcomes(statuses: readonly DisplayStatus[]): string {
  const [first] = statuses;
  if (first === undefined) return "";
  if (statuses.length === 1) return strings.ui.status[first];
  const counts = new Map<DisplayStatus, number>();
  for (const s of statuses) counts.set(s, (counts.get(s) ?? 0) + 1);
  if (counts.size === 1) return t.severalAlike(statuses.length, strings.ui.status[first]);
  const parts = [...counts].map(([status, n]) => `${String(n)} ${strings.ui.status[status].toLowerCase()}`);
  return t.several(statuses.length, parts.join(", "));
}
