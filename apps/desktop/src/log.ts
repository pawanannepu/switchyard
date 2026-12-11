import { invoke } from "@tauri-apps/api/core";

/**
 * The only way the UI logs (spec 0005, AC-9). Errors and warnings reach the
 * host's `app.log` through the `log_ui` command, where they pass the same
 * scrubber as every other line. A dev build also writes to the console.
 * Never pass prompts, agent output, environment values or file contents.
 */

const inTauri = "__TAURI_INTERNALS__" in window;
const MESSAGE_BYTES = 2048;
const STACK_BYTES = 8192;

type Level = "error" | "warn";

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** Cut `text` to `limit` UTF-8 bytes on a character boundary, with the AC-6 marker. */
export function cut(text: string, limit: number): string {
  const bytes = encoder.encode(text);
  if (bytes.length <= limit) return text;
  let end = limit;
  // Back up over UTF-8 continuation bytes (10xxxxxx).
  while (end > 0 && ((bytes[end] ?? 0) & 0xc0) === 0x80) end -= 1;
  return `${decoder.decode(bytes.subarray(0, end))} [truncated ${String(bytes.length - end)} bytes]`;
}

function stackOf(error: unknown): string | undefined {
  return error instanceof Error && error.stack ? error.stack : undefined;
}

function send(level: Level, message: string, error?: unknown): void {
  if (import.meta.env.DEV) {
    console[level](message, ...(error === undefined ? [] : [error]));
  }
  if (!inTauri) return;
  const stack = stackOf(error);
  void invoke("log_ui", {
    level,
    message: cut(message, MESSAGE_BYTES),
    ...(stack === undefined ? {} : { stack: cut(stack, STACK_BYTES) }),
  }).catch(() => undefined);
}

export const log = {
  /** Something failed that you will notice. */
  error(message: string, error?: unknown): void {
    send("error", message, error);
  },
  /** Something went wrong and was handled. */
  warn(message: string, error?: unknown): void {
    send("warn", message, error);
  },
};

function reasonMessage(reason: unknown): string {
  if (reason instanceof Error) return reason.message;
  return typeof reason === "string" ? reason : "a promise was rejected";
}

/** Send uncaught errors and unhandled rejections to `app.log`. */
export function installGlobalHandlers(target: Window = window): void {
  target.addEventListener("error", (event: ErrorEvent) => {
    log.error(event.message || "uncaught error", event.error);
  });
  target.addEventListener("unhandledrejection", (event: PromiseRejectionEvent) => {
    log.error(`unhandled rejection: ${reasonMessage(event.reason)}`, event.reason);
  });
}
