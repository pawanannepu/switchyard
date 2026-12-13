// Finding text in the workspace's terminal, newest first.

import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import type { RunTerminal } from "../../terminal/RunTerminal.ts";
import { MAX_MATCHES, findAll, showMatch } from "../../terminal/find.ts";
import { strings } from "../../strings.ts";
import { Icon, IconButton } from "../../ui/index.ts";

const t = strings.terminal;

export function FindBar({ terminal, onClose }: { terminal: RunTerminal; onClose: () => void }) {
  const input = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState("");
  const [found, setFound] = useState({ at: 0, of: 0 });

  useEffect(() => {
    input.current?.focus();
  }, []);

  // Looked up each time: the agent may have written more since.
  const go = (text: string, to: (at: number, of: number) => number) => {
    const matches = findAll(terminal.term, text);
    const at = matches.length === 0 ? 0 : (to(found.at, matches.length) + matches.length) % matches.length;
    const match = matches[at];
    if (match) showMatch(terminal.term, match);
    else terminal.term.clearSelection();
    setFound({ at, of: matches.length });
  };
  const older = () => {
    go(query, (at) => at - 1);
  };
  const newer = () => {
    go(query, (at) => at + 1);
  };
  const close = () => {
    terminal.term.clearSelection();
    onClose();
    terminal.focus();
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape") close();
    else if (e.key === "Enter" || e.key === "ArrowUp" || e.key === "ArrowDown") {
      if (e.key === "ArrowDown" || (e.key === "Enter" && e.shiftKey)) newer();
      else older();
    } else return;
    e.preventDefault();
    e.stopPropagation();
  };

  return (
    <search className="sy-find" onKeyDown={onKeyDown}>
      <input
        ref={input}
        type="text"
        aria-label={t.find}
        placeholder={t.findPlaceholder}
        spellCheck={false}
        autoComplete="off"
        value={query}
        onChange={(e) => {
          setQuery(e.target.value);
          go(e.target.value, (_, of) => of - 1);
        }}
      />
      <span className="sy-find-count sy-tabular" role="status">
        {query.trim() === ""
          ? ""
          : found.of === 0
            ? t.noMatches
            : t.matches(found.at + 1, found.of, found.of >= MAX_MATCHES)}
      </span>
      <IconButton size="sm" label={t.previous} icon={<Icon.ArrowUp />} disabled={found.of === 0} onClick={older} />
      <IconButton size="sm" label={t.next} icon={<Icon.ArrowDown />} disabled={found.of === 0} onClick={newer} />
      <IconButton size="sm" label={t.closeFind} icon={<Icon.Close />} onClick={close} />
    </search>
  );
}
