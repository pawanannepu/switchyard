// Times that keep themselves right. Everything that ticks at the same pace
// shares one timer.

import { useCallback, useSyncExternalStore } from "react";
import { formatAge, formatDateTime, formatDuration } from "../i18n/format.ts";

interface Clock {
  now: number;
  timer: ReturnType<typeof setInterval>;
  listeners: Set<() => void>;
}

const clocks = new Map<number, Clock>();

function listen(every: number, listener: () => void): () => void {
  let clock = clocks.get(every);
  if (!clock) {
    const started: Clock = {
      now: Date.now(),
      listeners: new Set(),
      timer: setInterval(() => {
        started.now = Date.now();
        for (const tell of started.listeners) tell();
      }, every),
    };
    clock = started;
    clocks.set(every, clock);
  }
  const { listeners, timer } = clock;
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
    if (listeners.size > 0) return;
    clearInterval(timer);
    clocks.delete(every);
  };
}

/** The current time, again every `every` ms. */
export function useNow(every: number): number {
  const subscribe = useCallback((listener: () => void) => listen(every, listener), [every]);
  // Between ticks every reader gets the same value, as React needs.
  return useSyncExternalStore(subscribe, () => clocks.get(every)?.now ?? Math.floor(Date.now() / every) * every);
}

/** How long ago something was, in a word: 12m. */
export function Age({ at, label }: { at: number; label?: (when: string) => string }) {
  const now = useNow(10_000);
  const when = formatDateTime(at);
  return (
    <time className="sy-tabular" dateTime={new Date(at).toISOString()} title={label ? label(when) : when}>
      {formatAge(now - at)}
    </time>
  );
}

/** How long something has been going on, to the second: 4m 12s. */
export function Elapsed({ since }: { since: number }) {
  const now = useNow(1000);
  return (
    <time className="sy-tabular" title={formatDateTime(since)}>
      {formatDuration(Math.max(0, now - since))}
    </time>
  );
}
