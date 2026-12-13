// Small shared widgets: keys, agents, counts, progress, empty states,
// banners, tabs and segmented controls (spec 0006, AC-5; spec 0033).

import { useRef, type ReactNode } from "react";
import type { ChangeStats, TaskProgress } from "@switchyard/protocol";
import { formatNumber } from "../i18n/format.ts";
import { strings } from "../strings.ts";
import { Icon } from "./icons.tsx";
import { formatShortcut, sayShortcut } from "./keymap.ts";

// ---- Kbd ----

/** A shortcut's keys. In a button they are part of the picture, not of its name. */
export function Kbd({ shortcut, decorative = false }: { shortcut: string; decorative?: boolean }) {
  return (
    <>
      {!decorative && <span className="sy-visually-hidden">{sayShortcut(shortcut)}</span>}
      <span className="sy-kbd" aria-hidden="true">
        {formatShortcut(shortcut).map((k) => (
          <kbd key={k}>{k}</kbd>
        ))}
      </span>
    </>
  );
}

// ---- Agents ----

const INITIALS: Record<string, string> = { claude: "Cl", codex: "Cx", opencode: "Oc", gemini: "Ge" };

/**
 * An agent's initials, beside its name or where its name is said in another
 * way. They are drawn by the stylesheet: a picture, not a part of any text.
 */
export function AgentTile({ id, name }: { id: string; name: string }) {
  return (
    <span className="sy-agent-tile" title={name} aria-hidden="true" data-initials={INITIALS[id] ?? name.slice(0, 2)} />
  );
}

// ---- Counts ----

/** A number in a pill, with words for a screen reader. */
export function Badge({ count, label, tone }: { count: number; label: string; tone?: "waiting" }) {
  return (
    <span className="sy-badge" data-tone={tone}>
      <span aria-hidden="true">{formatNumber(count)}</span>
      <span className="sy-visually-hidden">{label}</span>
    </span>
  );
}

/** Lines added and removed, and in how many files. */
export function Changes({ stats, files = false }: { stats: ChangeStats; files?: boolean }) {
  const t = strings.work.board;
  return (
    <span className="sy-changes" title={t.lines(stats.additions, stats.deletions)}>
      {files && <span className="sy-muted">{t.files(stats.files)}</span>}
      <span className="sy-changes-added">+{formatNumber(stats.additions)}</span>
      <span className="sy-changes-removed">−{formatNumber(stats.deletions)}</span>
    </span>
  );
}

/** An agent's own plan, one piece per step. */
export function Progress({ progress }: { progress: TaskProgress }) {
  const steps = Math.min(progress.total, 24);
  const done = Math.round((progress.done / Math.max(1, progress.total)) * steps);
  const says = strings.work.board.steps(progress.done, progress.total);
  return (
    <div className="sy-progress" role="img" aria-label={says} title={says}>
      {Array.from({ length: steps }, (_, i) => (
        <span key={i} data-state={i < done ? "done" : i === done ? "now" : "todo"} />
      ))}
    </div>
  );
}

// ---- Empty state, banner, spinner ----

export function EmptyState({
  title,
  body,
  action,
  icon,
}: {
  title: string;
  body?: ReactNode;
  action?: ReactNode;
  icon?: ReactNode;
}) {
  return (
    <div className="sy-empty">
      {icon}
      <h2>{title}</h2>
      {body && <p>{body}</p>}
      {action}
    </div>
  );
}

export function Banner({
  tone = "info",
  children,
  action,
}: {
  tone?: "info" | "warning" | "danger";
  children: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className="sy-banner" data-tone={tone} role={tone === "danger" ? "alert" : "status"}>
      {tone === "info" ? <Icon.Info /> : <Icon.Alert />}
      <div className="sy-banner-body">{children}</div>
      {action}
    </div>
  );
}

export function Spinner({ label }: { label?: string }) {
  return (
    <span className="sy-row" role="status">
      <span className="sy-spinner" aria-hidden="true" />
      <span className={label ? "sy-muted" : "sy-visually-hidden"}>{label ?? strings.ui.common.loading}</span>
    </span>
  );
}

// ---- Tabs ----

export interface TabItem {
  id: string;
  label: string;
  count?: number | undefined;
}

export function Tabs({
  tabs,
  selected,
  onSelect,
  label,
}: {
  tabs: readonly TabItem[];
  selected: string;
  onSelect: (id: string) => void;
  label: string;
}) {
  const index = Math.max(
    0,
    tabs.findIndex((t) => t.id === selected),
  );
  const refs = useRef<(HTMLButtonElement | null)[]>([]);
  const focusTab = (i: number) => {
    const tab = tabs[i];
    if (!tab) return;
    onSelect(tab.id);
    refs.current[i]?.focus();
  };
  return (
    <div className="sy-tablist" role="tablist" aria-label={label}>
      {tabs.map((tab, i) => (
        <button
          key={tab.id}
          ref={(el) => {
            refs.current[i] = el;
          }}
          id={`tab-${tab.id}`}
          role="tab"
          type="button"
          className="sy-tab"
          aria-selected={i === index}
          aria-controls={`panel-${tab.id}`}
          tabIndex={i === index ? 0 : -1}
          onClick={() => {
            onSelect(tab.id);
          }}
          onKeyDown={(e) => {
            if (e.key === "ArrowRight") focusTab((index + 1) % tabs.length);
            else if (e.key === "ArrowLeft") focusTab((index - 1 + tabs.length) % tabs.length);
            else if (e.key === "Home") focusTab(0);
            else if (e.key === "End") focusTab(tabs.length - 1);
            else return;
            e.preventDefault();
          }}
        >
          {tab.label}
          {tab.count !== undefined && tab.count > 0 && <span className="sy-tab-count">{tab.count}</span>}
        </button>
      ))}
    </div>
  );
}

export function TabPanel({ id, children }: { id: string; children: ReactNode }) {
  return (
    <div role="tabpanel" id={`panel-${id}`} aria-labelledby={`tab-${id}`} className="sy-tabpanel">
      {children}
    </div>
  );
}

// ---- Segmented control ----

export interface Segment<T extends string> {
  id: T;
  label: string;
  icon?: ReactNode;
}

/** Two or more ways to see the same thing, one chosen (an ARIA radio group). */
export function Segmented<T extends string>({
  label,
  segments,
  selected,
  onSelect,
}: {
  label: string;
  segments: readonly Segment<T>[];
  selected: T;
  onSelect: (id: T) => void;
}) {
  const refs = useRef<(HTMLButtonElement | null)[]>([]);
  const choose = (i: number) => {
    const segment = segments[(i + segments.length) % segments.length];
    if (!segment) return;
    onSelect(segment.id);
    refs.current[segments.indexOf(segment)]?.focus();
  };
  return (
    <div className="sy-segmented" role="radiogroup" aria-label={label}>
      {segments.map((segment, i) => (
        <button
          key={segment.id}
          ref={(el) => {
            refs.current[i] = el;
          }}
          type="button"
          role="radio"
          className="sy-segment"
          aria-checked={segment.id === selected}
          tabIndex={segment.id === selected ? 0 : -1}
          onClick={() => {
            onSelect(segment.id);
          }}
          onKeyDown={(e) => {
            if (e.key === "ArrowRight" || e.key === "ArrowDown") choose(i + 1);
            else if (e.key === "ArrowLeft" || e.key === "ArrowUp") choose(i - 1);
            else return;
            e.preventDefault();
          }}
        >
          {segment.icon}
          {segment.label}
        </button>
      ))}
    </div>
  );
}
