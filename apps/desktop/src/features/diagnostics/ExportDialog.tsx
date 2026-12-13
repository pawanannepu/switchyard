// Export diagnostics (spec 0005, AC-10, AC-15, AC-16): see what a support
// bundle holds, leave out what you like, and save it.

import { useEffect, useRef, useState } from "react";
import { log } from "../../log.ts";
import { strings } from "../../strings.ts";
import { Banner, Button, Checkbox, Dialog, Spinner } from "../../ui/index.ts";
import { type DiagnosticsHost, type Prepared, diagnosticsHost, hostError } from "./host.ts";
import { closeExport, openExport, useDiagnosticsStore } from "./store.ts";
import "./diagnostics.css";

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
  const contentRef = useRef<HTMLDivElement>(null);
  const focusTick = useDiagnosticsStore((s) => s.focusTick);
  const opener = useDiagnosticsStore((s) => s.opener);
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

  // Asked for again while open: bring it back to your attention.
  useEffect(() => {
    if (focusTick > 0) contentRef.current?.focus();
  }, [focusTick]);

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
    <Dialog
      title={t.title}
      description={t.note}
      size="lg"
      onClose={closeExport}
      returnFocus={opener}
      footer={
        <>
          <Button onClick={closeExport}>{saved ? t.close : t.cancel}</Button>
          <Button variant="primary" disabled={phase.kind !== "ready" || busy} onClick={() => void save()}>
            {busy ? t.saving : t.save}
          </Button>
        </>
      }
    >
      <div ref={contentRef} className="sy-stack sy-export-content" tabIndex={-1}>
        {phase.kind === "preparing" && <Spinner label={t.preparing} />}
        {phase.kind === "failed" && <Banner tone="danger">{phase.message}</Banner>}

        {phase.kind === "ready" && (
          <div className="sy-export">
            <div className="sy-export-list">
              <fieldset>
                <legend className="sy-field-label">{t.files}</legend>
                <ul>
                  {phase.bundle.files.map((file) => (
                    <li key={file.path} data-selected={viewing?.path === file.path}>
                      <Checkbox
                        label={
                          <>
                            <code>{file.path}</code>
                            <span className="sy-faint sy-small">
                              {" "}
                              {t.size(file.bytes)}
                              {file.fixed && ` · ${t.alwaysIncluded}`}
                            </span>
                          </>
                        }
                        checked={file.fixed || !excluded.has(file.path)}
                        disabled={file.fixed}
                        onChange={() => {
                          toggle(file.path);
                        }}
                      />
                      <Button
                        size="sm"
                        variant="ghost"
                        aria-label={`${t.view} ${file.path}`}
                        aria-pressed={viewing?.path === file.path}
                        onClick={() => void view(file.path, 0)}
                      >
                        {t.view}
                      </Button>
                    </li>
                  ))}
                </ul>
              </fieldset>
              {phase.bundle.left_out.length > 0 && (
                <section className="sy-faint sy-small" aria-label={t.leftOut}>
                  <h3>{t.leftOut}</h3>
                  <ul>
                    {phase.bundle.left_out.map((f) => (
                      <li key={f.name}>
                        <code>{f.name}</code> {t.size(f.bytes)}
                      </li>
                    ))}
                  </ul>
                </section>
              )}
              {phase.bundle.skipped.length > 0 && (
                <section className="sy-faint sy-small" aria-label={t.skipped}>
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
              {!phase.bundle.engine.included && (
                <p className="sy-faint sy-small">{t.engineLeftOut(phase.bundle.engine.reason)}</p>
              )}
            </div>

            <div className="sy-export-viewer">
              {viewing ? (
                <div
                  className="sy-export-text"
                  role="textbox"
                  aria-readonly="true"
                  aria-multiline="true"
                  aria-label={t.viewing(viewing.path)}
                  tabIndex={0}
                  data-testid="bundle-viewer"
                >
                  {viewing.text}
                </div>
              ) : (
                <p className="sy-faint">{t.noneChosen}</p>
              )}
              {viewing && viewing.next !== null && (
                <Button size="sm" onClick={() => void view(viewing.path, viewing.next ?? 0)}>
                  {t.showMore}
                </Button>
              )}
            </div>
          </div>
        )}

        {error && <Banner tone="danger">{error}</Banner>}
        {saved && (
          <Banner
            action={
              <Button size="sm" onClick={() => void reveal(saved)}>
                {t.showInFinder}
              </Button>
            }
          >
            {t.saved(saved)}
          </Banner>
        )}
      </div>
    </Dialog>
  );
}
