// Compare a task's workspaces side by side and pick a winner (spec 0019).

import { Link } from "@tanstack/react-router";
import { memo, useEffect, useMemo, useState } from "react";
import type { Workspace } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { formatDuration, formatNumber } from "../../i18n/format.ts";
import { EngineDown } from "../../shell/EngineDown.tsx";
import { Toolbar } from "../../shell/Toolbar.tsx";
import { strings } from "../../strings.ts";
import {
  AgentTile,
  Button,
  Changes,
  EmptyState,
  Icon,
  Spinner,
  StatusBadge,
  confirm,
  toast,
  useCommands,
} from "../../ui/index.ts";
import { Elapsed } from "../../ui/time.tsx";
import { errorText } from "../work/errors.ts";
import { putWorkspace, setShowClosed, useWorkStore } from "../work/store.ts";
import { canMerge } from "../workspace/actions.tsx";
import { competitors } from "./competitors.ts";
import "./compare.css";

const t = strings.work.compare;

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
  name,
  model,
  total,
  onPick,
}: {
  ws: Workspace;
  name: string;
  model: string | null;
  total: number;
  onPick: (ws: Workspace) => void;
}) {
  const [message, setMessage] = useState<string | null>(null);
  const stamp = `${ws.status}|${ws.latest_run?.id ?? ""}`;

  useEffect(() => {
    let alive = true;
    engine
      .call("event.since", { cursor: 0, before: Number.MAX_SAFE_INTEGER, workspace_id: ws.id, limit: 500 })
      .then((r) => {
        if (alive) setMessage(lastAgentMessage(r.events));
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [ws.id, stamp]);

  const started = ws.latest_run?.started_at ?? null;
  const ended = ws.latest_run?.ended_at ?? null;

  return (
    <section
      className="sy-compare-col"
      aria-label={`${name}${model ? ` ${model}` : ""}`}
      data-outcome={ws.outcome ?? undefined}
    >
      <header className="sy-compare-head">
        <AgentTile id={ws.agent_id} name={name} />
        <h2 className="sy-truncate">{name}</h2>
        {model && <span className="sy-faint sy-truncate">{model}</span>}
        <span className="sy-spacer" />
        {ws.outcome === "winner" ? (
          <StatusBadge status="merged" label={t.winner} />
        ) : ws.outcome === "not_chosen" ? (
          <StatusBadge status="discarded" label={t.notChosen} />
        ) : (
          <StatusBadge status={ws.status} />
        )}
      </header>
      <dl className="sy-compare-facts">
        <div>
          <dt>{t.duration}</dt>
          <dd>
            {started === null ? "—" : ended === null ? <Elapsed since={started} /> : formatDuration(ended - started)}
          </dd>
        </div>
        <div>
          <dt>{t.files}</dt>
          <dd>{ws.changes ? formatNumber(ws.changes.files) : "—"}</dd>
        </div>
        <div>
          <dt>{t.lines}</dt>
          <dd>{ws.changes ? <Changes stats={ws.changes} /> : "—"}</dd>
        </div>
      </dl>
      {ws.error && <p className="sy-del">{ws.error}</p>}
      <p className="sy-compare-message">{message ?? ws.detail ?? ""}</p>
      <div className="sy-compare-actions">
        {ws.state === "ready" && total > 1 && (
          <Button
            variant="primary"
            icon={<Icon.Merge />}
            disabled={!canMerge(ws)}
            title={canMerge(ws) ? undefined : strings.work.workspace.nothingToMerge}
            onClick={() => {
              onPick(ws);
            }}
          >
            {t.pickWinner}
          </Button>
        )}
        {ws.state === "ready" && (
          <Link
            to="/workspace/$workspaceId"
            params={{ workspaceId: ws.id }}
            search={{ tab: "changes" }}
            className="sy-button"
          >
            {t.viewDiff}
          </Link>
        )}
        <Link to="/workspace/$workspaceId" params={{ workspaceId: ws.id }} className="sy-button" data-variant="ghost">
          {strings.ui.common.open}
        </Link>
      </div>
    </section>
  );
});

export function CompareScreen({ taskId }: { taskId: string }) {
  const all = useWorkStore((s) => s.workspaces);
  const agents = useWorkStore((s) => s.agents);
  const loaded = useWorkStore((s) => s.loaded);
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
  const names = competitors(list, agents);
  const nameOf = (ws: Workspace) => names.find((n) => n.id === ws.id) ?? { name: "", model: null };
  useCommands(
    list.filter(canMerge).map((w) => ({
      id: `compare.pick.${w.id}`,
      title: `${t.pickWinner}: ${[nameOf(w).name, nameOf(w).model].filter(Boolean).join(" ")}`,
      group: "task" as const,
      run: () => void pick(w),
    })),
  );

  if (!first) {
    return (
      <div className="sy-screen">
        <Toolbar title={t.title} />
        {loaded ? <EmptyState icon={<Icon.Board size={28} />} title={t.gone} /> : <EngineDown />}
      </div>
    );
  }
  return (
    <div className="sy-screen">
      <Toolbar title={first.title} detail={t.heading(list.length)}>
        {busy && <Spinner />}
      </Toolbar>
      <div className="sy-screen-body">
        <div className="sy-compare">
          {list.map((w) => (
            <Column
              key={w.id}
              ws={w}
              name={nameOf(w).name}
              model={nameOf(w).model}
              total={list.length}
              onPick={(x) => void pick(x)}
            />
          ))}
        </div>
      </div>
    </div>
  );
}
