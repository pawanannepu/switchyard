// Menus: one at a time, opened by a button or a right click (ARIA menu and
// menu button patterns).

import { useEffect, useId, useLayoutEffect, useRef, useState, type MouseEvent, type ReactNode } from "react";
import { create } from "zustand";
import { Icon } from "./icons.tsx";
import { useRoving } from "./roving.ts";
import { ariaShortcut } from "./keymap.ts";
import { Kbd } from "./widgets.tsx";

export interface MenuItem {
  id: string;
  label: string;
  onSelect: () => void;
  danger?: boolean;
  disabled?: boolean;
  shortcut?: string;
  icon?: ReactNode;
  /** A line above it, to set it apart. */
  apart?: boolean;
  /** For something that is on or off: whether it is on. */
  checked?: boolean;
}

interface OpenMenu {
  label: string;
  items: readonly MenuItem[];
  /** The menu's top corner. */
  x: number;
  y: number;
  /** Which of its corners that is. */
  from: "left" | "right";
  /** Where focus goes back to. */
  opener: HTMLElement | null;
  /** The menu button it belongs to, which also closes it. */
  button: string | null;
}

const useMenuStore = create<{ open: OpenMenu | null }>(() => ({ open: null }));

const EDGE = 8;

/** Open a menu where you clicked. For a right click: `onContextMenu={contextMenu(…)}`. */
export function contextMenu(label: string, items: () => readonly MenuItem[]): (e: MouseEvent) => void {
  return (e) => {
    const list = items();
    if (list.length === 0) return;
    e.preventDefault();
    e.stopPropagation();
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    useMenuStore.setState({
      open: { label, items: list, x: e.clientX, y: e.clientY, from: "left", opener, button: null },
    });
  };
}

/** Mounted once in the shell; shows the open menu. */
export function MenuHost() {
  const open = useMenuStore((s) => s.open);
  return open ? <Menu key={`${open.label}${String(open.x)}:${String(open.y)}`} menu={open} /> : null;
}

function Menu({ menu }: { menu: OpenMenu }) {
  const ref = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState({ left: menu.x, top: menu.y });
  const enabled = menu.items.filter((i) => i.disabled !== true);
  const { active, onKeyDown } = useRoving(enabled.length, { labels: (i) => enabled[i]?.label ?? "" });

  const close = () => {
    useMenuStore.setState({ open: null });
    if (menu.opener?.isConnected) menu.opener.focus();
  };

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const left = menu.from === "right" ? menu.x - el.offsetWidth : menu.x;
    const below = menu.y + el.offsetHeight + EDGE <= window.innerHeight;
    setAt({
      left: Math.max(EDGE, Math.min(left, window.innerWidth - el.offsetWidth - EDGE)),
      top: below ? menu.y : Math.max(EDGE, window.innerHeight - el.offsetHeight - EDGE),
    });
  }, [menu]);

  useEffect(() => {
    ref.current?.querySelectorAll<HTMLElement>(".sy-menu-item:not([disabled])")[active]?.focus();
  }, [active]);

  useEffect(() => {
    const away = (e: Event) => {
      const on = e.target instanceof Node ? e.target : null;
      if (on && (ref.current?.contains(on) || (menu.button !== null && menu.opener?.contains(on)))) return;
      useMenuStore.setState({ open: null });
    };
    document.addEventListener("pointerdown", away, true);
    window.addEventListener("blur", away);
    window.addEventListener("resize", away);
    return () => {
      document.removeEventListener("pointerdown", away, true);
      window.removeEventListener("blur", away);
      window.removeEventListener("resize", away);
    };
  }, [menu]);

  return (
    <div
      ref={ref}
      role="menu"
      aria-label={menu.label}
      className="sy-menu"
      data-from={menu.from}
      style={at}
      tabIndex={-1}
      onKeyDown={(e) => {
        if (e.key === "Escape" || e.key === "Tab") {
          e.preventDefault();
          e.stopPropagation();
          close();
          return;
        }
        onKeyDown(e);
      }}
    >
      {menu.items.map((item) => (
        <div key={item.id} role="none">
          {item.apart && <div className="sy-menu-separator" role="separator" />}
          <button
            type="button"
            role={item.checked === undefined ? "menuitem" : "menuitemcheckbox"}
            aria-checked={item.checked}
            {...(item.shortcut ? { "aria-keyshortcuts": ariaShortcut(item.shortcut) } : {})}
            className="sy-menu-item"
            data-danger={item.danger === true}
            disabled={item.disabled ?? false}
            tabIndex={-1}
            onClick={() => {
              close();
              item.onSelect();
            }}
          >
            {item.checked === undefined ? (
              item.icon
            ) : (
              <span className="sy-menu-check">{item.checked && <Icon.Check />}</span>
            )}
            <span className="sy-spacer">{item.label}</span>
            {item.shortcut && <Kbd shortcut={item.shortcut} decorative />}
          </button>
        </div>
      ))}
    </div>
  );
}

/** A button that opens a menu of actions. */
export function MenuButton({
  label,
  items,
  trigger,
  size = "md",
}: {
  label: string;
  items: readonly MenuItem[];
  trigger?: ReactNode;
  size?: "sm" | "md";
}) {
  const id = useId();
  const ref = useRef<HTMLButtonElement>(null);
  const open = useMenuStore((s) => s.open?.button === id);
  const show = () => {
    const el = ref.current;
    if (!el) return;
    const box = el.getBoundingClientRect();
    const at = { x: box.right, y: box.bottom + 4, from: "right" } as const;
    useMenuStore.setState({ open: { label, items, ...at, opener: el, button: id } });
  };
  return (
    <button
      ref={ref}
      id={id}
      type="button"
      className="sy-button sy-icon-button"
      data-variant="ghost"
      data-size={size}
      aria-haspopup="menu"
      aria-expanded={open}
      aria-label={label}
      title={label}
      onClick={() => {
        if (open) useMenuStore.setState({ open: null });
        else show();
      }}
      onKeyDown={(e) => {
        if (e.key !== "ArrowDown") return;
        e.preventDefault();
        show();
      }}
    >
      {trigger ?? <Icon.More />}
    </button>
  );
}
