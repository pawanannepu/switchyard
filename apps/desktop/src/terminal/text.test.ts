import { describe, expect, it } from "vitest";
import { terminalWith } from "./testTerminal.ts";
import { lastUsedRow, textOf, widestLine } from "./text.ts";

describe("a terminal's text", () => {
  it("should know the cell of each character", async () => {
    const { text, cells } = textOf(await terminalWith("a日b", 8), 0, 0);
    expect(text.trimEnd()).toBe("a日b");
    expect(cells.slice(0, 3)).toEqual([
      { x: 1, y: 1 },
      { x: 2, y: 1 },
      { x: 4, y: 1 },
    ]);
  });

  it("should say how much room it needs", async () => {
    expect(widestLine(await terminalWith("one\nfour\nsix six"))).toBe(7);
    expect(widestLine(await terminalWith("x".repeat(30), 20))).toBe(20);
    expect(widestLine(await terminalWith(""))).toBe(0);
  });

  it("should say where its last line is", async () => {
    expect(lastUsedRow(await terminalWith("one\n\nthree\n\n\n"))).toBe(2);
    expect(lastUsedRow(await terminalWith(""))).toBe(-1);
  });
});
