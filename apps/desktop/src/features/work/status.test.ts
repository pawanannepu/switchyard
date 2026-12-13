import { describe, expect, it } from "vitest";
import type { DisplayStatus, Workspace } from "@switchyard/protocol";
import { countWorkspaces, groupOf, needsYou } from "./status.ts";

function ws(status: DisplayStatus, more: Partial<Workspace> = {}): Workspace {
  return { id: status, project_id: "p1", status, ...more } as Workspace;
}

describe("workspace status", () => {
  it("should follow the engine on what needs you", () => {
    expect(needsYou(ws("running", { needs_you: true }))).toBe(true);
    expect(needsYou(ws("failed", { needs_you: false }))).toBe(false);
    expect(groupOf(ws("failed", { needs_you: false }))).toBe("closed");
  });

  it("should not call unread news a need", () => {
    const working = ws("running", { needs_you: false, attention_at: 5 });
    const done = ws("turn_done", { needs_you: false, attention_at: 5 });
    expect([groupOf(working), groupOf(done)]).toEqual(["active", "done"]);
  });

  it("should judge by status when the engine is too old to say", () => {
    expect(needsYou(ws("waiting_input"))).toBe(true);
    expect(needsYou(ws("running"))).toBe(false);
  });

  it("should give the board, the sidebar and the status bar the same number", () => {
    const all = [
      ws("needs_approval", { needs_you: true }),
      ws("agent_error", { needs_you: true, project_id: "p2" }),
      ws("running", { needs_you: false, attention_at: 5 }),
      ws("turn_done", { needs_you: false, attention_at: 5 }),
      ws("queued", { needs_you: false }),
      ws("merged", { needs_you: false }),
    ];
    const total = countWorkspaces(all);
    expect(total).toEqual({ open: 5, needsYou: 2, running: 1, queued: 1 });
    expect(all.filter((w) => groupOf(w) === "attention")).toHaveLength(total.needsYou);
    expect(countWorkspaces(all, "p1").needsYou + countWorkspaces(all, "p2").needsYou).toBe(total.needsYou);
  });
});
