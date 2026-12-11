import { afterEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

async function loadInTauri() {
  vi.resetModules();
  Object.defineProperty(window, "__TAURI_INTERNALS__", { value: {}, configurable: true });
  return import("./log.ts");
}

describe("log", () => {
  afterEach(() => {
    invoke.mockClear();
    Reflect.deleteProperty(window, "__TAURI_INTERNALS__");
  });

  it("should cut on a UTF-8 boundary and add the truncated marker", async () => {
    const { cut } = await loadInTauri();
    expect(cut("abc", 10)).toBe("abc");
    // "é" is two bytes: 5 bytes fit two of them, and the third is cut whole.
    expect(cut("ééé", 5)).toBe("éé [truncated 2 bytes]");
  });

  it("should send error with the cut message and the stack to log_ui", async () => {
    const { log } = await loadInTauri();
    const error = new Error("boom");
    log.error("x".repeat(3000), error);
    expect(invoke).toHaveBeenCalledWith("log_ui", {
      level: "error",
      message: `${"x".repeat(2048)} [truncated 952 bytes]`,
      stack: error.stack,
    });
  });

  it("should send warn without a stack when there is no error", async () => {
    const { log } = await loadInTauri();
    log.warn("careful");
    expect(invoke).toHaveBeenCalledWith("log_ui", { level: "warn", message: "careful" });
  });

  it("should send uncaught errors and unhandled rejections", async () => {
    const { installGlobalHandlers } = await loadInTauri();
    const target = new EventTarget() as Window;
    installGlobalHandlers(target);
    target.dispatchEvent(new ErrorEvent("error", { message: "kaboom" }));
    const rejection = new Event("unhandledrejection") as PromiseRejectionEvent;
    Object.defineProperty(rejection, "reason", { value: new Error("nope") });
    target.dispatchEvent(rejection);
    expect(invoke).toHaveBeenCalledWith("log_ui", expect.objectContaining({ level: "error", message: "kaboom" }));
    expect(invoke).toHaveBeenCalledWith(
      "log_ui",
      expect.objectContaining({ level: "error", message: "unhandled rejection: nope" }),
    );
  });
});
