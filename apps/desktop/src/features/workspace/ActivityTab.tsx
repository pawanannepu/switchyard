// A workspace's journal in order (spec 0025, AC-4): messages, commands,
// changed files, status changes, approvals. All rendered as text.

import { useCallback, useEffect, useState } from "react";
import type { Event } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { formatTime } from "../../i18n/format.ts";
import { strings } from "../../strings.ts";
import { Button, EmptyState, Icon, Spinner } from "../../ui/index.ts";

const t = strings.work.activity;

function payload(e: Event): Record<string, unknown> {
  const p: unknown = e.payload;
  return typeof p === "object" && p !== null ? (p as Record<string, unknown>) : {};
}

function Row({ e }: { e: Event }) {
  const p = payload(e);
  const str = (k: string) => (typeof p[k] === "string" ? p[k] : "");
  let icon = <Icon.Info size={14} />;
  let body: React.ReactNode = e.kind.replaceAll("_", " ");
  switch (e.kind) {
    case "message": {
      const role = str("role");
      icon = <Icon.Comment size={14} />;
      body = (
        <>
          <strong>{role === "user" ? t.you : role === "agent" ? t.agent : t.system}</strong>
          <div style={{ whiteSpace: "pre-wrap" }}>{str("text")}</div>
        </>
      );
      break;
    }
    case "command_run": {
      icon = <Icon.Terminal size={14} />;
      const argv = Array.isArray(p.argv) ? (p.argv as unknown[]).filter((a): a is string => typeof a === "string") : [];
      body = (
        <>
          {t.ran} <code>{argv.join(" ")}</code>
        </>
      );
      break;
    }
    case "file_changed":
      icon = <Icon.Diff size={14} />;
      body = (
        <>
          {t.changed} <code>{str("path")}</code>
        </>
      );
      break;
    case "run_status_changed":
      icon = <Icon.Restart size={14} />;
      body = t.status(str("from"), str("status"));
      break;
    case "approval_requested":
    case "approval_decided":
      icon = <Icon.Inbox size={14} />;
      body = `${t.approval}: ${e.kind === "approval_decided" ? str("status") : str("summary")}`;
      break;
    // Shown by name only.
    case "project_archived":
    case "project_created":
    case "project_setting_changed":
    case "run_created":
    case "run_limit_exceeded":
    case "run_log_trimmed":
    case "setting_changed":
    case "task_archived":
    case "task_created":
    case "workspace_created":
    case "workspace_outcome_set":
    case "workspace_state_changed":
      break;
  }
  return (
    <li
      className="sy-row"
      style={{ alignItems: "flex-start", padding: "var(--sy-space-2) 0", borderBottom: "1px solid var(--sy-border)" }}
    >
      <span className="sy-faint sy-tabular" style={{ width: 64, flex: "none" }}>
        {formatTime(e.at)}
      </span>
      <span className="sy-faint" style={{ flex: "none", marginTop: 2 }}>
        {icon}
      </span>
      <div style={{ flex: 1, minWidth: 0 }}>{body}</div>
    </li>
  );
}

export function ActivityTab({ workspaceId }: { workspaceId: string }) {
  const [events, setEvents] = useState<Event[] | null>(null);
  const [cursor, setCursor] = useState(0);
  const [more, setMore] = useState(false);

  const load = useCallback(
    (from: number, append: boolean) => {
      engine
        .call("event.since", { cursor: from, workspace_id: workspaceId, limit: 500 })
        .then((r) => {
          setEvents((prev) => (append && prev ? [...prev, ...r.events] : r.events));
          setCursor(r.next_cursor);
          setMore(r.has_more);
        })
        .catch(() => {
          setEvents([]);
        });
    },
    [workspaceId],
  );
  useEffect(() => {
    load(0, false);
  }, [load]);
  useEffect(
    () =>
      engine.on("run.status", (s) => {
        if (s.workspace_id === workspaceId) load(cursor, true);
      }),
    [workspaceId, cursor, load],
  );

  if (events === null) return <Spinner />;
  if (events.length === 0) return <EmptyState title={t.empty} />;
  return (
    <div className="sy-screen-body">
      <ul className="sy-content" style={{ listStyle: "none", padding: 0, margin: 0 }}>
        {events.map((e) => (
          <Row key={e.id} e={e} />
        ))}
      </ul>
      {more && (
        <Button
          onClick={() => {
            load(cursor, true);
          }}
        >
          {t.loadMore}
        </Button>
      )}
    </div>
  );
}
