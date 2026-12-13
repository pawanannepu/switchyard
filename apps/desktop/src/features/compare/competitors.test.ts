import { describe, expect, it, vi } from "vitest";
import type { AgentInfo, Workspace } from "@switchyard/protocol";
import { competitors } from "./competitors.ts";

vi.mock("../../engine/client.ts", () => ({ engine: { call: vi.fn(), on: () => () => undefined } }));

const agents = [
  { id: "claude", display_name: "Claude Code" },
  { id: "codex", display_name: "Codex" },
] as AgentInfo[];
const workspace = (id: string, agent_id: string, model?: string) =>
  ({ id, agent_id, agent_options: model ? { model } : {} }) as unknown as Workspace;

describe("agents on one task", () => {
  it("should be numbered only when neither agent nor model tells them apart", () => {
    const names = competitors(
      [
        workspace("a", "claude"),
        workspace("b", "codex"),
        workspace("c", "claude", "opus"),
        workspace("d", "claude"),
        workspace("e", "claude"),
      ],
      agents,
    );
    expect(names.map((n) => [n.id, n.name, n.model])).toEqual([
      ["a", "Claude Code 1", null],
      ["b", "Codex", null],
      ["c", "Claude Code", "opus"],
      ["d", "Claude Code 2", null],
      ["e", "Claude Code 3", null],
    ]);
  });
});
