// Keys a terminal doesn't send by itself, as what agents and shells know.

import { IS_MAC } from "../ui/keymap.ts";

/** What to send for a key, or `null` to leave it to xterm.js. */
export function keySequence(e: KeyboardEvent): string | null {
  if (e.ctrlKey || e.altKey) return null;
  // Every agent reads Escape then Enter as a new line; a plain Enter sends.
  if (e.key === "Enter" && e.shiftKey && !e.metaKey) return "\x1b\r";
  if (!IS_MAC || !e.metaKey || e.shiftKey) return null;
  switch (e.key) {
    // Start and end of the line, and delete back to its start.
    case "ArrowLeft":
      return "\x01";
    case "ArrowRight":
      return "\x05";
    case "Backspace":
      return "\x15";
    default:
      return null;
  }
}

/** The key that copies: Cmd C, or Ctrl Shift C where Ctrl C interrupts. */
export function isCopy(e: KeyboardEvent): boolean {
  if (e.altKey || e.key.toLowerCase() !== "c") return false;
  return IS_MAC ? e.metaKey && !e.ctrlKey && !e.shiftKey : e.ctrlKey && e.shiftKey;
}
