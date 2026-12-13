import { describe, expect, it } from "vitest";
import type { Approval } from "@switchyard/protocol";
import { answersOf, readAsk } from "./ask.ts";

const ask = (kind: Approval["kind"], detail: unknown) => readAsk({ kind, summary: "Summary", detail } as Approval);

describe("readAsk", () => {
  it("should fall back to the summary when an agent sends nonsense", () => {
    for (const detail of [null, "text", [], { command: 5 }, { command: "  " }]) {
      expect(ask("command", detail).body).toEqual({ kind: "command", command: "Summary", cwd: null });
    }
    expect(ask("question", { questions: "no" }).body).toEqual({ kind: "question", questions: [] });
  });

  it("should let you type when a question offers nothing to pick", () => {
    const { body } = ask("question", { questions: [{ question: "Name?" }] });
    expect(body.kind === "question" && body.questions[0]?.custom).toBe(true);
  });
});

describe("answersOf", () => {
  const { body } = ask("question", { questions: [{ question: "One?", options: [{ label: "Yes" }] }] });
  const questions = body.kind === "question" ? body.questions : [];

  it("should wait for every question", () => {
    expect(answersOf(questions, [{ picked: [], typed: " " }])).toBeNull();
    expect(answersOf([], [])).toBeNull();
    expect(answersOf(questions, [{ picked: ["Yes"], typed: "" }])).toEqual([["Yes"]]);
  });
});
