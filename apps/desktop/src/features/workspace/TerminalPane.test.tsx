import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useEngineStore } from "../../engine/store.ts";
import { TerminalPane } from "./TerminalPane.tsx";

const { attach, dispose, handlers } = vi.hoisted(() => ({
  attach: vi.fn<(runId: string) => Promise<void>>(),
  dispose: vi.fn<() => void>(),
  handlers: new Map<string, (params: unknown) => void>(),
}));
vi.mock("../../engine/client.ts", () => ({
  engine: {
    call: () => Promise.resolve({}),
    on: (name: string, handler: (params: unknown) => void) => {
      handlers.set(name, handler);
      return () => undefined;
    },
  },
}));
// xterm needs a real layout; this is about when the pane attaches, not what it draws.
vi.mock("../../terminal/RunTerminal.ts", () => ({
  RunTerminal: class {
    constructor(
      _client: unknown,
      readonly runId: string,
    ) {}
    attach() {
      return attach(this.runId);
    }
    fitNow() {}
    dispose() {
      dispose();
    }
  },
}));

function connection(state: "connecting" | "connected") {
  act(() => {
    handlers.get("host.connection")?.({ state });
  });
}

describe("TerminalPane", () => {
  beforeEach(() => {
    vi.stubGlobal(
      "ResizeObserver",
      class {
        observe() {}
        disconnect() {}
      },
    );
    attach.mockReset().mockResolvedValue(undefined);
    dispose.mockReset();
    useEngineStore.setState({ connection: null, info: null, connections: 0 });
  });
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("attaches again when the engine reconnects, and not while it is away", () => {
    connection("connected");
    render(<TerminalPane runId="run_1" live label="Terminal" />);
    expect(attach).toHaveBeenCalledTimes(1);

    connection("connecting");
    expect(attach).toHaveBeenCalledTimes(1);

    connection("connected");
    expect(attach).toHaveBeenCalledTimes(2);
    expect(attach).toHaveBeenLastCalledWith("run_1");
    expect(dispose).toHaveBeenCalledTimes(1);
  });
});
