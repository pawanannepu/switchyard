import { act, cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Approval, Workspace } from "@switchyard/protocol";
import { strings } from "../../strings.ts";
import { useWorkStore } from "../work/store.ts";
import { InboxScreen } from "./InboxScreen.tsx";
import { useApprovals } from "./store.ts";

const call = vi.hoisted(() => vi.fn<(method: string, params: unknown) => Promise<unknown>>());
vi.mock("../../engine/client.ts", () => ({ engine: { call, on: () => () => undefined } }));
vi.mock("@tanstack/react-router", () => ({
  useNavigate: () => () => Promise.resolve(),
  Link: ({ children }: { children: React.ReactNode }) => <a href="/">{children}</a>,
}));

const t = strings.approvals;

function approval(id: string, at: number, more: Partial<Approval>): Approval {
  return {
    id,
    workspace_id: `ws-${id}`,
    run_id: `run-${id}`,
    kind: "command",
    summary: `npm run ${id}`,
    detail: { command: `npm run ${id}` },
    status: "pending",
    requested_at: at,
    ...more,
  };
}

function workspace(id: string, more: Partial<Workspace>): Workspace {
  return {
    id,
    title: `Task ${id}`,
    project_id: "p1",
    agent_id: "claude",
    agent_options: {},
    status: "needs_approval",
    needs_you: true,
    created_at: 1,
    ...more,
  } as Workspace;
}

function show(approvals: Approval[], more: Workspace[] = []) {
  const all = [...approvals.map((a) => workspace(a.workspace_id, {})), ...more];
  useApprovals.setState({ pending: Object.fromEntries(approvals.map((a) => [a.id, a])) });
  useWorkStore.setState({ workspaces: Object.fromEntries(all.map((w) => [w.id, w])) });
  render(<InboxScreen />);
}

const sent = () => call.mock.calls.filter(([m]) => m === "approval.respond").map(([, p]) => p);
const settle = () => new Promise((r) => setTimeout(r, 650));

describe("InboxScreen", () => {
  beforeEach(() => {
    call.mockReset().mockImplementation((method) => Promise.resolve(method === "event.since" ? { events: [] } : {}));
  });
  afterEach(cleanup);

  it("should list every agent's requests and whoever is stuck, and count them once", () => {
    show(
      [approval("a", 1, {}), approval("b", 2, {})],
      [
        workspace("stuck", { status: "agent_error", detail: "This API key has expired" }),
        workspace("busy", { status: "running", needs_you: false }),
      ],
    );
    expect(screen.getAllByRole("option")).toHaveLength(3);
    expect(screen.getByText(strings.ui.shell.waiting(3))).toBeTruthy();
    expect(screen.getByRole("option", { name: /This API key has expired/ })).toBeTruthy();
  });

  it("should show the whole command, where it runs, why, and what always covers", async () => {
    const command = "npm test -- --run && rm -rf coverage";
    show([
      approval("a", 1, { detail: { command, cwd: "/w/t", reason: "The tests need it", always: "npm test in /w/t" } }),
    ]);
    const detail = screen.getByRole("region");
    expect(within(detail).getByText(command)).toBeTruthy();
    expect(within(detail).getByText(t.runsIn("/w/t"))).toBeTruthy();
    expect(within(detail).getByText("The tests need it")).toBeTruthy();
    expect(within(detail).getByText(t.alwaysCovers("npm test in /w/t"))).toBeTruthy();
    await userEvent.click(within(detail).getByRole("button", { name: t.always }));
    expect(sent()).toEqual([{ approval_id: "a", decision: "approve", always: true }]);
  });

  it("should send a question's answers and never an empty one", async () => {
    const questions = [
      { question: "Which database?", options: [{ label: "SQLite" }, { label: "Postgres" }], custom: true },
      { question: "Which checks?", options: [{ label: "Lint" }, { label: "Tests" }], multiple: true },
    ];
    show([approval("q", 1, { kind: "question", summary: "Which database?", detail: { questions } })]);
    const send = screen.getByRole("button", { name: t.approveKinds.question });
    expect(send).toHaveProperty("disabled", true);
    await userEvent.click(screen.getByRole("radio", { name: "SQLite" }));
    await userEvent.type(screen.getByRole("textbox", { name: t.ownAnswer }), "DuckDB");
    await userEvent.click(screen.getByRole("checkbox", { name: "Lint" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Tests" }));
    await userEvent.click(send);
    expect(sent()).toEqual([{ approval_id: "q", decision: "approve", answers: [["DuckDB"], ["Lint", "Tests"]] }]);
  });

  it("should never answer a request that just slid under your keys", async () => {
    show([approval("a", 1, {}), approval("b", 2, {})]);
    expect(document.activeElement).toBe(screen.getByRole("listbox"));
    await settle();
    act(() => {
      // Someone answered the first one in the agent's terminal.
      useApprovals.setState({ pending: { b: approval("b", 2, {}) } });
      useWorkStore.setState({ workspaces: { "ws-b": workspace("ws-b", {}) } });
    });
    await userEvent.keyboard("a");
    expect(sent()).toEqual([]);
    await settle();
    await userEvent.keyboard("d");
    expect(sent()).toEqual([{ approval_id: "b", decision: "deny" }]);
  });

  it("should show what was answered, by whom and with which words", async () => {
    const a = approval("a", 1, { status: "denied", message: "Use pnpm", decided_at: 2, decided_by_ref: "terminal" });
    call.mockResolvedValue({
      approvals: [{ approval: a, agent_id: "claude", title: "Run the tests", project_id: "p1", project_name: "demo" }],
      has_more: false,
    });
    show([]);
    await userEvent.click(screen.getByRole("radio", { name: t.history }));
    expect(await screen.findByText(t.said("Use pnpm"))).toBeTruthy();
    expect(screen.getByText(t.outcomes.denied)).toBeTruthy();
  });
});
