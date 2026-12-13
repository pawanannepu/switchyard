import { describe, expect, it, vi } from "vitest";
import type { TimelineItem } from "../workspace/timeline.ts";
import { before } from "./LedUp.tsx";

vi.mock("../../engine/client.ts", () => ({ engine: { call: vi.fn(), on: () => () => undefined } }));

let id = 0;
const item = (kind: string, more = {}) => ({ id: ++id, at: id, kind, ...more }) as unknown as TimelineItem;

describe("what led up to a request", () => {
  const items = [
    item("created", { branch: "b" }),
    item("started", { resumed: false }),
    item("you", { text: "Add a timer" }),
    ...[1, 2, 3, 4, 5].map((n) => item("agent", { text: `step ${String(n)}` })),
    item("request", { approvalId: "a" }),
    item("agent", { text: "after" }),
  ];
  const texts = (list: TimelineItem[]) => list.map((i) => ("text" in i ? i.text : i.kind));

  it("should be the last few things before it, and none after", () => {
    expect(texts(before(items, "a"))).toEqual(["step 1", "step 2", "step 3", "step 4", "step 5"]);
  });

  it("should be the latest things when the agent asked nothing, or asked too long ago", () => {
    expect(texts(before(items, null))).toEqual(["step 3", "step 4", "step 5", "request", "after"]);
    expect(texts(before(items, "long gone")).at(-1)).toBe("after");
  });
});
