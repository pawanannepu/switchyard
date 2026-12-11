import { useEffect, useId, useRef, useState } from "react";
import { log } from "../../log.ts";
import { strings } from "../../strings.ts";
import { type DiagnosticsHost, type Prepared, diagnosticsHost, hostError } from "./host.ts";
import { closeExport, openExport, useDiagnosticsStore } from "./store.ts";

const t = strings.diagnostics;

/** Turn a host error into the text the dialog shows. */
export function describeError(error: unknown): string {
  const { code, detail } = hostError(error);
  switch (code) {
    case "logs_unreadable":
      return t.errors.logs_unreadable;
    case "stale":
      return t.errors.stale;
    case "not_found":
      return t.errors.not_found;
    case "bad_offset":
      return t.errors.bad_offset;
    case "fixed_excluded":
      return t.errors.fixed_excluded;
    case "write_failed":
      return t.errors.write_failed(detail);
    case "reveal_failed":
      return t.errors.reveal_failed;
    case null:
      return t.errors.unknown(detail);
  }
}

function newRequestId(): string {
  return typeof crypto.randomUUID === "function"
    ? crypto.randomUUID()
    : `${String(Date.now())}-${String(Math.random())}`;
}

const FOCUSABLE = 'button:not([disabled]), input:not([disabled]), [tabindex]:not([tabindex="-1"])';

type Phase = { kind: "preparing" } | { kind: "ready"; bundle: Prepared } | { kind: "failed"; message: string };

interface Viewing {
  path: string;
  text: string;
  next: number | null;
}

/**
 * Mounted once in the layout: opens the dialog from the Help menu (also for a
 * click made before the UI loaded) and renders it while open.
 */
export function DiagnosticsRoot() {
  const [host] = useState(diagnosticsHost);
  const open = useDiagnosticsStore((s) => s.open);
  useEffect(() => {
    if (!host) return;
    const take = () => {
      void host
        .takeRequest()
        .then((requested) => {
          if (requested) openExport();
        })
        .catch((error: unknown) => {
          log.warn("diagnostics request check failed", error);
        });
    };
    take();
    return host.onOpen(() => {
      take();
      openExport();
    });
  }, [host]);
  return open && host ? <ExportDialog host={host} /> : null;
}

/** The export dialog (spec 0005, AC-15, AC-16). */
export function ExportDialog({ host }: { host: DiagnosticsHost }) {
  const titleId = useId();
  const noteId = useId();
  const dialogRef = useRef<HTMLDivElement>(null);
  const focusTick = useDiagnosticsStore((s) => s.focusTick);
  const [phase, setPhase] = useState<Phase>({ kind: "preparing" });
  const [excluded, setExcluded] = useState<ReadonlySet<string>>(new Set());
  const [viewing, setViewing] = useState<Viewing | null>(null);
  const [busy, setBusy] = useState(false);
  const [saved, setSaved] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const bundleId = phase.kind === "ready" ? phase.bundle.id : null;

  // Prepare once per open; discard a late answer and the bundle on close (AC-10, AC-18).
  useEffect(() => {
    const requestId = newRequestId();
    let alive = true;
    let staged: string | null = null;
    host
      .prepare(requestId)
      .then((bundle) => {
        if (!alive || bundle.request_id !== requestId) {
          void host.discard(bundle.id);
          return;
        }
        staged = bundle.id;
        setPhase({ kind: "ready", bundle });
      })
      .catch((e: unknown) => {
        if (alive) setPhase({ kind: "failed", message: describeError(e) });
      });
    return () => {
      alive = false;
      if (staged) void host.discard(staged);
    };
  }, [host]);

  useEffect(() => {
    dialogRef.current?.focus();
  }, [focusTick]);

  // Escape closes; Tab stays inside the dialog.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const dialog = dialogRef.current;
      if (!dialog) return;
      if (event.key === "Escape") {
        event.preventDefault();
        closeExport();
        return;
      }
      if (event.key !== "Tab") return;
      const items = [...dialog.querySelectorAll<HTMLElement>(FOCUSABLE)];
      const first = items[0];
      const last = items[items.length - 1];
      if (!first || !last) {
        event.preventDefault();
        return;
      }
      const active = document.activeElement;
      if (event.shiftKey && (active === first || active === dialog)) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && (active === last || !dialog.contains(active))) {
        event.preventDefault();
        first.focus();
      }
    };
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("keydown", onKey);
    };
  }, []);

  const view = async (path: string, offset: number) => {
    if (!bundleId) return;
    setError(null);
    try {
      const page = await host.read(bundleId, path, offset);
      setViewing((prev) => ({
        path,
        text: offset > 0 && prev?.path === path ? prev.text + page.text : page.text,
        next: page.next_offset,
      }));
    } catch (e: unknown) {
      setError(describeError(e));
    }
  };

  const toggle = (path: string) => {
    setExcluded((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };

  const save = async () => {
    if (!bundleId) return;
    setBusy(true);
    setError(null);
    try {
      const path = await host.save(bundleId, [...excluded]);
      if (path !== null) setSaved(path);
    } catch (e: unknown) {
      setError(describeError(e));
    } finally {
      setBusy(false);
    }
  };

  const reveal = async (path: string) => {
    try {
      await host.reveal(path);
    } catch (e: unknown) {
      setError(describeError(e));
    }
  };

  return (
    <div className="modal-backdrop">
      <div
        ref={dialogRef}
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        aria-describedby={noteId}
        tabIndex={-1}
      >
        <h2 id={titleId}>{t.title}</h2>
        <p id={noteId} className="message">
          {t.note}
        </p>

        {phase.kind === "preparing" && (
          <p role="status" aria-live="polite">
            {t.preparing}
          </p>
        )}
        {phase.kind === "failed" && <p role="alert">{phase.message}</p>}

        {phase.kind === "ready" && (
          <>
            {!phase.bundle.engine.included && <p className="message">{t.engineLeftOut(phase.bundle.engine.reason)}</p>}
            <fieldset className="bundle-files">
              <legend>{t.files}</legend>
              <ul>
                {phase.bundle.files.map((file) => (
                  <li key={file.path}>
                    <label>
                      <input
                        type="checkbox"
                        checked={file.fixed || !excluded.has(file.path)}
                        disabled={file.fixed}
                        onChange={() => {
                          toggle(file.path);
                        }}
                      />{" "}
                      <code>{file.path}</code> · {t.size(file.bytes)}
                      {file.fixed && <span className="muted"> · {t.alwaysIncluded}</span>}
                    </label>{" "}
                    <button
                      type="button"
                      aria-label={`${t.view} ${file.path}`}
                      aria-pressed={viewing?.path === file.path}
                      onClick={() => void view(file.path, 0)}
                    >
                      {t.view}
                    </button>
                  </li>
                ))}
              </ul>
            </fieldset>

            {phase.bundle.left_out.length > 0 && (
              <section aria-label={t.leftOut}>
                <h3>{t.leftOut}</h3>
                <ul>
                  {phase.bundle.left_out.map((f) => (
                    <li key={f.name}>
                      <code>{f.name}</code> · {t.size(f.bytes)}
                    </li>
                  ))}
                </ul>
              </section>
            )}
            {phase.bundle.skipped.length > 0 && (
              <section aria-label={t.skipped}>
                <h3>{t.skipped}</h3>
                <ul>
                  {phase.bundle.skipped.map((name) => (
                    <li key={name}>
                      <code>{name}</code>
                    </li>
                  ))}
                </ul>
              </section>
            )}

            {viewing ? (
              <section className="viewer" aria-label={t.viewing(viewing.path)}>
                <div
                  className="viewer-text"
                  role="textbox"
                  aria-readonly="true"
                  aria-multiline="true"
                  aria-label={t.viewing(viewing.path)}
                  tabIndex={0}
                  data-testid="bundle-viewer"
                >
                  {viewing.text}
                </div>
                {viewing.next !== null && (
                  <button type="button" onClick={() => void view(viewing.path, viewing.next ?? 0)}>
                    {t.showMore}
                  </button>
                )}
              </section>
            ) : (
              <p className="message">{t.noneChosen}</p>
            )}
          </>
        )}

        {error && <p role="alert">{error}</p>}
        {saved && (
          <p role="status">
            {t.saved(saved)}{" "}
            <button type="button" onClick={() => void reveal(saved)}>
              {t.showInFinder}
            </button>
          </p>
        )}

        <div className="modal-actions">
          <button type="button" disabled={phase.kind !== "ready" || busy} onClick={() => void save()}>
            {busy ? t.saving : t.save}
          </button>
          <button type="button" onClick={closeExport}>
            {saved ? t.close : t.cancel}
          </button>
        </div>
      </div>
    </div>
  );
}
