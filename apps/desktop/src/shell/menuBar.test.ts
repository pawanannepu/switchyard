// What the Mac's menu bar offers (spec 0033).

import { describe, expect, it, vi } from "vitest";
import type { Command } from "../ui/index.ts";
import { menuItems } from "./menuBar.ts";

vi.mock("../engine/client.ts", () => ({ engine: { on: vi.fn() } }));

const command = (id: string, more: Partial<Command> = {}): [string, Command] => [
  id,
  { id, title: id, group: "view", run: () => {}, ...more },
];

describe("the menu bar", () => {
  it("offers what the page can do, by the name it has now", () => {
    const commands = new Map([
      command("nav.home"),
      command("view.sidebar", { menuTitle: "Show Sidebar" }),
      command("open.ws-1"),
    ]);
    expect(menuItems(commands, false)).toEqual([
      { id: "view.sidebar", title: "Show Sidebar" },
      { id: "nav.home", title: null },
    ]);
  });

  it("offers nothing while a dialog waits for you", () => {
    expect(menuItems(new Map([command("nav.home")]), true)).toEqual([]);
  });

  it("knows only commands that the page has somewhere", () => {
    const sources = Object.values(
      import.meta.glob<string>(["../**/*.tsx"], { query: "?raw", import: "default", eager: true }),
    ).join("\n");
    const every = menuItems(
      new Map(
        [...sources.matchAll(/\bid: "([a-z-]+\.[a-z-]+)"/g)].flatMap(([, id]) =>
          id === undefined ? [] : [command(id)],
        ),
      ),
      false,
    );
    expect(every).toHaveLength(26);
  });
});
