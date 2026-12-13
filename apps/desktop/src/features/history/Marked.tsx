// What was searched for, marked where it begins a word, as the engine finds it
// (spec 0025, AC-2).

import type { ReactNode } from "react";

/** Letters, digits and what joins them in names and paths. */
const WORD = /[\p{L}\p{N}_./-]+/gu;

export function Marked({ text, query }: { text: string; query: string }) {
  const wanted = (query.match(WORD) ?? []).map((w) => w.toLowerCase());
  const parts: ReactNode[] = [];
  let last = 0;
  for (const word of text.matchAll(WORD)) {
    const found = wanted.filter((w) => word[0].toLowerCase().startsWith(w)).sort((a, b) => b.length - a.length)[0];
    if (!found) continue;
    parts.push(text.slice(last, word.index));
    last = word.index + found.length;
    parts.push(<mark key={word.index}>{text.slice(word.index, last)}</mark>);
  }
  return (
    <>
      {parts}
      {text.slice(last)}
    </>
  );
}
