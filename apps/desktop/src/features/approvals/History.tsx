// Requests that were answered, and how (spec 0032, AC-12).

import { Link } from "@tanstack/react-router";
import { useEffect, useState } from "react";
import type { ApprovalHistoryResult } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { strings } from "../../strings.ts";
import { Button, EmptyState, Icon, Spinner, toastError } from "../../ui/index.ts";
import { Age } from "../../ui/time.tsx";
import { agentName, useWorkStore } from "../work/store.ts";
import { useApprovals } from "./store.ts";

const t = strings.approvals;
type Entry = ApprovalHistoryResult["approvals"][number];

export function ApprovalHistory() {
  const agents = useWorkStore((s) => s.agents);
  // A decision made elsewhere changes the pending list, so look again then.
  const pending = useApprovals((s) => s.pending);
  const [entries, setEntries] = useState<Entry[] | null>(null);
  const [more, setMore] = useState(false);

  useEffect(() => {
    let current = true;
    engine
      .call("approval.history", { limit: 50 })
      .then((r) => {
        if (!current) return;
        setEntries(r.approvals);
        setMore(r.has_more);
      })
      .catch((e: unknown) => {
        toastError(t.history, e);
      });
    return () => {
      current = false;
    };
  }, [pending]);

  const older = async () => {
    const last = entries?.at(-1);
    if (!last) return;
    try {
      const r = await engine.call("approval.history", { limit: 50, before: last.approval.id });
      setEntries([...(entries ?? []), ...r.approvals]);
      setMore(r.has_more);
    } catch (e) {
      toastError(t.history, e);
    }
  };

  if (!entries) return <EmptyState icon={<Spinner />} title={t.history} />;
  if (entries.length === 0) return <EmptyState icon={<Icon.History size={28} />} title={t.noHistory} />;
  return (
    <div className="sy-approval-history">
      <ul>
        {entries.map(({ approval: a, agent_id, title, project_name }) => {
          const at = a.decided_at ?? a.requested_at;
          return (
            <li key={a.id}>
              <span className="sy-approval-outcome" data-outcome={a.status}>
                {a.status === "approved" ? <Icon.Check size={12} /> : <Icon.Close size={12} />}
                {t.outcomes[a.status]}
              </span>
              <span className="sy-stack" style={{ gap: 2, minWidth: 0 }}>
                <span className="sy-muted sy-small">{t.kinds[a.kind]}</span>
                <span className="sy-mono sy-wrap sy-selectable">{a.summary}</span>
                {a.message && <span>{t.said(a.message)}</span>}
                <span className="sy-faint sy-small">
                  {agentName(agents, agent_id)} ·{" "}
                  <Link to="/workspace/$workspaceId" params={{ workspaceId: a.workspace_id }}>
                    {title}
                  </Link>{" "}
                  · {project_name}
                  {a.decided_by_ref === "terminal" ? ` · ${t.inTerminal}` : ""}
                </span>
              </span>
              <span className="sy-faint sy-small">
                <Age at={at} />
              </span>
            </li>
          );
        })}
      </ul>
      {more && (
        <div className="sy-approval-more">
          <Button onClick={() => void older()}>{t.older}</Button>
        </div>
      )}
    </div>
  );
}
