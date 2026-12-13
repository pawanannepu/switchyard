// The message box (spec 0032; spec 0033).

import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { DisplayStatus, Workspace } from "@switchyard/protocol";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../../strings.ts";
import { Composer, composerState } from "./Composer.tsx";

const call = vi.hoisted(() => vi.fn<(method: string, params: unknown) => Promise<unknown>>());
vi.mock("../../engine/client.ts", () => ({ engine: { call, on: () => () => undefined } }));

const c = strings.work.workspace.compose;
const ws = (status: DisplayStatus, more: Partial<Workspace> = {}) =>
  ({ id: "w", status, live_run_id: "r", pending_approvals: 0, ...more }) as Workspace;

function box(workspace: Workspace) {
  const onSent = vi.fn();
  const view = render(<Composer ws={workspace} agent="Claude" focusKey={0} onSent={onSent} />);
  return { onSent, ...view, field: screen.getByRole<HTMLTextAreaElement>("textbox") };
}
const sent = () => call.mock.calls.map(([method, params]) => [method, params]);

describe("what the message box says", () => {
  it("should name the reason when a message can't go out", () => {
    const blocked = (status: DisplayStatus, more?: Partial<Workspace>) =>
      composerState(ws(status, more), "Claude").blocked;
    expect(blocked("needs_approval", { pending_approvals: 1 })).toBe(c.answerFirst);
    // A question only its own terminal can take.
    expect(blocked("needs_answer")).toBe(c.answerThere("Claude"));
    expect([blocked("starting"), blocked("paused"), blocked("queued"), blocked("preparing")]).toEqual([
      c.notReady("Claude"),
      c.paused("Claude"),
      c.queued,
      c.preparing,
    ]);
    expect([blocked("running"), blocked("turn_done"), blocked("agent_error"), blocked("failed")]).toEqual([
      null,
      null,
      null,
      null,
    ]);
  });

  it("should say what a message does", () => {
    const says = (status: DisplayStatus, more?: Partial<Workspace>) =>
      composerState(ws(status, more), "Claude").placeholder;
    const ended = (resumable: boolean) => ({ live_run_id: null, latest_run: { resumable } }) as Partial<Workspace>;
    expect(says("running")).toBe(c.queue("Claude"));
    expect(says("turn_done")).toBe(c.next("Claude"));
    expect(says("stopped", ended(true))).toBe(c.resume("Claude"));
    expect(says("stopped", ended(false))).toBe(c.fresh("Claude"));
  });
});

describe("the message box", () => {
  beforeEach(() => {
    call.mockReset().mockResolvedValue({ started: false });
  });
  afterEach(cleanup);

  it("should send with Enter, and make a new line with Shift and Enter", async () => {
    const user = userEvent.setup();
    const { field, onSent } = box(ws("turn_done"));
    expect(document.activeElement).toBe(field);
    await user.type(field, "one{Shift>}{Enter}{/Shift}two{Enter}");
    expect(sent()).toEqual([["workspace.follow_up", { workspace_id: "w", text: "one\ntwo" }]]);
    await waitFor(() => {
      expect(field.value).toBe("");
    });
    expect(onSent).toHaveBeenCalledOnce();
  });

  it("should not send while a word is being composed, or nothing but blanks", async () => {
    const user = userEvent.setup();
    const { field } = box(ws("turn_done", { id: "w1" }));
    await user.type(field, "  ");
    fireEvent.keyDown(field, { key: "Enter" });
    await user.type(field, "nihongo");
    fireEvent.keyDown(field, { key: "Enter", isComposing: true });
    expect(sent()).toEqual([]);
  });

  it("should keep what you wrote while the agent can't have it, and when you leave", async () => {
    const user = userEvent.setup();
    const { field, unmount } = box(ws("needs_approval", { pending_approvals: 1 }));
    await user.type(field, "use pnpm{Enter}");
    expect(sent()).toEqual([]);
    expect(screen.getByText(c.answerFirst)).toBeDefined();
    unmount();
    expect(box(ws("turn_done")).field.value).toBe("use pnpm");
  });

  it("should keep what you wrote when sending fails", async () => {
    call.mockRejectedValue(new Error("the agent is gone"));
    const user = userEvent.setup();
    const { field, onSent } = box(ws("turn_done", { id: "w2" }));
    await user.type(field, "hello{Enter}");
    await waitFor(() => {
      expect(call).toHaveBeenCalledOnce();
    });
    expect(field.value).toBe("hello");
    expect(onSent).not.toHaveBeenCalled();
  });
});
