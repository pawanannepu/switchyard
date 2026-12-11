import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** One file of a prepared bundle. `bytes` is its size after redaction. */
export interface BundleFile {
  path: string;
  bytes: number;
  /** README.txt and system.json: always saved. */
  fixed: boolean;
}

/** `diagnostics_prepare`'s answer (spec 0005, *API surface*). */
export interface Prepared {
  request_id: string;
  id: string;
  created_at: string;
  engine: { included: true } | { included: false; reason: string };
  files: BundleFile[];
  /** Older logs the 20 MiB budget left out, with their size on disk. */
  left_out: { name: string; bytes: number }[];
  skipped: string[];
}

/** One page of a file's redacted text. */
export interface Page {
  text: string;
  next_offset: number | null;
  total_bytes: number;
}

/** What the export dialog needs from the app host. */
export interface DiagnosticsHost {
  takeRequest(): Promise<boolean>;
  prepare(requestId: string): Promise<Prepared>;
  read(id: string, path: string, offset: number): Promise<Page>;
  /** `null` when you cancelled the save dialog. */
  save(id: string, exclude: string[]): Promise<string | null>;
  reveal(path: string): Promise<void>;
  discard(id: string): Promise<void>;
  /** The Help menu's Export Diagnostics…; returns an unsubscribe. */
  onOpen(handler: () => void): () => void;
}

const tauriHost: DiagnosticsHost = {
  async takeRequest() {
    const answer = await invoke<{ requested: boolean }>("diagnostics_take_request");
    return answer.requested;
  },
  prepare: (requestId) => invoke<Prepared>("diagnostics_prepare", { requestId }),
  read: (id, path, offset) => invoke<Page>("diagnostics_read", { id, path, offset }),
  async save(id, exclude) {
    const answer = await invoke<{ saved: string | null }>("diagnostics_save", { id, exclude });
    return answer.saved;
  },
  reveal: (path) => invoke("diagnostics_reveal", { path }),
  discard: (id) => invoke("diagnostics_discard", { id }),
  onOpen(handler) {
    const stop = listen("diagnostics:open", () => {
      handler();
    });
    return () =>
      void stop.then((unlisten) => {
        unlisten();
      });
  },
};

declare global {
  interface Window {
    /** Devtools builds only: a stand in host, so Playwright can drive the dialog through the dev bridge. */
    __SY_DIAGNOSTICS_HOST__?: DiagnosticsHost;
  }
}

/**
 * The app host, or `null` in a plain browser (the dev bridge has no host to
 * build a bundle). Devtools builds take a stand in from the page, for e2e tests.
 */
export function diagnosticsHost(): DiagnosticsHost | null {
  if ("__TAURI_INTERNALS__" in window) return tauriHost;
  if (__SWITCHYARD_DEVTOOLS__) return window.__SY_DIAGNOSTICS_HOST__ ?? null;
  return null;
}

/** The host's error codes (strings), as the dialog shows them. */
export type HostErrorCode =
  "logs_unreadable" | "stale" | "not_found" | "bad_offset" | "fixed_excluded" | "write_failed" | "reveal_failed";

/** Split a host error like `write_failed: disk full` into its code and detail. */
export function hostError(error: unknown): { code: HostErrorCode | null; detail: string } {
  const text = typeof error === "string" ? error : error instanceof Error ? error.message : String(error);
  const [head = "", ...rest] = text.split(": ");
  const codes: readonly HostErrorCode[] = [
    "logs_unreadable",
    "stale",
    "not_found",
    "bad_offset",
    "fixed_excluded",
    "write_failed",
    "reveal_failed",
  ];
  const code = codes.find((c) => c === head) ?? null;
  return { code, detail: code ? rest.join(": ") : text };
}
