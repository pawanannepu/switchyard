// Finding text in a terminal, scrollback included.

import type { Terminal } from "@xterm/xterm";
import { textOf } from "./text.ts";

/** Where a match is: the buffer's row and column, from 0, and its length in cells. */
export interface Match {
  row: number;
  col: number;
  length: number;
}

/** More matches than this help nobody. */
export const MAX_MATCHES = 1000;

/** Every place `query` is in, top to bottom, in any case. */
export function findAll(term: Terminal, query: string): Match[] {
  const wanted = query.toLowerCase();
  const found: Match[] = [];
  if (wanted.trim() === "") return found;
  const { length } = term.buffer.active;
  for (let first = 0; first < length && found.length < MAX_MATCHES;) {
    let last = first;
    while (term.buffer.active.getLine(last + 1)?.isWrapped) last += 1;
    const { text, cells } = textOf(term, first, last);
    const lower = text.toLowerCase();
    // Lower case can be longer than the text; then its places don't fit.
    const line = lower.length === text.length ? lower : text;
    for (let at = line.indexOf(wanted); at >= 0 && found.length < MAX_MATCHES;) {
      const start = cells[at];
      const end = cells[at + wanted.length - 1];
      if (start && end) {
        const cellsLong = (end.y - start.y) * term.cols + end.x - start.x + 1;
        found.push({ row: start.y - 1, col: start.x - 1, length: cellsLong });
      }
      at = line.indexOf(wanted, at + wanted.length);
    }
    first = last + 1;
  }
  return found;
}

/** Select a match and bring it to the middle of the screen. */
export function showMatch(term: Terminal, match: Match): void {
  term.select(match.col, match.row, match.length);
  const { viewportY } = term.buffer.active;
  if (match.row < viewportY || match.row >= viewportY + term.rows) {
    term.scrollToLine(Math.max(0, match.row - Math.floor(term.rows / 2)));
  }
}
