// What the command palette lists, and in which order (spec 0006, AC-6).

import { describe, expect, it } from "vitest";
import { find, fuzzyScore, type Command } from "./commands.tsx";

const command = (id: string, group: Command["group"], title: string, more: Partial<Command> = {}): Command => ({
  id,
  group,
  title,
  run: () => {},
  ...more,
});
const ids = (list: readonly Command[]) => list.map((c) => c.id);

describe("the palette before you type", () => {
  it("lists workspaces first, those that need you at the top, without the one you are in", () => {
    const list = [
      command("nav.home", "navigation", "Board"),
      command("open.a", "open", "Notes", { rank: () => 1 }),
      command("open.b", "open", "Timer", { rank: () => 0 }),
      command("open.here", "open", "Settings", { rank: () => null }),
      command("ws.merge", "workspace", "Merge"),
    ];
    expect(ids(find(list, ""))).toEqual(["open.b", "open.a", "ws.merge", "nav.home"]);
  });

  it("keeps the order commands were registered in, and leaves out hidden ones", () => {
    const list = [
      command("nav.b", "navigation", "B"),
      command("nav.a", "navigation", "A"),
      command("board.open-1", "open", "First", { hidden: true }),
    ];
    expect(ids(find(list, " "))).toEqual(["nav.b", "nav.a"]);
  });
});

describe("searching the palette", () => {
  it("finds by title, by other words and by group, best match first", () => {
    const list = [
      command("open.a", "open", "Make the notes list fast", { keywords: "switchyard/notes codex daydesk" }),
      command("nav.history", "navigation", "History"),
      command("task.new", "task", "New task"),
    ];
    expect(ids(find(list, "hist"))[0]).toBe("nav.history");
    expect(ids(find(list, "codex"))).toContain("open.a");
    expect(ids(find(list, "new"))[0]).toBe("task.new");
    expect(find(list, "zzz")).toEqual([]);
  });

  it("finds the workspace you are in too", () => {
    expect(ids(find([command("open.here", "open", "Timer", { rank: () => null })], "timer"))).toEqual(["open.here"]);
  });

  it("scores a run of letters above scattered ones", () => {
    expect(fuzzyScore("brd", "Board")).toBeGreaterThan(-1);
    expect(fuzzyScore("boa", "Board")).toBeGreaterThan(fuzzyScore("brd", "Board"));
    expect(fuzzyScore("xyz", "Board")).toBe(-1);
  });
});
