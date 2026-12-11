// One workspace on the board (spec 0007; spec 0008 adds keyboard navigation
// and attention).

import { Link } from "@tanstack/react-router";
import { memo } from "react";
import { formatRelative } from "../../i18n/format.ts";
import { strings } from "../../strings.ts";
import { Icon, StatusBadge } from "../../ui/index.ts";
import { useQueue } from "../work/queue.ts";
import { agentName, useWorkStore } from "../work/store.ts";

const t = strings.work.board;

export const WorkspaceCard = memo(function WorkspaceCard({
  id,
  active,
  onFocus,
}: {
  id: string;
  active?: boolean;
  onFocus?: () => void;
}) {
  const ws = useWorkStore((s) => s.workspaces[id]);
  const project = useWorkStore((s) => (ws ? s.projects[ws.project_id] : undefined));
  const agent = useWorkStore((s) => (ws ? agentName(s.agents, ws.agent_id) : ""));
  const position = useQueue((s) => s.positions[id]);
  if (!ws) return null;
  return (
    <Link
      to="/workspace/$workspaceId"
      params={{ workspaceId: ws.id }}
      className="sy-ws-card"
      data-active={active === true}
      data-attention={ws.attention_at != null}
      tabIndex={active === undefined ? 0 : active ? 0 : -1}
      aria-label={`${ws.title}, ${strings.ui.status[ws.status]}`}
      onFocus={onFocus}
    >
      <div className="sy-ws-card-top">
        <StatusBadge
          status={ws.status}
          {...(ws.status === "queued" && position ? { label: strings.work.limits.position(position) } : {})}
        />
        {ws.attention_at != null && <span className="sy-ws-attention" aria-hidden="true" />}
        {ws.ci && (
          <span className="sy-ci" data-ci={ws.ci} title={strings.work.pr.ci[ws.ci as keyof typeof strings.work.pr.ci]}>
            <span className="sy-visually-hidden">{strings.work.pr.ci[ws.ci as keyof typeof strings.work.pr.ci]}</span>
          </span>
        )}
        <span className="sy-spacer" />
        <span className="sy-faint sy-tabular">{formatRelative(ws.created_at)}</span>
      </div>
      <div className="sy-ws-card-title">{ws.title}</div>
      <div className="sy-ws-card-meta">
        <Icon.Branch size={12} />
        <span className="sy-mono sy-truncate">{ws.branch}</span>
      </div>
      <div className="sy-ws-card-meta sy-muted">
        <Icon.Agent size={12} />
        <span className="sy-truncate">
          {agent}
          {project ? ` · ${project.name}` : ""}
          {ws.siblings > 1 ? ` · ${strings.work.compare.title}` : ""}
          {typeof ws.agent_options.model === "string" ? ` · ${ws.agent_options.model}` : ""}
        </span>
      </div>
      {ws.created_by_workspace && (
        <div className="sy-faint" style={{ fontSize: "var(--sy-text-sm)" }}>
          {strings.work.agentControl.byAgent}
        </div>
      )}
      {ws.error && <div className="sy-ws-card-error">{ws.error}</div>}
      <span className="sy-visually-hidden">{t.open(ws.title)}</span>
    </Link>
  );
});
