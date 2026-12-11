// Queue positions (spec 0022, AC-4), refreshed as runs change.

import { create } from "zustand";
import { engine } from "../../engine/client.ts";
import { useEngineStore } from "../../engine/store.ts";

export const useQueue = create<{ positions: Record<string, number> }>(() => ({ positions: {} }));

let timer: ReturnType<typeof setTimeout> | undefined;
export function refreshQueue(): void {
  clearTimeout(timer);
  timer = setTimeout(() => {
    engine
      .call("queue.list", {})
      .then((r) => {
        useQueue.setState({ positions: Object.fromEntries(r.queued.map((q) => [q.workspace_id, q.position])) });
      })
      .catch(() => {});
  }, 200);
}

engine.on("run.status", refreshQueue);
engine.on("workspace.changed", ({ workspace }) => {
  if (workspace.status === "queued") refreshQueue();
});
useEngineStore.subscribe((s) => {
  if (s.connection?.state === "connected") refreshQueue();
});
