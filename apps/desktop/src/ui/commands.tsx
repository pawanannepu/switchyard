// The command registry and the command palette (spec 0006, AC-6, AC-7).
// Any component registers commands with `useCommands`; the palette (Cmd K)
// lists them, and a command with a shortcut is bound in the keymap too.

import { useEffect, useId, useMemo, useRef, useState } from "react";
import { create } from "zustand";
import { strings } from "../strings.ts";
import { Dialog } from "./Dialog.tsx";
import { useLatest } from "./hooks.ts";
import { bind, useShortcuts } from "./keymap.ts";
import { Kbd } from "./widgets.tsx";

export type CommandGroup = keyof typeof strings.ui.palette.groups;

export interface Command {
  /** Unique id, such as `nav.board` or `workspace.merge`. */
  id: string;
  title: string;
  group: CommandGroup;
  run: () => void;
  shortcut?: string;
  /** Extra words that match in search. */
  keywords?: string;
  /** Hidden from the palette (shortcut only). */
  hidden?: boolean;
  /** Fire the shortcut even while typing (mod shortcuts only). */
  whileTyping?: boolean;
}

interface CommandState {
  commands: Map<string, Command>;
  paletteOpen: boolean;
  shortcutsOpen: boolean;
}

export const useCommandStore = create<CommandState>(() => ({
  commands: new Map(),
  paletteOpen: false,
  shortcutsOpen: false,
}));

/** Register commands while the calling component is mounted. */
export function useCommands(commands: readonly Command[]): void {
  const latest = useLatest(commands);
  const signature = commands
    .map((c) => `${c.id}:${c.title}:${c.shortcut ?? ""}:${String(c.hidden ?? false)}`)
    .join("|");
  useEffect(() => {
    const ids = latest.current.map((c) => c.id);
    const offs: (() => void)[] = [];
    useCommandStore.setState((s) => {
      const next = new Map(s.commands);
      for (const c of latest.current) {
        next.set(c.id, {
          ...c,
          run: () => {
            latest.current.find((x) => x.id === c.id)?.run();
          },
        });
      }
      return { commands: next };
    });
    for (const c of latest.current) {
      if (c.shortcut) {
        offs.push(
          bind({
            shortcut: c.shortcut,
            whileTyping: c.whileTyping ?? false,
            run: () => {
              latest.current.find((x) => x.id === c.id)?.run();
            },
          }),
        );
      }
    }
    return () => {
      for (const off of offs) off();
      useCommandStore.setState((s) => {
        const next = new Map(s.commands);
        for (const id of ids) next.delete(id);
        return { commands: next };
      });
    };
  }, [signature, latest]);
}

export function openPalette(): void {
  useCommandStore.setState({ paletteOpen: true });
}

export function openShortcuts(): void {
  useCommandStore.setState({ shortcutsOpen: true });
}

/** Score `text` against `query` as a fuzzy subsequence; -1 when it doesn't match. */
export function fuzzyScore(query: string, text: string): number {
  const q = query.toLowerCase().trim();
  if (!q) return 0;
  const t = text.toLowerCase();
  const direct = t.indexOf(q);
  if (direct >= 0) return 1000 - direct;
  let score = 0;
  let ti = 0;
  let streak = 0;
  for (const ch of q) {
    if (ch === " ") continue;
    const found = t.indexOf(ch, ti);
    if (found < 0) return -1;
    streak = found === ti ? streak + 1 : 0;
    score += 10 + streak * 5 - (found - ti);
    ti = found + 1;
  }
  return score;
}

/** Mounted once: the palette and shortcuts dialogs, and their own shortcuts. */
export function CommandHost() {
  const paletteOpen = useCommandStore((s) => s.paletteOpen);
  const shortcutsOpen = useCommandStore((s) => s.shortcutsOpen);
  useShortcuts([
    { shortcut: "mod+k", run: openPalette, whileTyping: true },
    { shortcut: "mod+shift+p", run: openPalette, whileTyping: true },
    { shortcut: "?", run: openShortcuts },
  ]);
  return (
    <>
      {paletteOpen && <CommandPalette />}
      {shortcutsOpen && <ShortcutsDialog />}
    </>
  );
}

function CommandPalette() {
  const t = strings.ui.palette;
  const commands = useCommandStore((s) => s.commands);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const listId = useId();
  const close = () => {
    useCommandStore.setState({ paletteOpen: false });
  };

  const results = useMemo(() => {
    const visible = [...commands.values()].filter((c) => c.hidden !== true);
    return visible
      .map((c) => ({
        c,
        score: Math.max(
          fuzzyScore(query, c.title),
          fuzzyScore(query, `${t.groups[c.group]} ${c.title} ${c.keywords ?? ""}`) - 50,
        ),
      }))
      .filter((r) => r.score >= 0)
      .sort((a, b) => b.score - a.score || a.c.title.localeCompare(b.c.title))
      .slice(0, 60)
      .map((r) => r.c);
  }, [commands, query, t.groups]);

  const current = Math.min(active, Math.max(0, results.length - 1));
  const activeCommand = results[current];

  useEffect(() => {
    document.getElementById(`${listId}-${String(current)}`)?.scrollIntoView({ block: "nearest" });
  }, [current, listId]);

  const run = (c: Command | undefined) => {
    if (!c) return;
    close();
    // Let the dialog close and focus return before the command moves focus.
    setTimeout(c.run, 0);
  };

  return (
    <Dialog
      title={strings.ui.shell.commandPalette}
      hideTitle
      onClose={close}
      className="sy-palette"
      initialFocus={inputRef}
    >
      <input
        ref={inputRef}
        className="sy-palette-input"
        role="combobox"
        aria-label={t.label}
        aria-expanded="true"
        aria-controls={listId}
        aria-autocomplete="list"
        aria-activedescendant={activeCommand ? `${listId}-${String(current)}` : undefined}
        placeholder={t.placeholder}
        value={query}
        onChange={(e) => {
          setQuery(e.target.value);
          setActive(0);
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") setActive((i) => (results.length ? (i + 1) % results.length : 0));
          else if (e.key === "ArrowUp")
            setActive((i) => (results.length ? (i - 1 + results.length) % results.length : 0));
          else if (e.key === "Enter") run(activeCommand);
          else return;
          e.preventDefault();
        }}
      />
      <p className="sy-visually-hidden" role="status" aria-live="polite">
        {results.length === 0 ? t.noResults : t.results(results.length)}
      </p>
      {results.length === 0 ? (
        <p className="sy-palette-empty">{t.noResults}</p>
      ) : (
        <div id={listId} role="listbox" aria-label={t.label} className="sy-listbox sy-palette-list">
          {results.map((c, i) => (
            // The input owns keyboard focus (aria-activedescendant); clicks still work.
            // eslint-disable-next-line jsx-a11y/click-events-have-key-events
            <div
              key={c.id}
              id={`${listId}-${String(i)}`}
              role="option"
              aria-selected={i === current}
              tabIndex={-1}
              className="sy-option"
              onMouseMove={() => {
                setActive(i);
              }}
              onClick={() => {
                run(c);
              }}
            >
              <span className="sy-faint">{t.groups[c.group]}</span>
              <span>{c.title}</span>
              {c.shortcut && (
                <span className="sy-palette-hint">
                  <Kbd shortcut={c.shortcut} />
                </span>
              )}
            </div>
          ))}
        </div>
      )}
    </Dialog>
  );
}

function ShortcutsDialog() {
  const commands = useCommandStore((s) => s.commands);
  const close = () => {
    useCommandStore.setState({ shortcutsOpen: false });
  };
  const withKeys = [...commands.values()]
    .filter((c) => c.shortcut)
    .sort((a, b) => a.group.localeCompare(b.group) || a.title.localeCompare(b.title));
  const fixed = [
    { title: strings.ui.shell.openPalette, shortcut: "mod+k" },
    { title: strings.ui.shortcuts.open, shortcut: "?" },
  ];
  return (
    <Dialog
      title={strings.ui.shortcuts.title}
      onClose={close}
      footer={
        <button type="button" className="sy-button" onClick={close}>
          {strings.ui.common.close}
        </button>
      }
    >
      <table className="sy-table">
        <tbody>
          {[...fixed, ...withKeys.map((c) => ({ title: c.title, shortcut: c.shortcut ?? "" }))].map((row) => (
            <tr key={row.title + row.shortcut}>
              <td>{row.title}</td>
              <td className="sy-num">
                <Kbd shortcut={row.shortcut} />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </Dialog>
  );
}
