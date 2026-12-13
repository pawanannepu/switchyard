import { create } from "zustand";
import type { EngineInfo, HostConnection } from "@switchyard/protocol";
import { engine } from "./client.ts";

const INFO_POLL_MS = 3000;

interface EngineState {
  /** Latest `host.connection` from the app host (or dev bridge). */
  connection: HostConnection | null;
  /** Latest `engine.info`, while connected. */
  info: EngineInfo | null;
  /**
   * How many times the engine has connected. A new connection has none of the
   * old one's streams, so whatever was open depends on this to load again.
   */
  connections: number;
}

export const useEngineStore = create<EngineState>(() => ({ connection: null, info: null, connections: 0 }));

let poll: ReturnType<typeof setInterval> | undefined;

async function refreshInfo(): Promise<void> {
  try {
    const info = await engine.call("engine.info", {});
    useEngineStore.setState({ info });
  } catch {
    // The connection state notification will explain a failure.
  }
}

engine.on("host.connection", (connection) => {
  const connected = connection.state === "connected";
  useEngineStore.setState((s) => ({
    connection,
    info: connected ? s.info : null,
    connections: connected ? s.connections + 1 : s.connections,
  }));
  clearInterval(poll);
  if (connected) {
    void refreshInfo();
    poll = setInterval(() => void refreshInfo(), INFO_POLL_MS);
  }
});
