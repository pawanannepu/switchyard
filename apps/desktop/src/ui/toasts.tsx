// Toasts: short messages in a polite live region (spec 0006, AC-5).

import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { create } from "zustand";
import { strings } from "../strings.ts";
import { Icon } from "./icons.tsx";

export interface Toast {
  id: number;
  message: string;
  tone: "info" | "success" | "danger";
  action?: { label: string; run: () => void } | undefined;
}

const useToastStore = create<{ toasts: Toast[] }>(() => ({ toasts: [] }));
let nextId = 1;
/** How long a toast stays, counted only while someone can see it and isn't busy with it. */
const LIFETIME_MS = 6000;
/** What is left at least once you move away from a toast. */
const AFTER_MS = 1500;

/** Show a toast; danger toasts stay until dismissed. Returns its id. */
export function toast(message: string, tone: Toast["tone"] = "info", action?: Toast["action"]): number {
  const id = nextId++;
  useToastStore.setState((s) => ({ toasts: [...s.toasts.slice(-3), { id, message, tone, action }] }));
  return id;
}

export function dismissToast(id: number): void {
  useToastStore.setState((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
}

/** Show a failed action's error as a danger toast. */
export function toastError(prefix: string, error: unknown): void {
  const detail = error instanceof Error ? error.message : String(error);
  toast(`${prefix}: ${detail}`, "danger");
}

function watchVisibility(changed: () => void): () => void {
  document.addEventListener("visibilitychange", changed);
  return () => {
    document.removeEventListener("visibilitychange", changed);
  };
}

/** One toast, which leaves by itself unless it is an error or is `held`. */
function ToastCard({ toast: t, held }: { toast: Toast; held: boolean }) {
  const left = useRef(LIFETIME_MS);
  useEffect(() => {
    if (held || t.tone === "danger") return;
    const since = performance.now();
    const timer = setTimeout(() => {
      dismissToast(t.id);
    }, left.current);
    return () => {
      clearTimeout(timer);
      left.current = Math.max(AFTER_MS, left.current - (performance.now() - since));
    };
  }, [held, t.id, t.tone]);
  return (
    <div className="sy-toast" data-tone={t.tone}>
      {t.tone === "danger" ? <Icon.Alert /> : t.tone === "success" ? <Icon.Check /> : <Icon.Info />}
      <p className="sy-toast-body">{t.message}</p>
      {t.action && (
        <button
          type="button"
          className="sy-button"
          data-size="sm"
          onClick={() => {
            t.action?.run();
            dismissToast(t.id);
          }}
        >
          {t.action.label}
        </button>
      )}
      <button
        type="button"
        className="sy-button sy-icon-button"
        data-variant="ghost"
        data-size="sm"
        aria-label={strings.ui.common.dismiss}
        onClick={() => {
          dismissToast(t.id);
        }}
      >
        <Icon.Close />
      </button>
    </div>
  );
}

/** Mounted once in the shell. */
export function Toasts() {
  const toasts = useToastStore((s) => s.toasts);
  const [over, setOver] = useState(false);
  const [focused, setFocused] = useState(false);
  const hidden = useSyncExternalStore(watchVisibility, () => document.hidden);
  const [count, setCount] = useState(toasts.length);
  if (count !== toasts.length) {
    setCount(toasts.length);
    // A toast that goes away under the pointer, or with the focus, fires no
    // leave or blur event.
    if (toasts.length < count) {
      setOver(false);
      setFocused(false);
    }
  }
  return (
    // It only notices that you are busy with a toast; the buttons do the rest.
    // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions
    <section
      className="sy-toasts"
      aria-label={strings.ui.toast.region}
      onPointerEnter={() => {
        setOver(true);
      }}
      onPointerLeave={() => {
        setOver(false);
      }}
      onFocus={() => {
        setFocused(true);
      }}
      onBlur={() => {
        setFocused(false);
      }}
    >
      <div role="status" aria-live="polite" className="sy-stack" style={{ gap: "var(--sy-space-2)" }}>
        {toasts.map((t) => (
          <ToastCard key={t.id} toast={t} held={over || focused || hidden} />
        ))}
      </div>
    </section>
  );
}
