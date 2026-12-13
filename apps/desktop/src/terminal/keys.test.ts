// The keys agents know and xterm.js doesn't send (spec 0032).

import { beforeEach, describe, expect, it, vi } from "vitest";
import { isCopy, keySequence } from "./keys.ts";

const platform = vi.hoisted(() => ({ mac: true }));
vi.mock("../ui/keymap.ts", () => ({
  get IS_MAC() {
    return platform.mac;
  },
}));

const key = (init: KeyboardEventInit) => new KeyboardEvent("keydown", init);

describe("keys in a terminal", () => {
  beforeEach(() => {
    platform.mac = true;
  });

  it("should make a new line with Shift and Enter, and leave Enter alone", () => {
    expect(keySequence(key({ key: "Enter", shiftKey: true }))).toBe("\u001b\r");
    expect(keySequence(key({ key: "Enter" }))).toBeNull();
    expect(keySequence(key({ key: "Enter", shiftKey: true, ctrlKey: true }))).toBeNull();
  });

  it("should move and delete in a line as everywhere on a Mac", () => {
    const meta = (k: string, more = {}) => keySequence(key({ key: k, metaKey: true, ...more }));
    expect([meta("ArrowLeft"), meta("ArrowRight"), meta("Backspace")]).toEqual(["\u0001", "\u0005", "\u0015"]);
    expect([meta("ArrowLeft", { shiftKey: true }), meta("k"), meta("Enter")]).toEqual([null, null, null]);
    platform.mac = false;
    expect(meta("ArrowLeft")).toBeNull();
  });

  it("should copy with the platform's key and never with the one that interrupts", () => {
    const keys = [
      { key: "c", metaKey: true },
      { key: "C", ctrlKey: true, shiftKey: true },
      { key: "c", ctrlKey: true },
    ].map(key);
    expect(keys.map(isCopy)).toEqual([true, false, false]);
    platform.mac = false;
    expect(keys.map(isCopy)).toEqual([false, true, false]);
  });
});
