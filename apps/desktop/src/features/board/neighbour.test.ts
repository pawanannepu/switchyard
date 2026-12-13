import { describe, expect, it } from "vitest";
import { neighbour } from "./neighbour.ts";

// Three columns: two cards, none, three cards (one of them low).
const places = [
  { left: 0, top: 0 },
  { left: 0, top: 120 },
  { left: 600, top: 0 },
  { left: 600, top: 100 },
  { left: 600, top: 260 },
];

describe("neighbour", () => {
  it("should walk down a column and stop at its end", () => {
    expect(neighbour(places, 0, "down")).toBe(1);
    expect(neighbour(places, 2, "down")).toBe(3);
    expect(neighbour(places, 4, "down")).toBeNull();
    expect(neighbour(places, 3, "up")).toBe(2);
  });

  it("should go to the nearest card of the next column, past an empty one", () => {
    expect(neighbour(places, 1, "right")).toBe(3);
    expect(neighbour(places, 4, "left")).toBe(1);
    expect(neighbour(places, 0, "left")).toBeNull();
  });

  it("should have nowhere to go from nothing", () => {
    expect(neighbour([], 0, "down")).toBeNull();
  });
});
