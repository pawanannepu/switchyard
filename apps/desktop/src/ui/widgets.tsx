// Small shared widgets: status badge, Kbd, empty state, banner, spinner,
// tabs, roving lists, menus and the split pane (spec 0006, AC-5).

import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type ReactNode,
} from "react";
import { strings } from "../strings.ts";
import { Icon } from "./icons.tsx";
import { formatShortcut } from "./keymap.ts";

// ---- Status ----

/** Every status the UI shows for a run, workspace or task. */
export type StatusKey = keyof typeof strings.ui.status;

type Tone = "running" | "waiting" | "finished" | "failed" | "neutral" | "merged";

const TONE: Record<StatusKey, Tone> = {
  queued: "neutral",
  preparing: "running",
  starting: "running",
  running: "running",
  waiting_input: "waiting",
  finished: "finished",
  failed: "failed",
  stopped: "neutral",
  lost: "failed",
  idle: "neutral",
  merged: "merged",
  discarded: "neutral",
  paused: "waiting",
};

function StatusShape({ tone }: { tone: Tone }) {
  switch (tone) {
    case "running":
      return <Icon.Dot className="sy-status-dot" />;
    case "waiting":
      return <Icon.Alert size={12} />;
    case "finished":
      return <Icon.Check size={12} />;
    case "failed":
      return <Icon.Close size={12} />;
    case "merged":
      return <Icon.Merge size={12} />;
    case "neutral":
      return <Icon.Ring size={12} />;
  }
}

/** A status with color, an icon shape and a text label (never color alone). */
export function StatusBadge({ status, label }: { status: StatusKey; label?: string }) {
  const tone = TONE[status];
  return (
    <span className="sy-status" data-tone={tone}>
      <StatusShape tone={tone} />
      {label ?? strings.ui.status[status]}
    </span>
  );
}

/** The tone for a status, for custom markers. */
export function statusTone(status: StatusKey): Tone {
  return TONE[status];
}

// ---- Kbd ----

export function Kbd({ shortcut }: { shortcut: string }) {
  const keys = formatShortcut(shortcut);
  return (
    <span className="sy-kbd" aria-label={keys.join(" ")}>
      {keys.map((k) => (
        <kbd key={k} aria-hidden="true">
          {k}
        </kbd>
      ))}
    </span>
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

// ---- Roving focus (lists, tabs, toolbars) ----

/**
 * Arrow keys move the active index through `count` items; Home and End jump;
 * typing a letter jumps to the next item whose label starts with it.
 */
export function useRoving(
  count: number,
  options: {
    orientation?: "vertical" | "horizontal";
    labels?: (index: number) => string;
    wrap?: boolean;
    initial?: number;
  } = {},
) {
  const { orientation = "vertical", labels, wrap = true, initial = 0 } = options;
  const [active, setActive] = useState(initial);
  const typeahead = useRef({ text: "", at: 0 });
  const clamped = count === 0 ? 0 : Math.min(active, count - 1);

  const onKeyDown = useCallback(
    (event: ReactKeyboardEvent): boolean => {
      if (count === 0) return false;
      const next = orientation === "vertical" ? "ArrowDown" : "ArrowRight";
      const prev = orientation === "vertical" ? "ArrowUp" : "ArrowLeft";
      let target: number | null = null;
      if (event.key === next) target = clamped + 1 >= count ? (wrap ? 0 : count - 1) : clamped + 1;
      else if (event.key === prev) target = clamped - 1 < 0 ? (wrap ? count - 1 : 0) : clamped - 1;
      else if (event.key === "Home") target = 0;
      else if (event.key === "End") target = count - 1;
      else if (labels && event.key.length === 1 && !event.metaKey && !event.ctrlKey && !event.altKey) {
        const now = Date.now();
        const t = typeahead.current;
        t.text = now - t.at < 600 ? t.text + event.key.toLowerCase() : event.key.toLowerCase();
        t.at = now;
        for (let step = 1; step <= count; step += 1) {
          const i = (clamped + (t.text.length > 1 ? 0 : step)) % count;
          if (labels(i).toLowerCase().startsWith(t.text)) {
            target = i;
            break;
          }
        }
      }
      if (target === null) return false;
      event.preventDefault();
      setActive(target);
      return true;
    },
    [clamped, count, labels, orientation, wrap],
  );

  return { active: clamped, setActive, onKeyDown };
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

// ---- Menu ----

export interface MenuItem {
  id: string;
  label: string;
  onSelect: () => void;
  danger?: boolean;
  disabled?: boolean;
  shortcut?: string;
  icon?: ReactNode;
}

/** A button that opens a menu of actions (ARIA menu button pattern). */
export function MenuButton({
  label,
  items,
  trigger,
}: {
  label: string;
  items: readonly MenuItem[];
  trigger?: ReactNode;
}) {
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState({ top: 0, left: 0 });
  const buttonRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const menuId = useId();
  const enabled = items.filter((i) => i.disabled !== true);
  const { active, setActive, onKeyDown } = useRoving(enabled.length, {
    labels: (i) => enabled[i]?.label ?? "",
  });

  useLayoutEffect(() => {
    if (!open || !buttonRef.current) return;
    const rect = buttonRef.current.getBoundingClientRect();
    const width = 220;
    setPos({
      top: rect.bottom + 4,
      left: Math.max(8, Math.min(rect.right - width, window.innerWidth - width - 8)),
    });
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const items = menuRef.current?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:not([disabled])');
    items?.[active]?.focus();
  }, [open, active]);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (!menuRef.current?.contains(e.target as Node) && !buttonRef.current?.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    document.addEventListener("mousedown", onDown);
    return () => {
      document.removeEventListener("mousedown", onDown);
    };
  }, [open]);

  const close = () => {
    setOpen(false);
    buttonRef.current?.focus();
  };

  return (
    <>
      <button
        ref={buttonRef}
        type="button"
        className="sy-button sy-icon-button"
        data-variant="ghost"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        aria-label={label}
        title={label}
        onClick={() => {
          setActive(0);
          setOpen((o) => !o);
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") {
            e.preventDefault();
            setActive(0);
            setOpen(true);
          }
        }}
      >
        {trigger ?? <Icon.ChevronDown />}
      </button>
      {open && (
        <div
          ref={menuRef}
          id={menuId}
          role="menu"
          aria-label={label}
          className="sy-menu"
          style={{ top: pos.top, left: pos.left }}
          tabIndex={-1}
          onKeyDown={(e) => {
            if (e.key === "Escape" || e.key === "Tab") {
              e.preventDefault();
              close();
              return;
            }
            onKeyDown(e);
          }}
        >
          {items.map((item) => (
            <button
              key={item.id}
              type="button"
              role="menuitem"
              className="sy-menu-item"
              data-danger={item.danger === true}
              disabled={item.disabled ?? false}
              tabIndex={-1}
              onClick={() => {
                close();
                item.onSelect();
              }}
            >
              {item.icon}
              <span className="sy-spacer">{item.label}</span>
              {item.shortcut && <Kbd shortcut={item.shortcut} />}
            </button>
          ))}
        </div>
      )}
    </>
  );
}

// ---- Split pane ----

/** Two panes side by side with a draggable, keyboard adjustable divider. */
export function SplitPane({
  start,
  end,
  initial = 360,
  min = 240,
  max = 720,
  label,
}: {
  start: ReactNode;
  end: ReactNode;
  initial?: number;
  min?: number;
  max?: number;
  label: string;
}) {
  const [width, setWidth] = useState(initial);
  const dragging = useRef(false);
  const rootRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const move = (e: MouseEvent) => {
      if (!dragging.current || !rootRef.current) return;
      const left = rootRef.current.getBoundingClientRect().left;
      setWidth(Math.min(max, Math.max(min, e.clientX - left)));
    };
    const up = () => {
      dragging.current = false;
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
    return () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
    };
  }, [min, max]);
  return (
    <div className="sy-split" ref={rootRef}>
      <div style={{ width, flex: "none", minWidth: 0, display: "flex", flexDirection: "column" }}>{start}</div>
      {/* A focusable separator is an interactive widget in ARIA; the rules only know the static kind. */}
      {/* eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions */}
      <div
        className="sy-split-handle"
        role="separator"
        aria-orientation="vertical"
        aria-label={label}
        aria-valuenow={width}
        aria-valuemin={min}
        aria-valuemax={max}
        // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
        tabIndex={0}
        onMouseDown={() => {
          dragging.current = true;
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowLeft") setWidth((w) => Math.max(min, w - 24));
          else if (e.key === "ArrowRight") setWidth((w) => Math.min(max, w + 24));
          else return;
          e.preventDefault();
        }}
      />
      <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column" }}>{end}</div>
    </div>
  );
}
