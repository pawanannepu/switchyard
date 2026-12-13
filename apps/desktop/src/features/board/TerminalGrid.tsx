// The board's Terminals view (spec 0008, AC-4; spec 0032, AC-10): every live
// agent's terminal side by side, as small as it must be to fit. Looking at
// one never changes its size. Only those in sight stay attached, at most 12.

import "@xterm/xterm/css/xterm.css";
import { Link } from "@tanstack/react-router";
import { memo, useEffect, useMemo, useRef, useState } from "react";
import type { Workspace } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { useEngineStore } from "../../engine/store.ts";
import { log } from "../../log.ts";
import { strings } from "../../strings.ts";
import { RunTerminal } from "../../terminal/RunTerminal.ts";
import { registerTerminal } from "../../terminal/registry.ts";
import { AgentTile, EmptyState, Icon, StatusMark } from "../../ui/index.ts";
import { Age, Elapsed } from "../../ui/time.tsx";
import { sortedPending, useApprovals } from "../approvals/store.ts";
import { agentName, useWorkStore } from "../work/store.ts";
import { QuickActions } from "./QuickActions.tsx";

const g = strings.work.boardGrid;
const MAX_ATTACHED = 12;
let attached = 0;

const LiveCell = memo(function LiveCell({ id }: { id: string }) {
  const ws = useWorkStore((s) => s.workspaces[id]);
  const agent = useWorkStore((s) => (ws ? agentName(s.agents, ws.agent_id) : ""));
  const pending = useApprovals((s) => s.pending);
  const approval = useMemo(() => sortedPending(pending).find((a) => a.workspace_id === id), [pending, id]);
  const cell = useRef<HTMLElement>(null);
  const host = useRef<HTMLDivElement>(null);
  const terminal = useRef<RunTerminal | null>(null);
  const [visible, setVisible] = useState(false);
  const runId = ws?.live_run_id ?? null;
  // Attach again after a reconnect: the stream ended with the old connection.
  const connections = useEngineStore((s) => s.connections);

  useEffect(() => {
    const el = cell.current;
    if (!el) return;
    const observer = new IntersectionObserver(
      (entries) => {
        setVisible(entries.some((e) => e.isIntersecting));
      },
      { rootMargin: "120px" },
    );
    observer.observe(el);
    return () => {
      observer.disconnect();
    };
  }, []);

  useEffect(() => {
    const el = host.current;
    if (!visible || !runId || !el || attached >= MAX_ATTACHED) return;
    attached += 1;
    const term = new RunTerminal(engine, runId, el, { mode: "preview", label: g.typeTo(agent) });
    terminal.current = term;
    const unregister = registerTerminal(term);
    term.attach().catch((error: unknown) => {
      log.warn("could not show a live terminal", error);
    });
    const observer = new ResizeObserver(() => {
      term.fitSoon();
    });
    observer.observe(el);
    return () => {
      attached -= 1;
      observer.disconnect();
      unregister();
      terminal.current = null;
      term.dispose();
    };
  }, [visible, runId, connections, agent]);

  if (!ws) return null;
  const status = strings.ui.status[ws.status];
  const since = ws.status_since ?? ws.created_at;
  return (
    <section ref={cell} className="sy-grid-cell" aria-label={`${ws.title}, ${status}`}>
      <header className="sy-grid-cell-head">
        <StatusMark status={ws.status} label={status} />
        <Link to="/workspace/$workspaceId" params={{ workspaceId: ws.id }} className="sy-truncate">
          {ws.title}
        </Link>
        <span className="sy-grid-cell-line sy-truncate sy-spacer">{ws.detail}</span>
        <span className="sy-grid-cell-line">
          {ws.status === "running" ? <Elapsed since={since} /> : <Age at={since} />}
        </span>
        <AgentTile id={ws.agent_id} name={agent} />
      </header>
      {/* The terminal inside takes the keyboard by Tab; a click is a shortcut to it. */}
      {/* eslint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-static-element-interactions */}
      <div
        className="sy-grid-cell-screen"
        title={g.typeTo(agent)}
        onClick={() => {
          terminal.current?.focus();
        }}
      >
        <div ref={host} className="sy-grid-cell-term" />
      </div>
      <div className="sy-grid-cell-actions">
        <QuickActions ws={ws} approval={approval} />
      </div>
    </section>
  );
});

export function TerminalGrid({ workspaces }: { workspaces: readonly Workspace[] }) {
  const live = workspaces.filter((w) => w.live_run_id);
  if (live.length === 0) {
    return <EmptyState icon={<Icon.Terminal size={28} />} title={g.empty} body={g.emptyBody} />;
  }
  return (
    <div className="sy-grid">
      {live.map((w) => (
        <LiveCell key={w.id} id={w.id} />
      ))}
    </div>
  );
}
