// One workspace on the board (spec 0007; spec 0033): how it stands, why it
// needs you, and what you can do about it right here.

import { Link, useNavigate } from "@tanstack/react-router";
import { memo, useMemo } from "react";
import { strings } from "../../strings.ts";
import { Age, Elapsed } from "../../ui/time.tsx";
import { AgentTile, Changes, Progress, StatusBadge, contextMenu, statusTone } from "../../ui/index.ts";
import { readAsk } from "../approvals/ask.ts";
import { sortedPending, useApprovals } from "../approvals/store.ts";
import { useQueue } from "../work/queue.ts";
import { groupOf, hasNews } from "../work/status.ts";
import { agentName, useWorkStore } from "../work/store.ts";
import { workspaceMenu } from "../workspace/actions.tsx";
import { QuickActions } from "./QuickActions.tsx";

const t = strings.work.board;

export const WorkspaceCard = memo(function WorkspaceCard({
  id,
  active,
  showProject,
  onFocus,
}: {
  id: string;
  /** Tab stops at this card; the arrow keys reach the others. */
  active: boolean;
  showProject: boolean;
  onFocus: (id: string) => void;
}) {
  const navigate = useNavigate();
  const ws = useWorkStore((s) => s.workspaces[id]);
  const project = useWorkStore((s) => (ws ? s.projects[ws.project_id]?.name : undefined));
  const agent = useWorkStore((s) => (ws ? agentName(s.agents, ws.agent_id) : ""));
  const position = useQueue((s) => s.positions[id]);
  const pending = useApprovals((s) => s.pending);
  const approval = useMemo(() => sortedPending(pending).find((a) => a.workspace_id === id), [pending, id]);
  if (!ws) return null;

  const group = groupOf(ws);
  const since = ws.status_since ?? ws.created_at;
  const unread = hasNews(ws);
  const ask = approval ? readAsk(approval) : null;
  const code = ask?.body.kind === "command" ? ask.body.command : ask?.body.kind === "fetch" ? ask.body.url : null;
  const line = ws.error ?? (code ? ask?.reason : ws.detail) ?? (ask ? approval?.summary : null);
  const model = typeof ws.agent_options.model === "string" ? ws.agent_options.model : null;
  const status = ws.status === "queued" && position ? strings.work.limits.position(position) : undefined;
  const ci = ws.ci as keyof typeof strings.work.pr.ci | null | undefined;

  return (
    // A right click is a shortcut to the menu the workspace's own screen has.
    // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions
    <article
      className="sy-ws-card"
      data-group={group}
      data-glide={id}
      aria-labelledby={`card-${id}`}
      onContextMenu={contextMenu(strings.work.workspace.menu(ws.title), () =>
        workspaceMenu(ws, {
          open: () => void navigate({ to: "/workspace/$workspaceId", params: { workspaceId: id } }),
        }),
      )}
    >
      <div className="sy-ws-card-top">
        <StatusBadge status={ws.status} {...(status ? { label: status } : {})} />
        {unread && <span className="sy-unread" role="img" aria-label={t.unread} title={t.unread} />}
        <span className="sy-spacer" />
        <span className="sy-faint sy-small">
          {ws.status === "running" ? <Elapsed since={since} /> : <Age at={since} label={t.since} />}
        </span>
      </div>
      <h3 id={`card-${id}`} className="sy-ws-card-title">
        <Link
          to="/workspace/$workspaceId"
          params={{ workspaceId: id }}
          className="sy-ws-card-link"
          tabIndex={active ? 0 : -1}
          onFocus={() => {
            onFocus(id);
          }}
        >
          {ws.title}
        </Link>
      </h3>
      {code && <pre className="sy-ws-card-code">{code}</pre>}
      {line && (
        <p className="sy-ws-card-line" data-error={ws.error != null || statusTone(ws.status) === "failed"}>
          {line}
        </p>
      )}
      {group === "active" && ws.progress && (
        <div className="sy-ws-card-progress">
          <Progress progress={ws.progress} />
          <span className="sy-faint sy-small sy-tabular">
            {ws.progress.done}/{ws.progress.total}
          </span>
        </div>
      )}
      <div className="sy-ws-card-actions">
        <QuickActions ws={ws} approval={approval} />
      </div>
      <footer className="sy-ws-card-foot">
        <AgentTile id={ws.agent_id} name={agent} />
        <span className="sy-truncate">
          {[agent, model, showProject ? project : null].filter(Boolean).join(" · ")}
          {ws.created_by_workspace ? ` · ${strings.work.agentControl.byAgent}` : ""}
        </span>
        <span className="sy-spacer" />
        {ci && (
          <span
            className="sy-ci"
            data-ci={ci}
            role="img"
            aria-label={strings.work.pr.ci[ci]}
            title={strings.work.pr.ci[ci]}
          />
        )}
        {ws.changes && ws.changes.files > 0 && <Changes stats={ws.changes} />}
      </footer>
    </article>
  );
});
