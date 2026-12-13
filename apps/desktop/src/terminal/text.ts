// Reading what a terminal shows, and where each character is.

import type { IBufferCellPosition, Terminal } from "@xterm/xterm";

/** Rows as one text, and the cell each of its characters is in (counted from 1, as xterm.js ranges are). */
export interface TerminalText {
  text: string;
  cells: IBufferCellPosition[];
}

/** The text of the buffer's rows `first` to `last` (from 0), run together. */
export function textOf(term: Terminal, first: number, last: number): TerminalText {
  let text = "";
  const cells: IBufferCellPosition[] = [];
  for (let row = first; row <= last; row += 1) {
    const line = term.buffer.active.getLine(row);
    for (let col = 0; line && col < term.cols; col += 1) {
      const cell = line.getCell(col);
      // The second half of a wide character is empty.
      if (!cell || cell.getWidth() === 0) continue;
      const chars = cell.getChars() || " ";
      text += chars;
      for (let i = 0; i < chars.length; i += 1) cells.push({ x: col + 1, y: row + 1 });
    }
  }
  return { text, cells };
}

/** Whether something is written in a cell. */
export function isUsed(term: Terminal, row: number, col: number): boolean {
  const chars = term.buffer.active.getLine(row)?.getCell(col)?.getChars() ?? "";
  return chars.trim() !== "";
}

/** How many columns the widest line of the whole buffer needs. */
export function widestLine(term: Terminal): number {
  let widest = 0;
  for (let row = 0; row < term.buffer.active.length; row += 1) {
    const line = term.buffer.active.getLine(row);
    // A line that runs on takes all there is.
    if (term.buffer.active.getLine(row + 1)?.isWrapped) return term.cols;
    for (let col = term.cols - 1; line && col >= widest; col -= 1) {
      if ((line.getCell(col)?.getChars() ?? "").trim() !== "") widest = col + 1;
    }
  }
  return widest;
}

/** The last row of the screen with text in it, from 0; -1 when there is none. */
export function lastUsedRow(term: Terminal): number {
  const { baseY } = term.buffer.active;
  for (let row = term.rows - 1; row >= 0; row -= 1) {
    const line = term.buffer.active.getLine(baseY + row)?.translateToString(true) ?? "";
    if (line.trim() !== "") return row;
  }
  return -1;
}
