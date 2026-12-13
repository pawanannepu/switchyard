import { engine } from "../engine/client.ts";
import type { RunTerminal } from "./RunTerminal.ts";

/** Routes a run's output to the terminal that shows it. */
const terminals = new Map<string, RunTerminal>();

// What a terminal shows is a picture, so the browser tests read it from here.
if (__SWITCHYARD_DEVTOOLS__) (globalThis as Record<string, unknown>).__SY_TERMINALS__ = terminals;

/** A terminal that opens again this soon keeps its stream. */
const DETACH_DELAY_MS = 1000;

engine.on("run.output", (chunk) => terminals.get(chunk.run_id)?.handleOutput(chunk));
engine.on("run.resized", ({ run_id, cols, rows }) => terminals.get(run_id)?.handleResized({ cols, rows }));
engine.on("run.resync_needed", ({ run_id }) => terminals.get(run_id)?.handleResync());

/** Send a run's output to `terminal` until the returned function is called. */
export function registerTerminal(terminal: RunTerminal): () => void {
  const { runId } = terminal;
  terminals.set(runId, terminal);
  return () => {
    if (terminals.get(runId) !== terminal) return;
    terminals.delete(runId);
    // Nobody looks at it any more, so the engine needn't send it.
    setTimeout(() => {
      if (!terminals.has(runId)) void engine.call("run.detach", { run_id: runId }).catch(() => {});
    }, DETACH_DELAY_MS);
  };
}
