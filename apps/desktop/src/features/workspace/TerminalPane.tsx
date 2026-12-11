// The workspace terminal (spec 0007, AC-13): the live run through xterm.js,
// or an ended run's saved output.

import "@xterm/xterm/css/xterm.css";
import { useEffect, useRef, useState } from "react";
import { engine } from "../../engine/client.ts";
import { log } from "../../log.ts";
import { strings } from "../../strings.ts";
import { LogTerminal } from "../../terminal/LogTerminal.ts";
import { RunTerminal, type StreamState } from "../../terminal/RunTerminal.ts";
import { registerTerminal } from "../../terminal/registry.ts";
import { Banner, Button } from "../../ui/index.ts";

const t = strings.work.workspace;

export function TerminalPane({
  runId,
  live,
  logBytes,
  label,
  focusKey,
}: {
  runId: string;
  live: boolean;
  logBytes: number;
  label: string;
  /** Changes when the pane should take focus (switching to the tab). */
  focusKey?: number;
}) {
  const host = useRef<HTMLDivElement>(null);
  const terminal = useRef<RunTerminal | LogTerminal | null>(null);
  const [state, setState] = useState<StreamState>("attaching");
  const [gone, setGone] = useState(false);

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    setGone(false);
    let cleanup = () => {};
    if (live) {
      const term = new RunTerminal(engine, runId, el, { fontSize: 12, scrollback: 10000, label });
      term.onStateChange = setState;
      terminal.current = term;
      const unregister = registerTerminal(term);
      term.attach().catch((error: unknown) => {
        // The run ended between the board's view and the attach: show its log.
        log.warn("attach failed, showing the saved log", error);
        term.dispose();
        unregister();
        const saved = new LogTerminal(engine, runId, el);
        terminal.current = saved;
        saved.load(Number.MAX_SAFE_INTEGER).catch(() => {
          setGone(true);
        });
      });
      cleanup = () => {
        unregister();
        terminal.current?.dispose();
      };
    } else {
      const saved = new LogTerminal(engine, runId, el);
      terminal.current = saved;
      saved.load(logBytes).catch(() => {
        setGone(true);
      });
      cleanup = () => {
        saved.dispose();
      };
    }
    const observer = new ResizeObserver(() => {
      terminal.current?.fitNow();
    });
    observer.observe(el);
    return () => {
      observer.disconnect();
      cleanup();
      terminal.current = null;
    };
  }, [runId, live, logBytes, label]);

  useEffect(() => {
    if (focusKey !== undefined) terminal.current?.term.focus();
  }, [focusKey]);

  return (
    <div className="sy-term-wrap">
      {gone && <Banner tone="warning">{t.logUnavailable}</Banner>}
      <div ref={host} className="sy-term-host" role="region" aria-label={label} />
      {live && state === "paused" && (
        <div className="terminal-paused">
          <p>{t.paused}</p>
          <Button
            onClick={() => {
              if (terminal.current instanceof RunTerminal) terminal.current.resume();
            }}
          >
            {t.resume}
          </Button>
        </div>
      )}
    </div>
  );
}
