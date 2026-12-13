// The journal as a story (spec 0025, AC-4; spec 0033): events that belong
// together become one item, and what only repeats another event is left out.

import type { Approval, Event } from "@switchyard/protocol";

type FileChange = "added" | "modified" | "deleted" | "renamed";
type Outcome = Approval["status"];

interface At {
  /** The first event's id: stable while the item grows. */
  id: number;
  at: number;
}

export type TimelineItem = At &
  (
    | { kind: "you" | "agent" | "system"; text: string }
    | { kind: "command"; command: string; exitCode: number | null }
    | { kind: "files"; files: { path: string; change: FileChange }[] }
    | {
        kind: "request";
        approvalId: string;
        asks: Approval["kind"];
        summary: string;
        outcome: Outcome;
        message: string | null;
        decidedAt: number | null;
      }
    | { kind: "started"; resumed: boolean }
    | {
        /** A script of the project, from its start to its end. */
        kind: "script";
        runId: string;
        /** Unknown in an old journal. */
        name: string | null;
        setup: boolean;
        how: "running" | "finished" | "failed" | "stopped" | "lost";
        exitCode: number | null;
        why: string | null;
      }
    | {
        kind: "ended";
        how: "finished" | "failed" | "stopped" | "lost";
        /** A run limit ended it. */
        limit: boolean;
        exitCode: number | null;
        /** More about why, such as the last thing it said. */
        why: string | null;
      }
    | { kind: "created"; branch: string }
    | { kind: "merged" | "discarded" }
  );

/** What to show: everything, or one kind of item. */
export type TimelineFilter = "all" | "talk" | "commands" | "files" | "requests";

const FILTERS: Record<Exclude<TimelineFilter, "all">, readonly TimelineItem["kind"][]> = {
  talk: ["you", "agent", "system"],
  commands: ["command", "script"],
  files: ["files"],
  requests: ["request"],
};

export function matches(item: TimelineItem, filter: TimelineFilter): boolean {
  return filter === "all" || FILTERS[filter].includes(item.kind);
}

/** Turn events (ascending by id) into items. */
export function timeline(events: readonly Event[]): TimelineItem[] {
  const items: TimelineItem[] = [];
  const requests = new Map<string, Extract<TimelineItem, { kind: "request" }>>();
  const scripts = new Map<string, Extract<TimelineItem, { kind: "script" }>>();
  for (const e of events) {
    const { id, at } = e;
    switch (e.kind) {
      case "message": {
        const { role, text } = e.payload;
        if (text.trim() !== "") items.push({ id, at, kind: role === "user" ? "you" : role, text: text.trim() });
        break;
      }
      case "command_run":
        items.push({
          id,
          at,
          kind: "command",
          command: e.payload.argv.join(" "),
          exitCode: e.payload.exit_code ?? null,
        });
        break;
      case "file_changed": {
        const { path, change } = e.payload;
        const last = items.at(-1);
        if (last?.kind === "files") {
          const known = last.files.find((f) => f.path === path);
          if (!known) last.files.push({ path, change });
          // Added, then changed, is still a new file.
          else if (known.change !== "added" || change === "deleted") known.change = change;
        } else {
          items.push({ id, at, kind: "files", files: [{ path, change }] });
        }
        break;
      }
      case "approval_requested": {
        const item = {
          id,
          at,
          kind: "request",
          approvalId: e.payload.approval_id,
          asks: e.payload.kind,
          summary: e.payload.summary,
          outcome: "pending",
          message: null,
          decidedAt: null,
        } as const satisfies TimelineItem;
        const request: Extract<TimelineItem, { kind: "request" }> = { ...item };
        requests.set(request.approvalId, request);
        items.push(request);
        break;
      }
      case "approval_decided": {
        const request = requests.get(e.payload.approval_id);
        // Asked before the first event we have: its answer says nothing alone.
        if (!request) break;
        request.outcome = e.payload.status;
        request.message = e.payload.message ?? null;
        request.decidedAt = at;
        break;
      }
      case "run_created": {
        const { kind, resumes_run_id, script } = e.payload;
        if (kind === "agent") {
          items.push({ id, at, kind: "started", resumed: resumes_run_id != null });
          break;
        }
        const item: Extract<TimelineItem, { kind: "script" }> = {
          id,
          at,
          kind: "script",
          runId: e.run_id ?? "",
          name: script ?? null,
          setup: kind === "setup",
          how: "running",
          exitCode: null,
          why: null,
        };
        scripts.set(item.runId, item);
        items.push(item);
        break;
      }
      case "run_status_changed": {
        const { run_id, status, exit_code, end_reason, end_detail } = e.payload;
        if (status === "finished" || status === "failed" || status === "stopped" || status === "lost") {
          const script = scripts.get(run_id);
          if (script) {
            script.how = status;
            script.exitCode = exit_code ?? null;
            script.why = end_detail ?? null;
            break;
          }
          items.push({
            id,
            at,
            kind: "ended",
            how: status,
            limit: end_reason === "limit_exceeded",
            exitCode: exit_code ?? null,
            why: end_detail ?? null,
          });
        }
        break;
      }
      case "workspace_created":
        items.push({ id, at, kind: "created", branch: e.payload.branch });
        break;
      case "workspace_state_changed": {
        const { to } = e.payload;
        if (to === "merged" || to === "discarded") items.push({ id, at, kind: to });
        break;
      }
      // About the project, about bookkeeping, or said again when the run ends.
      case "project_archived":
      case "project_created":
      case "project_setting_changed":
      case "run_limit_exceeded":
      case "run_log_trimmed":
      case "setting_changed":
      case "task_archived":
      case "task_created":
      case "workspace_outcome_set":
        break;
    }
  }
  return items;
}
