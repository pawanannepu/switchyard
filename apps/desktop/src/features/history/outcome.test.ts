import { describe, expect, it } from "vitest";
import type { TaskHitInfo, Workspace } from "@switchyard/protocol";
import { describeOutcomes, outcomes } from "./outcome.ts";

const hit = (workspaces: number, open: number, merged: number) =>
  ({ task: { id: "t" }, workspaces, open_workspaces: open, merged_workspaces: merged }) as TaskHitInfo;
const workspace = (status: string, state = "ready", task_id = "t") => ({ task_id, state, status }) as Workspace;

describe("a task's outcome", () => {
  it("should name what became of its only workspace", () => {
    expect(describeOutcomes(outcomes(hit(1, 0, 1), []))).toBe("Merged");
    expect(describeOutcomes(outcomes(hit(1, 0, 0), []))).toBe("Discarded");
    expect(describeOutcomes(outcomes(hit(1, 1, 0), [workspace("running")]))).toBe("Working");
  });

  it("should put what needs you first, and count the rest", () => {
    const known = [
      workspace("turn_done"),
      workspace("needs_approval"),
      workspace("running", "ready", "another task"),
      // It was merged after the engine counted: the next search says so.
      workspace("merged", "merged"),
    ];
    const statuses = outcomes(hit(5, 2, 1), known);
    expect(statuses).toEqual(["needs_approval", "turn_done", "merged", "discarded", "discarded"]);
    expect(describeOutcomes(statuses)).toBe("5 workspaces: 1 needs approval, 1 your turn, 1 merged, 2 discarded");
  });

  it("should name a status once when all share it", () => {
    expect(describeOutcomes(outcomes(hit(2, 0, 2), []))).toBe("2 workspaces · Merged");
  });

  it("should say nothing about workspaces it doesn't know", () => {
    expect(describeOutcomes(outcomes(hit(1, 1, 0), []))).toBe("");
  });
});
