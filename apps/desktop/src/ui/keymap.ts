// One keymap for every global shortcut (spec 0006, AC-7). A shortcut is a
// string such as "mod+k", "mod+shift+p", "g b" (a two key sequence) or "?".
// `mod` is Cmd on macOS and Ctrl elsewhere.

import { useEffect } from "react";
import { strings } from "../strings.ts";
import { useLatest } from "./hooks.ts";
import { isDialogOpen } from "./modal.ts";

export const IS_MAC = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);

const LABELS: Record<string, string> = IS_MAC
  ? {
      mod: "⌘",
      shift: "⇧",
      alt: "⌥",
      ctrl: "⌃",
      enter: "↩",
      escape: "Esc",
      backspace: "⌫",
      up: "↑",
      down: "↓",
      left: "←",
      right: "→",
    }
  : {
      mod: "Ctrl",
      shift: "Shift",
      alt: "Alt",
      ctrl: "Ctrl",
      enter: "Enter",
      escape: "Esc",
      backspace: "Backspace",
      up: "↑",
      down: "↓",
      left: "←",
      right: "→",
    };

/** The keys of a shortcut as people read them, such as ["⌘", "K"]. */
export function formatShortcut(shortcut: string): string[] {
  return shortcut
    .split(" ")
    .flatMap((chord) => chord.split("+"))
    .map((k) => LABELS[k] ?? k.charAt(0).toUpperCase() + k.slice(1));
}

/** The keys of a shortcut as they are said, such as "Command K" or "G then B". */
export function sayShortcut(shortcut: string): string {
  const { names, then } = strings.ui.keys;
  const say = (k: string): string => {
    if (k === "mod") return IS_MAC ? names.command : names.control;
    return k in names ? names[k as keyof typeof names] : k.toUpperCase();
  };
  return shortcut
    .split(" ")
    .map((chord) => chord.split("+").map(say).join(" "))
    .join(` ${then} `);
}

/** The same for `aria-keyshortcuts`, such as "Meta+Shift+O". */
export function ariaShortcut(shortcut: string): string {
  const name: Record<string, string> = { mod: IS_MAC ? "Meta" : "Control", ctrl: "Control" };
  return shortcut
    .split("+")
    .map((k) => name[k] ?? k.charAt(0).toUpperCase() + k.slice(1))
    .join("+");
}

function keyName(event: KeyboardEvent): string {
  const map: Record<string, string> = {
    ArrowUp: "up",
    ArrowDown: "down",
    ArrowLeft: "left",
    ArrowRight: "right",
    Enter: "enter",
    Escape: "escape",
    Backspace: "backspace",
    " ": "space",
  };
  return map[event.key] ?? event.key.toLowerCase();
}

/** Keys whose character changes with Shift, by where they are on the keyboard. */
const PLACES: Record<string, string> = { BracketLeft: "[", BracketRight: "]" };

function isKey(key: string, event: KeyboardEvent): boolean {
  if (keyName(event) === key) return true;
  if (event.shiftKey && PLACES[event.code] === key) return true;
  // A layout without Latin letters still has the key where "k" is.
  return event.key.length === 1 && event.key > "\u007f" && event.code === `Key${key.toUpperCase()}`;
}

/** Whether one chord (such as "mod+shift+p") matches this key event. */
export function matchesChord(chord: string, event: KeyboardEvent): boolean {
  const parts = chord.split("+");
  const key = parts[parts.length - 1] ?? "";
  const want = new Set(parts.slice(0, -1));
  const mod = IS_MAC ? event.metaKey : event.ctrlKey;
  if (want.has("mod") !== mod) return false;
  if (want.has("shift") !== event.shiftKey && key !== "?") return false;
  if (want.has("alt") !== event.altKey) return false;
  if (IS_MAC && want.has("ctrl") !== event.ctrlKey) return false;
  return isKey(key, event);
}

/** Focus is in a text entry, where plain keys type rather than act. */
export function isTyping(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  if (target.closest(".xterm")) return true;
  const tag = target.tagName;
  if (tag === "TEXTAREA" || tag === "SELECT") return true;
  if (tag === "INPUT") {
    const type = (target as HTMLInputElement).type;
    return !["checkbox", "radio", "button", "submit", "range"].includes(type);
  }
  return false;
}

export interface Binding {
  shortcut: string;
  run: () => void;
  /** Fire even while typing (only sensible with mod). */
  whileTyping?: boolean;
}

const bindings = new Set<Binding>();
let pendingPrefix: { key: string; at: number } | null = null;
const SEQUENCE_MS = 900;

function onKeyDown(event: KeyboardEvent) {
  if (event.defaultPrevented || event.isComposing || isDialogOpen()) return;
  const typing = isTyping(event.target);
  const now = Date.now();
  const prefix = pendingPrefix && now - pendingPrefix.at < SEQUENCE_MS ? pendingPrefix.key : null;
  pendingPrefix = null;
  for (const b of [...bindings].reverse()) {
    if (typing && !(b.whileTyping ?? false)) continue;
    const chords = b.shortcut.split(" ");
    if (chords.length === 2) {
      const [first, second] = chords as [string, string];
      if (prefix === first && matchesChord(second, event)) {
        event.preventDefault();
        b.run();
        return;
      }
      continue;
    }
    if (matchesChord(b.shortcut, event)) {
      event.preventDefault();
      b.run();
      return;
    }
  }
  // Remember a possible sequence start, such as "g" in "g b".
  if (!typing && !event.metaKey && !event.ctrlKey && !event.altKey && event.key.length === 1) {
    pendingPrefix = { key: event.key.toLowerCase(), at: now };
  }
}

let installed = false;

function install() {
  if (installed || typeof window === "undefined") return;
  installed = true;
  window.addEventListener("keydown", onKeyDown);
}

/** Register a global shortcut; returns the unregister function. */
export function bind(binding: Binding): () => void {
  install();
  bindings.add(binding);
  return () => {
    bindings.delete(binding);
  };
}

/** Register global shortcuts for the life of a component. */
export function useShortcuts(list: readonly Binding[]): void {
  const latest = useLatest(list);
  const keys = list.map((b) => b.shortcut).join("|");
  useEffect(() => {
    const offs = latest.current.map((b, i) =>
      bind({
        shortcut: b.shortcut,
        whileTyping: b.whileTyping ?? false,
        run: () => {
          latest.current[i]?.run();
        },
      }),
    );
    return () => {
      for (const off of offs) off();
    };
  }, [keys, latest]);
}
