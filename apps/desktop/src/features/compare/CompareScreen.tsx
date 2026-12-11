// Compare a task's workspaces side by side and pick a winner (spec 0019).

import { Link, useNavigate } from "@tanstack/react-router";
import { memo, useEffect, useMemo, useState } from "react";
import type { Workspace, WorkspaceDiff } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { formatDuration, plural } from "../../i18n/format.ts";
import { strings } from "../../strings.ts";
import { Button, EmptyState, Icon, Spinner, StatusBadge, confirm, toast, useCommands } from "../../ui/index.ts";
import { errorText } from "../work/errors.ts";
import { agentName, putWorkspace, setShowClosed, useWorkStore } from "../work/store.ts";
import "./compare.css";

const t = strings.work.compare;

function useNow(active: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return;
    const id = setInterval(() => {
      setNow(Date.now());
    }, 1000);
    return () => {
      clearInterval(id);
    };
  }, [active]);
  return now;
}

function lastAgentMessage(events: { kind: string; payload: unknown }[]): string | null {
  for (let i = events.length - 1; i >= 0; i -= 1) {
    const e = events[i];
    if (e?.kind !== "message") continue;
    const p = e.payload as { role?: string; text?: string };
    if (p.role === "agent" && typeof p.text === "string") return p.text;
  }
  return null;
}

const Column = memo(function Column({
  ws,
  total,
  onPick,
}: {
  ws: Workspace;
  total: number;
  onPick: (ws: Workspace) => void;
}) {
  const agents = useWorkStore((s) => s.agents);
  const [diff, setDiff] = useState<WorkspaceDiff | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const running = ws.status === "running" || ws.status === "starting";
  const now = useNow(running);
  const stamp = `${ws.status}|${ws.latest_run?.id ?? ""}`;

  useEffect(() => {
    let alive = true;
    if (ws.state === "ready") {
      engine
        .call("workspace.diff", { workspace_id: ws.id })
        .then((d) => {
          if (alive) setDiff(d);
        })
        .catch(() => {});
    }
    engine
      .call("event.since", { cursor: 0, workspace_id: ws.id, limit: 500 })
      .then((r) => {
        if (alive) setMessage(lastAgentMessage(r.events));
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [ws.id, ws.state, stamp]);

  const started = ws.latest_run?.started_at ?? null;
  const ended = ws.latest_run?.ended_at ?? null;
  const elapsed = started ? (ended ?? now) - started : null;
  const adds = diff?.files.reduce((n, f) => n + f.additions, 0) ?? 0;
  const dels = diff?.files.reduce((n, f) => n + f.deletions, 0) ?? 0;
  const model = typeof ws.agent_options.model === "string" ? ws.agent_options.model : null;

  return (
    <section
      className="sy-compare-col"
      aria-label={`${agentName(agents, ws.agent_id)}${model ? ` ${model}` : ""}`}
      data-outcome={ws.outcome ?? undefined}
    >
      <header className="sy-compare-head">
        <StatusBadge status={ws.status} />
        {ws.outcome === "winner" && (
          <span className="sy-status" data-tone="merged">
            {t.winner}
          </span>
        )}
        {ws.outcome === "not_chosen" && <span className="sy-status">{t.notChosen}</span>}
      </header>
      <h2 className="sy-compare-agent">
        {agentName(agents, ws.agent_id)}
        {model && <span className="sy-faint"> · {model}</span>}
      </h2>
      <dl className="sy-facts">
        <dt>{t.duration}</dt>
        <dd>{elapsed === null ? "—" : formatDuration(elapsed)}</dd>
        <dt>{t.files}</dt>
        <dd>{diff ? plural(diff.files.length, { one: "# file", other: "# files" }) : "—"}</dd>
        <dt>{t.lines}</dt>
        <dd>
          {diff ? (
            <>
              <span className="sy-add">+{adds}</span> <span className="sy-del">−{dels}</span>
            </>
          ) : (
            "—"
          )}
        </dd>
      </dl>
      {message && <p className="sy-compare-message">{message.length > 600 ? `${message.slice(0, 600)}…` : message}</p>}
      {ws.error && <p className="sy-ws-card-error">{ws.error}</p>}
      <div className="sy-row" style={{ flexWrap: "wrap", marginTop: "auto" }}>
        <Link
          to="/workspace/$workspaceId"
          params={{ workspaceId: ws.id }}
          className="sy-button"
          data-variant="default"
          data-size="sm"
        >
          <Icon.Diff /> {t.openWorkspace}
        </Link>
        {ws.state === "ready" && total > 1 && (
          <Button
            size="sm"
            variant="primary"
            icon={<Icon.Merge />}
            onClick={() => {
              onPick(ws);
            }}
          >
            {t.pickWinner}
          </Button>
        )}
      </div>
    </section>
  );
});

export function CompareScreen({ taskId }: { taskId: string }) {
  const navigate = useNavigate();
  const all = useWorkStore((s) => s.workspaces);
  const agents = useWorkStore((s) => s.agents);
  const list = useMemo(
    () =>
      Object.values(all)
        .filter((w) => w.task_id === taskId)
        .sort((a, b) => a.created_at - b.created_at),
    [all, taskId],
  );
  const [busy, setBusy] = useState(false);

  // Closed siblings stay visible here.
  useEffect(() => {
    if (!useWorkStore.getState().showClosed) void setShowClosed(true);
  }, []);

  const pick = async (ws: Workspace) => {
    const others = list.filter((w) => w.id !== ws.id && (w.state === "ready" || w.state === "preparing")).length;
    const answer = await confirm({
      title: t.pickTitle,
      body: t.pickBody(others),
      confirmLabel: t.pickWinner,
      danger: others > 0,
      options: [{ id: "squash", label: strings.work.workspace.squash, initial: false }],
    });
    if (!answer) return;
    setBusy(true);
    try {
      const r = await engine.call("workspace.pick_winner", {
        workspace_id: ws.id,
        strategy: answer.squash ? "squash" : "merge",
        confirm: true,
      });
      putWorkspace(r.workspace);
      toast(t.done(ws.title), "success");
    } catch (e) {
      toast(errorText(e), "danger");
    } finally {
      setBusy(false);
    }
  };

  const first = list[0];
  useCommands(
    list
      .filter((w) => w.state === "ready")
      .map((w) => ({
        id: `compare.pick.${w.id}`,
        title: `${t.pickWinner}: ${agentName(agents, w.agent_id)}${typeof w.agent_options.model === "string" ? ` ${w.agent_options.model}` : ""}`,
        group: "task" as const,
        run: () => void pick(w),
      })),
  );

  if (!first) return <EmptyState title={strings.work.workspace.notFound} />;
  return (
    <div className="sy-screen">
      <header className="sy-screen-header">
        <h1>{first.title}</h1>
        <span className="sy-faint">{t.heading(list.length)}</span>
        {busy && <Spinner />}
        <span className="sy-spacer" />
        <Button variant="ghost" onClick={() => void navigate({ to: "/" })}>
          {strings.ui.shell.board}
        </Button>
      </header>
      <div className="sy-screen-body">
        <div className="sy-compare">
          {list.map((w) => (
            <Column key={w.id} ws={w} total={list.length} onPick={(x) => void pick(x)} />
          ))}
        </div>
      </div>
    </div>
  );
}
