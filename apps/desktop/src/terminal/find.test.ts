import { describe, expect, it, vi } from "vitest";
import { MAX_MATCHES, findAll, showMatch } from "./find.ts";
import { terminalWith } from "./testTerminal.ts";

describe("finding text in a terminal", () => {
  it("should find every place, in any case, from top to bottom", async () => {
    const term = await terminalWith("Error: one\nfine\nan ERROR and an error");
    expect(findAll(term, "error")).toEqual([
      { row: 0, col: 0, length: 5 },
      { row: 2, col: 3, length: 5 },
      { row: 2, col: 16, length: 5 },
    ]);
  });

  it("should find text that runs over the end of a row", async () => {
    const term = await terminalWith("0123456789needle", 13);
    expect(findAll(term, "needle")).toEqual([{ row: 0, col: 10, length: 6 }]);
  });

  it("should count cells, not characters, where characters are wide", async () => {
    const term = await terminalWith("日本語 done");
    expect(findAll(term, "本語")).toEqual([{ row: 0, col: 2, length: 3 }]);
    expect(findAll(term, "done")).toEqual([{ row: 0, col: 7, length: 4 }]);
  });

  it("should find nothing for nothing, and stop at some point", async () => {
    const term = await terminalWith("aaaaaaaaaaaaaaaaaaaa\n".repeat(80), 40, 10);
    expect(findAll(term, "  ")).toEqual([]);
    expect(findAll(term, "a")).toHaveLength(MAX_MATCHES);
  });

  it("should select a match and scroll to it only when it is out of sight", async () => {
    const term = await terminalWith(`first\n${"more\n".repeat(50)}last`);
    // Selecting needs a terminal on a page.
    const select = vi.spyOn(term, "select").mockImplementation(() => undefined);
    const [first] = findAll(term, "first");
    const [last] = findAll(term, "last");
    const bottom = term.buffer.active.viewportY;
    if (!first || !last) throw new Error("both are there");
    showMatch(term, last);
    expect(term.buffer.active.viewportY).toBe(bottom);
    showMatch(term, first);
    expect(select).toHaveBeenLastCalledWith(0, 0, 5);
    expect(term.buffer.active.viewportY).toBe(0);
  });
});
