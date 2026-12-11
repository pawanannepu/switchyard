// The board's Terminals view (spec 0008, AC-4, AC-5): the live terminal of
// every running workspace side by side. Only visible terminals stay
// attached, at most 12.

import "@xterm/xterm/css/xterm.css";
import { Link } from "@tanstack/react-router";
import { memo, useEffect, useRef, useState } from "react";
import type { Workspace } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { strings } from "../../strings.ts";
import { RunTerminal } from "../../terminal/RunTerminal.ts";
import { registerTerminal } from "../../terminal/registry.ts";
import { EmptyState, Icon, StatusBadge } from "../../ui/index.ts";
import { useWorkStore } from "../work/store.ts";

const MAX_ATTACHED = 12;
let attached = 0;

const LiveCell = memo(function LiveCell({ id }: { id: string }) {
  const ws = useWorkStore((s) => s.workspaces[id]);
  const cell = useRef<HTMLDivElement>(null);
  const host = useRef<HTMLDivElement>(null);
  const [visible, setVisible] = useState(false);
  const runId = ws?.live_run_id ?? null;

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
    const term = new RunTerminal(engine, runId, el, { fontSize: 10, scrollback: 1000 });
    const unregister = registerTerminal(term);
    void term.attach().catch(() => {});
    const observer = new ResizeObserver(() => {
      term.fitNow();
    });
    observer.observe(el);
    return () => {
      attached -= 1;
      observer.disconnect();
      unregister();
      term.dispose();
    };
  }, [visible, runId]);

  if (!ws) return null;
  return (
    <section ref={cell} className="sy-grid-cell" aria-label={ws.title}>
      <header className="sy-grid-cell-head">
        <StatusBadge status={ws.status} />
        <Link to="/workspace/$workspaceId" params={{ workspaceId: ws.id }} className="sy-truncate">
          {ws.title}
        </Link>
      </header>
      <div ref={host} className="sy-grid-cell-term" />
    </section>
  );
});

export function TerminalGrid({ workspaces }: { workspaces: readonly Workspace[] }) {
  const live = workspaces.filter((w) => w.live_run_id);
  if (live.length === 0) {
    return (
      <EmptyState
        icon={<Icon.Terminal size={28} />}
        title={strings.work.boardGrid.empty}
        body={strings.work.boardGrid.emptyBody}
      />
    );
  }
  return (
    <div className="sy-grid">
      {live.map((w) => (
        <LiveCell key={w.id} id={w.id} />
      ))}
    </div>
  );
}
