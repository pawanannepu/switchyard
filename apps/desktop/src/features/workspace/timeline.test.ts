import { describe, expect, it } from "vitest";
import type { Event } from "@switchyard/protocol";
import { matches, timeline } from "./timeline.ts";

let next = 1;
function event(kind: string, payload: unknown, run?: string): Event {
  const id = next++;
  return { id, at: id * 1000, kind, payload, actor: "engine", run_id: run } as unknown as Event;
}

describe("timeline", () => {
  it("should tell a request and its answer as one thing", () => {
    const [item, ...rest] = timeline([
      event("approval_requested", { approval_id: "a", kind: "command", summary: "npm test" }),
      event("message", { role: "agent", text: "Waiting" }),
      event("approval_decided", { approval_id: "a", status: "denied", message: "Use pnpm", decided_by: "user" }),
      event("approval_decided", { approval_id: "from-before", status: "approved" }),
    ]);
    expect(item).toMatchObject({ kind: "request", summary: "npm test", outcome: "denied", message: "Use pnpm" });
    expect(item?.kind === "request" && item.decidedAt).toBeGreaterThan(item?.at ?? 0);
    expect(rest.map((i) => i.kind)).toEqual(["agent"]);
  });

  it("should count files changed in a row once each", () => {
    const items = timeline([
      event("file_changed", { path: "a.ts", change: "added" }),
      event("file_changed", { path: "a.ts", change: "modified" }),
      event("file_changed", { path: "b.ts", change: "modified" }),
      event("command_run", { argv: ["npm", "test"], exit_code: 1 }),
      event("file_changed", { path: "a.ts", change: "modified" }),
    ]);
    expect(items).toMatchObject([
      {
        kind: "files",
        files: [
          { path: "a.ts", change: "added" },
          { path: "b.ts", change: "modified" },
        ],
      },
      { kind: "command", command: "npm test", exitCode: 1 },
      { kind: "files", files: [{ path: "a.ts", change: "modified" }] },
    ]);
  });

  it("should tell a script apart from the agent, from its start to its end", () => {
    const status = (run_id: string, to: string, more = {}) =>
      event("run_status_changed", { status: to, run_id, workspace_id: "w", ...more }, run_id);
    const items = timeline([
      event("run_created", { kind: "agent", status: "queued" }, "agent"),
      event("run_created", { kind: "run_script", status: "queued", script: "test" }, "script"),
      event("run_created", { kind: "run_script", status: "queued" }, "dev"),
      status("script", "running"),
      status("script", "failed", { exit_code: 1, end_detail: "1 test failed" }),
      status("agent", "finished", { exit_code: 0 }),
    ]);
    expect(items).toMatchObject([
      { kind: "started" },
      { kind: "script", name: "test", setup: false, how: "failed", exitCode: 1, why: "1 test failed" },
      { kind: "script", name: null, how: "running" },
      { kind: "ended", how: "finished" },
    ]);
    expect(items.filter((i) => matches(i, "commands"))).toHaveLength(2);
  });

  it("should leave out what other events already say", () => {
    const status = (from: string, to: string, more = {}) =>
      event("run_status_changed", { from, status: to, run_id: "r", workspace_id: "w", ...more });
    const items = timeline([
      event("run_created", { kind: "agent", status: "queued", resumes_run_id: "before" }),
      status("queued", "starting"),
      status("starting", "running"),
      status("running", "waiting_input"),
      event("message", { role: "user", text: "  \n" }),
      status("waiting_input", "failed", { exit_code: 2, end_reason: "exited", end_detail: "error: no such model" }),
      event("run_limit_exceeded", { run_id: "r", limit: "idle", threshold: 1, observed: 2 }),
      status("running", "failed", { end_reason: "limit_exceeded", end_detail: "No output for 30 min" }),
    ]);
    expect(items).toMatchObject([
      { kind: "started", resumed: true },
      { kind: "ended", how: "failed", limit: false, exitCode: 2, why: "error: no such model" },
      { kind: "ended", how: "failed", limit: true, exitCode: null, why: "No output for 30 min" },
    ]);
  });

  it("should filter by kind", () => {
    const items = timeline([
      event("message", { role: "user", text: "Go" }),
      event("command_run", { argv: ["ls"] }),
      event("message", { role: "agent", text: "Done" }),
    ]);
    expect(items.filter((i) => matches(i, "talk"))).toHaveLength(2);
    expect(items.filter((i) => matches(i, "commands"))).toHaveLength(1);
    expect(items.filter((i) => matches(i, "all"))).toHaveLength(3);
  });
});
