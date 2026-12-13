// Global shortcuts (spec 0006, AC-7).

import { afterEach, describe, expect, it, vi } from "vitest";
import { IS_MAC, ariaShortcut, bind, matchesChord, sayShortcut } from "./keymap.ts";
import { dialogOpened } from "./modal.ts";

const mod = IS_MAC ? { metaKey: true } : { ctrlKey: true };
const key = (init: KeyboardEventInit) => new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });

const offs: (() => void)[] = [];
afterEach(() => {
  for (const off of offs.splice(0)) off();
  document.body.replaceChildren();
});

const on = (shortcut: string, whileTyping = false) => {
  const run = vi.fn();
  offs.push(bind({ shortcut, run, whileTyping }));
  return run;
};

describe("a shortcut", () => {
  it("is said in words, for someone who doesn't see its keys", () => {
    const command = IS_MAC ? "Command" : "Control";
    expect(sayShortcut("mod+shift+o")).toBe(`${command} Shift O`);
    expect(sayShortcut("g b")).toBe("G then B");
    expect(sayShortcut("mod+.")).toBe(`${command} period`);
    expect(ariaShortcut("mod+shift+o")).toBe(`${IS_MAC ? "Meta" : "Control"}+Shift+O`);
  });

  it("needs exactly its modifiers", () => {
    expect(matchesChord("mod+k", key({ key: "k", ...mod }))).toBe(true);
    expect(matchesChord("mod+k", key({ key: "K", ...mod }))).toBe(true);
    expect(matchesChord("mod+k", key({ key: "k" }))).toBe(false);
    expect(matchesChord("mod+k", key({ key: "k", shiftKey: true, ...mod }))).toBe(false);
    expect(matchesChord("mod+k", key({ key: "k", altKey: true, ...mod }))).toBe(false);
  });

  it("is the same key when Shift changes what it types", () => {
    const next = { code: "BracketRight", shiftKey: true, ...mod };
    expect(matchesChord("mod+shift+]", key({ key: "}", ...next }))).toBe(true);
    expect(matchesChord("mod+shift+]", key({ key: "]", ...next }))).toBe(true);
    expect(matchesChord("mod+shift+[", key({ key: "}", ...next }))).toBe(false);
  });

  it("is where it always is on a keyboard without Latin letters", () => {
    expect(matchesChord("mod+k", key({ key: "л", code: "KeyK", ...mod }))).toBe(true);
    // Dvorak: the key in the place of "k" types "t", and "t" is what you mean.
    expect(matchesChord("mod+k", key({ key: "t", code: "KeyK", ...mod }))).toBe(false);
  });

  it("can be two keys after each other", () => {
    const run = on("g b");
    document.body.dispatchEvent(key({ key: "g" }));
    document.body.dispatchEvent(key({ key: "b" }));
    expect(run).toHaveBeenCalledTimes(1);
    document.body.dispatchEvent(key({ key: "b" }));
    expect(run).toHaveBeenCalledTimes(1);
  });

  it("leaves plain keys to a text field", () => {
    const [plain, command] = [on("a"), on("mod+j", true)];
    const field = document.body.appendChild(document.createElement("textarea"));
    field.dispatchEvent(key({ key: "a" }));
    field.dispatchEvent(key({ key: "j", ...mod }));
    expect(plain).not.toHaveBeenCalled();
    expect(command).toHaveBeenCalledTimes(1);
  });

  it("does nothing behind an open dialog", () => {
    // "a" approves on the Needs you page; it must not while a dialog asks something else.
    const run = on("a");
    const closed = dialogOpened();
    document.body.dispatchEvent(key({ key: "a" }));
    expect(run).not.toHaveBeenCalled();
    closed();
    document.body.dispatchEvent(key({ key: "a" }));
    expect(run).toHaveBeenCalledTimes(1);
  });
});
