// Modal dialogs on the native <dialog> element: the browser traps focus,
// makes the page behind inert and closes on Escape (spec 0006, AC-4).

import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { create } from "zustand";
import { strings } from "../strings.ts";
import { Button, TextField } from "./controls.tsx";
import { useLatest } from "./hooks.ts";
import { dialogOpened } from "./modal.ts";

export interface DialogProps {
  title: ReactNode;
  /** Called on Escape, the close button, or a backdrop click (when allowed). */
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  size?: "sm" | "md" | "lg";
  /** Short description announced with the title. */
  description?: ReactNode;
  /** Where focus starts; the first focusable element otherwise. */
  initialFocus?: React.RefObject<HTMLElement | null>;
  /**
   * Where focus goes after it closes; where it was before otherwise. WebKit
   * doesn't focus a button you click, so a dialog that must lead back to its
   * button names it.
   */
  returnFocus?: HTMLElement | null;
  className?: string;
  /** Shown above the title. */
  top?: ReactNode;
  /** Hide the visible title (it still names the dialog). */
  hideTitle?: boolean;
}

export function Dialog({
  title,
  onClose,
  children,
  footer,
  size = "md",
  description,
  initialFocus,
  returnFocus,
  className,
  top,
  hideTitle = false,
}: DialogProps) {
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const descId = useId();
  const closeRef = useLatest(onClose);
  const returnRef = useLatest(returnFocus);

  useEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const closed = dialogOpened();
    if (typeof dialog.showModal === "function" && !dialog.open) dialog.showModal();
    if (initialFocus?.current) initialFocus.current.focus();
    const onCancel = (event: Event) => {
      event.preventDefault();
      closeRef.current();
    };
    dialog.addEventListener("cancel", onCancel);
    const focusBack = () => {
      const back = returnRef.current ?? opener;
      if (back?.isConnected) back.focus();
    };
    return () => {
      dialog.removeEventListener("cancel", onCancel);
      closed();
      // The page behind can't take the focus before this.
      if (dialog.open) dialog.close();
      focusBack();
    };
  }, [initialFocus, closeRef, returnRef]);

  return (
    <dialog
      ref={ref}
      className={`sy-dialog${className ? ` ${className}` : ""}`}
      data-size={size}
      aria-labelledby={titleId}
      {...(description ? { "aria-describedby": descId } : {})}
    >
      <div className="sy-dialog-inner">
        {top}
        <header className="sy-dialog-header">
          <h2 id={titleId} className={hideTitle ? "sy-visually-hidden" : undefined}>
            {title}
          </h2>
        </header>
        <div className="sy-dialog-body">
          {description && (
            <p id={descId} className="sy-muted" style={{ marginBottom: "var(--sy-space-3)" }}>
              {description}
            </p>
          )}
          {children}
        </div>
        {footer && <footer className="sy-dialog-footer">{footer}</footer>}
      </div>
    </dialog>
  );
}

/** What a confirmation asks. */
export interface ConfirmRequest {
  title: string;
  body: ReactNode;
  confirmLabel: string;
  /** Red confirm button for destructive actions. */
  danger?: boolean;
  /** Ask to type this exact text before confirming (for the most destructive actions). */
  typeToConfirm?: string;
  /** Optional checkboxes shown under the body, returned in the answer. */
  options?: readonly { id: string; label: string; initial: boolean }[];
}

/** The answer: `null` when cancelled, else the chosen options. */
export type ConfirmAnswer = Record<string, boolean> | null;

interface PendingConfirm extends ConfirmRequest {
  resolve: (answer: ConfirmAnswer) => void;
}

const useConfirmStore = create<{ pending: PendingConfirm | null }>(() => ({ pending: null }));

/**
 * Ask before a destructive or important action (spec 0011's guard). Resolves
 * with the ticked options, or `null` when you cancel.
 */
export function confirm(request: ConfirmRequest): Promise<ConfirmAnswer> {
  const current = useConfirmStore.getState().pending;
  current?.resolve(null);
  return new Promise((resolve) => {
    useConfirmStore.setState({ pending: { ...request, resolve } });
  });
}

/** Mounted once in the shell; renders the current confirmation. */
export function ConfirmHost() {
  const pending = useConfirmStore((s) => s.pending);
  if (!pending) return null;
  return <ConfirmDialog key={pending.title + pending.confirmLabel} request={pending} />;
}

function ConfirmDialog({ request }: { request: PendingConfirm }) {
  const c = strings.ui.common;
  const cancelRef = useRef<HTMLButtonElement>(null);
  const confirmRef = useRef<HTMLButtonElement>(null);
  const [typed, setTyped] = useState("");
  const [chosen, setChosen] = useState<Record<string, boolean>>(() =>
    Object.fromEntries((request.options ?? []).map((o) => [o.id, o.initial])),
  );
  const finish = (answer: ConfirmAnswer) => {
    useConfirmStore.setState({ pending: null });
    request.resolve(answer);
  };
  const blocked = request.typeToConfirm !== undefined && typed !== request.typeToConfirm;
  return (
    <Dialog
      title={request.title}
      size="sm"
      onClose={() => {
        finish(null);
      }}
      // Return does the thing you asked for, unless it can't be undone.
      initialFocus={request.danger ? cancelRef : confirmRef}
      footer={
        <>
          <Button
            ref={cancelRef}
            onClick={() => {
              finish(null);
            }}
          >
            {c.cancel}
          </Button>
          <Button
            ref={confirmRef}
            variant={request.danger ? "danger" : "primary"}
            disabled={blocked}
            onClick={() => {
              finish(chosen);
            }}
          >
            {request.confirmLabel}
          </Button>
        </>
      }
    >
      <div className="sy-stack">
        <div>{request.body}</div>
        {(request.options ?? []).map((o) => (
          <label key={o.id} className="sy-check">
            <input
              type="checkbox"
              checked={chosen[o.id] ?? false}
              onChange={(e) => {
                setChosen((prev) => ({ ...prev, [o.id]: e.target.checked }));
              }}
            />
            <span>{o.label}</span>
          </label>
        ))}
        {request.typeToConfirm !== undefined && (
          <TextField
            label={c.typeToConfirm(request.typeToConfirm)}
            value={typed}
            autoComplete="off"
            spellCheck={false}
            onChange={(e) => {
              setTyped(e.target.value);
            }}
          />
        )}
      </div>
    </Dialog>
  );
}
