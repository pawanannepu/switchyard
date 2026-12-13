// Web addresses in a terminal: the ones programs mark as links (OSC 8) and
// the ones they just print (spec 0032, AC-11).

import type { IBufferRange, Terminal } from "@xterm/xterm";
import { isUsed, textOf } from "./text.ts";

/** An address runs to the next space, quote or line of a box. */
const ADDRESS = /https?:\/\/[^\s<>"'`─-▟]+/gi;
/** Something that reads as a site's name, with or without `https://`. */
const SITE = /(?:^|[\s(/@])((?:[a-z0-9-]+\.)+[a-z]{2,})(?=[/:?#),\s]|$)/i;
/** An address is followed over at most this many rows each way. */
const MAX_ROWS = 24;

/** An address on the screen. */
export interface FoundLink {
  text: string;
  range: IBufferRange;
}

/** `address` without the punctuation that only follows it in a sentence. */
export function trimAddress(address: string): string {
  const pairs: Record<string, string> = { ")": "(", "]": "[", "}": "{" };
  let end = address.length;
  for (; end > 0; end -= 1) {
    const last = address[end - 1] ?? "";
    if (".,;:!?".includes(last)) continue;
    const open = pairs[last];
    if (open === undefined) break;
    const rest = address.slice(0, end);
    if (rest.split(open).length >= rest.split(last).length) break;
  }
  return address.slice(0, end);
}

/** The address as a URL, if it is one a browser should open. */
export function webAddress(text: string): URL | null {
  try {
    const url = new URL(text);
    return ["http:", "https:"].includes(url.protocol) ? url : null;
  } catch {
    return null;
  }
}

const bare = (host: string) => host.toLowerCase().replace(/^www\./, "");

/** Whether `shown` names a site, and `address` goes to another one. */
export function namesAnotherSite(shown: string, address: string): boolean {
  const site = SITE.exec(shown)?.[1];
  const target = webAddress(address);
  return site !== undefined && target !== null && bare(site) !== bare(target.hostname);
}

/** Whether the text of `row` goes on in the next one. */
function runsOn(term: Terminal, row: number): boolean {
  const next = term.buffer.active.getLine(row + 1);
  if (!next) return false;
  // A program that breaks its lines itself fills both cells at the break.
  return next.isWrapped || (isUsed(term, row, term.cols - 1) && isUsed(term, row + 1, 0));
}

/** The addresses that touch the buffer's `row` (from 0). */
export function linksOn(term: Terminal, row: number): FoundLink[] {
  let first = row;
  while (first > 0 && row - first < MAX_ROWS && runsOn(term, first - 1)) first -= 1;
  let last = row;
  while (last - row < MAX_ROWS && runsOn(term, last)) last += 1;
  const { text, cells } = textOf(term, first, last);
  const found: FoundLink[] = [];
  for (const match of text.matchAll(ADDRESS)) {
    const address = trimAddress(match[0]);
    const start = cells[match.index];
    const end = cells[match.index + address.length - 1];
    if (!start || !end || !webAddress(address)) continue;
    if (start.y <= row + 1 && end.y >= row + 1) found.push({ text: address, range: { start, end } });
  }
  return found;
}

/** What a range of the terminal shows. */
export function shownIn(term: Terminal, range: IBufferRange): string {
  const { text, cells } = textOf(term, range.start.y - 1, range.end.y - 1);
  const inside = ({ x, y }: { x: number; y: number }) =>
    (y > range.start.y || x >= range.start.x) && (y < range.end.y || x <= range.end.x);
  let shown = "";
  cells.forEach((cell, i) => {
    if (inside(cell)) shown += text.charAt(i);
  });
  return shown.trim();
}
