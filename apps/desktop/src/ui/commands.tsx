// The command registry and the command palette (spec 0006, AC-6, AC-7).
// Any component registers commands with `useCommands`; the palette (Cmd K)
// lists them, and a command with a shortcut is bound in the keymap too.

import { Fragment, useEffect, useId, useMemo, useRef, useState, type ReactNode } from "react";
import { create } from "zustand";
import { strings } from "../strings.ts";
import { Dialog } from "./Dialog.tsx";
import { Icon } from "./icons.tsx";
import { useLatest } from "./hooks.ts";
import { bind, matchesChord, useShortcuts } from "./keymap.ts";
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
  /** Shown before the title. Keep it live by reading a store inside. */
  icon?: ReactNode;
  /** Tells it from others with the same title. Shown after it, fainter. */
  detail?: string;
  /**
   * Where it stands in its group, lowest first, asked each time the palette
   * opens. `null` leaves it out until you search. Registered order otherwise.
   */
  rank?: () => number | null;
  /** What the menu bar calls it now, when that changes, such as "Hide Sidebar". */
  menuTitle?: string;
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
    .map((c) =>
      [c.id, c.title, c.detail ?? "", c.shortcut ?? "", String(c.hidden ?? false), c.menuTitle ?? ""].join(":"),
    )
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
  useCommands([
    {
      id: "palette.open",
      title: strings.ui.shell.openPalette,
      group: "view",
      shortcut: "mod+k",
      whileTyping: true,
      hidden: true,
      run: openPalette,
    },
    {
      id: "help.shortcuts",
      icon: <Icon.Keyboard />,
      title: strings.ui.shortcuts.open,
      group: "help",
      shortcut: "?",
      run: openShortcuts,
    },
  ]);
  useShortcuts([{ shortcut: "mod+shift+p", run: openPalette, whileTyping: true }]);
  return (
    <>
      {paletteOpen && <CommandPalette />}
      {shortcutsOpen && <ShortcutsDialog />}
    </>
  );
}

/** The order of the groups before you type. */
const ORDER: readonly CommandGroup[] = [
  "open",
  "workspace",
  "task",
  "template",
  "project",
  "navigation",
  "view",
  "help",
];
const MOST = 60;

/** What the palette lists: everything by group, or the best matches first. */
export function find(commands: readonly Command[], query: string): Command[] {
  const shown = commands.filter((c) => c.hidden !== true);
  const byGroup = (a: Command, b: Command) => ORDER.indexOf(a.group) - ORDER.indexOf(b.group);
  if (query.trim() === "") {
    return shown
      .flatMap((c) => {
        const rank = c.rank ? c.rank() : 0;
        return rank === null ? [] : [{ c, rank }];
      })
      .sort((a, b) => byGroup(a.c, b.c) || a.rank - b.rank)
      .map((r) => r.c);
  }
  const names = strings.ui.palette.groups;
  return shown
    .map((c) => ({
      c,
      score: Math.max(
        fuzzyScore(query, c.title),
        fuzzyScore(query, `${names[c.group]} ${c.title} ${c.keywords ?? ""}`) - 50,
      ),
    }))
    .filter((r) => r.score >= 0)
    .sort((a, b) => b.score - a.score || byGroup(a.c, b.c) || a.c.title.localeCompare(b.c.title))
    .slice(0, MOST)
    .map((r) => r.c);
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

  const results = useMemo(() => find([...commands.values()], query), [commands, query]);

  const searching = query.trim() !== "";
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
          else if (matchesChord("mod+k", e.nativeEvent)) close();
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
            <Fragment key={c.id}>
              {!searching && results[i - 1]?.group !== c.group && (
                <div className="sy-palette-group" role="presentation">
                  {t.groups[c.group]}
                </div>
              )}
              {/* The input owns keyboard focus (aria-activedescendant); clicks still work. */}
              {/* eslint-disable-next-line jsx-a11y/click-events-have-key-events */}
              <div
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
                <span className="sy-palette-icon">{c.icon ?? <Icon.Chevron size={14} />}</span>
                <span className="sy-truncate">{c.title}</span>
                <span className="sy-palette-hint">
                  {c.detail && <span className="sy-faint sy-small">{c.detail}</span>}
                  {searching && !c.detail && <span className="sy-faint sy-small">{t.groups[c.group]}</span>}
                  {c.shortcut && <Kbd shortcut={c.shortcut} />}
                </span>
              </div>
            </Fragment>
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
  const withKeys = [...commands.values()].filter((c) => c.shortcut);
  const groups = ORDER.map((group) => ({ group, rows: withKeys.filter((c) => c.group === group) })).filter(
    (g) => g.rows.length > 0,
  );
  return (
    <Dialog
      title={strings.ui.shortcuts.title}
      size="lg"
      onClose={close}
      footer={
        <button type="button" className="sy-button" onClick={close}>
          {strings.ui.common.close}
        </button>
      }
    >
      <div className="sy-shortcuts">
        {groups.map(({ group, rows }) => (
          <section key={group} aria-labelledby={`keys-${group}`}>
            <h3 id={`keys-${group}`} className="sy-section-title">
              {strings.ui.palette.groups[group]}
            </h3>
            <dl>
              {rows.map((row) => (
                <div key={row.id}>
                  <dt className="sy-truncate">{row.title}</dt>
                  <dd>
                    <Kbd shortcut={row.shortcut ?? ""} />
                  </dd>
                </div>
              ))}
            </dl>
          </section>
        ))}
      </div>
    </Dialog>
  );
}
