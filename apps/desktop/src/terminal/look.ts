// How every terminal looks: the design tokens' colors and one font.

import type { ITerminalOptions, ITheme } from "@xterm/xterm";

export const TERMINAL_FONT = "ui-monospace, 'SF Mono', SFMono-Regular, Menlo, monospace";

/** Each xterm.js color and the design token it comes from. */
const TOKENS = {
  background: "--sy-terminal-bg",
  foreground: "--sy-terminal-text",
  cursor: "--sy-terminal-cursor",
  cursorAccent: "--sy-terminal-bg",
  selectionBackground: "--sy-terminal-selection",
  selectionInactiveBackground: "--sy-terminal-selection-inactive",
  black: "--sy-ansi-black",
  red: "--sy-ansi-red",
  green: "--sy-ansi-green",
  yellow: "--sy-ansi-yellow",
  blue: "--sy-ansi-blue",
  magenta: "--sy-ansi-magenta",
  cyan: "--sy-ansi-cyan",
  white: "--sy-ansi-white",
  brightBlack: "--sy-ansi-bright-black",
  brightRed: "--sy-ansi-bright-red",
  brightGreen: "--sy-ansi-bright-green",
  brightYellow: "--sy-ansi-bright-yellow",
  brightBlue: "--sy-ansi-bright-blue",
  brightMagenta: "--sy-ansi-bright-magenta",
  brightCyan: "--sy-ansi-bright-cyan",
  brightWhite: "--sy-ansi-bright-white",
} as const satisfies Partial<Record<keyof ITheme, string>>;

/** The theme, read from the tokens. A color that isn't set keeps xterm.js's own. */
export function terminalTheme(): ITheme {
  const css = getComputedStyle(document.documentElement);
  const theme: ITheme = {};
  for (const [color, token] of Object.entries(TOKENS) as [keyof typeof TOKENS, string][]) {
    const value = css.getPropertyValue(token).trim();
    if (value !== "") theme[color] = value;
  }
  return theme;
}

/** What every terminal is created with. */
export function terminalLook(): ITerminalOptions {
  return {
    fontFamily: TERMINAL_FONT,
    theme: terminalTheme(),
    // Agents pick colors for a background they guess. This keeps every one of
    // their texts readable on ours (WCAG AA).
    minimumContrastRatio: 4.5,
    rescaleOverlappingGlyphs: true,
    cursorBlink: false,
    cursorInactiveStyle: "outline",
    // Option and drag selects text even while a program watches the mouse.
    macOptionClickForcesSelection: true,
    allowProposedApi: false,
  };
}

let advance: number | null = null;

/** How wide a character is at font size 1. */
export function characterWidth(): number {
  if (advance === null) {
    const canvas = document.createElement("canvas").getContext("2d");
    if (!canvas) return 0.6;
    canvas.font = `100px ${TERMINAL_FONT}`;
    advance = canvas.measureText("W").width / 100 || 0.6;
  }
  return advance;
}
