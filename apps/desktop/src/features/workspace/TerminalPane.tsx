// The workspace terminal (spec 0007, AC-13; spec 0032, AC-8 to AC-11): the
// live run, or what an ended one showed last.

import "@xterm/xterm/css/xterm.css";
import { useEffect, useId, useRef, useState } from "react";
import { RpcError } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { useEngineStore } from "../../engine/store.ts";
import { log } from "../../log.ts";
import { strings } from "../../strings.ts";
import { RunTerminal, type StreamState } from "../../terminal/RunTerminal.ts";
import { openLink } from "../../terminal/openLink.ts";
import { registerTerminal } from "../../terminal/registry.ts";
import { Button, EmptyState, Icon, formatShortcut, useCommands } from "../../ui/index.ts";
import { FindBar } from "./FindBar.tsx";

const t = strings.terminal;

export function TerminalPane({
  runId,
  live,
  label,
  focusKey,
}: {
  runId: string;
  live: boolean;
  label: string;
  /** Counts up when the terminal should take focus. It never does by itself:
      an Enter meant for something else would answer the agent. */
  focusKey?: number;
}) {
  const hintId = useId();
  const host = useRef<HTMLDivElement>(null);
  const terminal = useRef<RunTerminal | null>(null);
  const [state, setState] = useState<StreamState>("attaching");
  const [gone, setGone] = useState(false);
  const [following, setFollowing] = useState(true);
  const [address, setAddress] = useState<string | null>(null);
  const [finding, setFinding] = useState<RunTerminal | null>(null);
  // Attach again after a reconnect: the stream ended with the old connection.
  const connections = useEngineStore((s) => s.connections);

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const term = new RunTerminal(engine, runId, el, { label });
    term.onStateChange = setState;
    term.onFollowing = setFollowing;
    term.onHover = setAddress;
    term.onLink = (link) => void openLink(link);
    terminal.current = term;
    const unregister = registerTerminal(term);
    const showEnded = () => {
      term
        .showEnded()
        .then(() => {
          setGone(false);
        })
        .catch((error: unknown) => {
          log.warn("could not show a run's last screen", error);
          // Only the engine can know that nothing is left.
          setGone(error instanceof RpcError);
        });
    };
    if (live) {
      // The run can end between the board's view and the attach.
      term.attach().catch(showEnded);
    } else {
      showEnded();
    }
    const observer = new ResizeObserver(() => {
      term.fitSoon();
    });
    observer.observe(el);
    return () => {
      observer.disconnect();
      unregister();
      terminal.current = null;
      term.dispose();
      setFinding(null);
    };
  }, [runId, live, label, connections]);

  useEffect(() => {
    if (focusKey !== undefined && focusKey > 0) terminal.current?.focus();
  }, [focusKey]);

  useCommands([
    {
      id: "terminal.find",
      title: t.find,
      group: "workspace",
      shortcut: "mod+f",
      whileTyping: true,
      run: () => {
        setFinding(terminal.current);
      },
    },
  ]);

  if (gone) return <EmptyState icon={<Icon.Terminal size={28} />} title={t.gone} />;
  return (
    <div className="sy-term" data-state={state}>
      <div ref={host} className="sy-term-host" role="region" aria-label={label} aria-describedby={hintId} />
      <span id={hintId} className="sy-visually-hidden">
        {t.leave}
      </span>
      {finding && (
        <FindBar
          terminal={finding}
          onClose={() => {
            setFinding(null);
          }}
        />
      )}
      {address && (
        <p className="sy-term-link" role="status">
          <span className="sy-term-link-hint">{t.linkHint(formatShortcut("mod").join(""))}</span>
          <span className="sy-truncate">{address}</span>
        </p>
      )}
      {!following && (
        <Button
          size="sm"
          className="sy-term-latest"
          icon={<Icon.ArrowDown />}
          onClick={() => {
            terminal.current?.scrollToLatest();
            terminal.current?.focus();
          }}
        >
          {t.latest}
        </Button>
      )}
      {state === "paused" && (
        <div className="sy-term-paused">
          <p>{t.paused}</p>
          <Button
            variant="primary"
            onClick={() => {
              terminal.current?.resume();
            }}
          >
            {t.resume}
          </Button>
        </div>
      )}
    </div>
  );
}
