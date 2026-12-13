// What a card may be answered from without opening it (spec 0033).

import { describe, expect, it, vi } from "vitest";
import type { Ask } from "../approvals/ask.ts";
import { oneClickChoices, readsInFull } from "./QuickActions.tsx";

vi.mock("../../engine/client.ts", () => ({ engine: { call: vi.fn(), on: () => () => undefined } }));

const ask = (body: unknown) => ({ body }) as Ask;
const question = (labels: string[], more = {}) => ({
  question: "Which?",
  options: labels.map((label) => ({ label })),
  multiple: false,
  custom: false,
  ...more,
});
const choices = (...questions: unknown[]) => oneClickChoices(ask({ kind: "question", questions }));

describe("a card", () => {
  it("should offer a question's answers only when one click is the whole answer", () => {
    expect(choices(question(["Yes", "No"], { custom: true }))).toEqual({ labels: ["Yes", "No"], custom: true });
    expect(choices(question(["Yes"]), question(["No"]))).toBeNull();
    expect(choices(question(["a", "b"], { multiple: true }))).toBeNull();
    expect(choices(question(["a", "b", "c", "d"]))).toBeNull();
    expect(choices(question(["An answer too long to be a button on a card", "No"]))).toBeNull();
    expect(choices(question([]))).toBeNull();
    expect(oneClickChoices(ask({ kind: "command", command: "ls" }))).toBeNull();
  });

  it("should offer Approve only for what it shows in full", () => {
    expect(readsInFull(ask({ kind: "command", command: "npm test" }))).toBe(true);
    expect(readsInFull(ask({ kind: "command", command: "npm test\nrm -rf ~" }))).toBe(false);
    expect(readsInFull(ask({ kind: "command", command: `echo ${"x".repeat(200)}` }))).toBe(false);
    expect(readsInFull(ask({ kind: "fetch", url: "https://a.dev" }))).toBe(true);
    for (const kind of ["file_edit", "plan", "mcp_tool", "other"]) expect(readsInFull(ask({ kind }))).toBe(false);
  });
});
