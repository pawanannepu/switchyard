// Toasts: short messages in a polite live region (spec 0006, AC-5).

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
const LIFETIME_MS = 6000;

/** Show a toast; danger toasts stay until dismissed. Returns its id. */
export function toast(message: string, tone: Toast["tone"] = "info", action?: Toast["action"]): number {
  const id = nextId++;
  useToastStore.setState((s) => ({ toasts: [...s.toasts.slice(-3), { id, message, tone, action }] }));
  if (tone !== "danger") {
    setTimeout(() => {
      dismissToast(id);
    }, LIFETIME_MS);
  }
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

/** Mounted once in the shell. */
export function Toasts() {
  const toasts = useToastStore((s) => s.toasts);
  return (
    <section className="sy-toasts" aria-label={strings.ui.toast.region}>
      <div role="status" aria-live="polite" className="sy-stack" style={{ gap: "var(--sy-space-2)" }}>
        {toasts.map((t) => (
          <div key={t.id} className="sy-toast" data-tone={t.tone}>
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
        ))}
      </div>
    </section>
  );
}
