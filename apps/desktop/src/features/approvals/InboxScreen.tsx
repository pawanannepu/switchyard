// The approvals inbox (spec 0011, AC-1 to AC-3): every agent's permission
// requests in one keyboard driven list.

import { useNavigate } from "@tanstack/react-router";
import { useMemo, useRef, useState, type KeyboardEvent } from "react";
import type { Approval } from "@switchyard/protocol";
import { formatRelative } from "../../i18n/format.ts";
import { strings } from "../../strings.ts";
import { Button, EmptyState, Icon, TextField, toast, useCommands } from "../../ui/index.ts";
import { errorText, hasCode } from "../work/errors.ts";
import { agentName, useWorkStore } from "../work/store.ts";
import { respond, sortedPending, useApprovals } from "./store.ts";
import "./approvals.css";

const t = strings.approvals;

function str(detail: unknown, key: string): string | null {
  if (typeof detail !== "object" || detail === null) return null;
  const v = (detail as Record<string, unknown>)[key];
  return typeof v === "string" ? v : null;
}

/** The request's detail, as text, never as markup. */
export function ApprovalDetail({ approval }: { approval: Approval }) {
  // Agent supplied JSON: narrow it here rather than trust the declared shape.
  const d: unknown = approval.detail;
  switch (approval.kind) {
    case "command":
      return (
        <div className="sy-stack" style={{ gap: "var(--sy-space-1)" }}>
          <pre className="sy-approval-code">{str(d, "command") ?? approval.summary}</pre>
          {str(d, "cwd") && <span className="sy-faint sy-mono">{str(d, "cwd")}</span>}
        </div>
      );
    case "file_edit":
      return (
        <div className="sy-stack" style={{ gap: "var(--sy-space-1)" }}>
          <span className="sy-mono">{str(d, "path")}</span>
          {str(d, "diff") && (
            <pre className="sy-approval-code">
              {(str(d, "diff") ?? "").split("\n").map((line, i) => (
                <span key={i} className={line.startsWith("+") ? "sy-add" : line.startsWith("-") ? "sy-del" : undefined}>
                  {line}
                  {"\n"}
                </span>
              ))}
            </pre>
          )}
        </div>
      );
    case "fetch":
      return <span className="sy-mono">{str(d, "url")}</span>;
    case "mcp_tool":
    case "other": {
      const input = typeof d === "object" && d !== null ? (d as Record<string, unknown>).input : undefined;
      return (
        <div className="sy-stack" style={{ gap: "var(--sy-space-1)" }}>
          <span className="sy-mono">
            {approval.kind === "mcp_tool"
              ? `${str(d, "server") ?? ""} · ${str(d, "tool") ?? ""}`
              : (str(d, "tool") ?? "")}
          </span>
          {input !== undefined && <pre className="sy-approval-code">{JSON.stringify(input, null, 2)}</pre>}
        </div>
      );
    }
  }
}

export function InboxScreen() {
  const navigate = useNavigate();
  const pending = useApprovals((s) => s.pending);
  const workspaces = useWorkStore((s) => s.workspaces);
  const projects = useWorkStore((s) => s.projects);
  const agents = useWorkStore((s) => s.agents);
  const list = useMemo(() => sortedPending(pending), [pending]);
  const [picked, setActive] = useState(0);
  // Answering an approval shortens the list, so keep the selection inside it.
  const active = Math.min(picked, Math.max(0, list.length - 1));
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const listRef = useRef<HTMLDivElement>(null);
  const messageRef = useRef<HTMLInputElement>(null);
  const current = list[active];

  const decide = async (approve: boolean) => {
    if (!current || busy) return;
    setBusy(true);
    try {
      await respond(current.id, approve, message);
      toast(approve ? t.approved : t.denied, "success");
      setMessage("");
    } catch (e) {
      toast(hasCode(e, "ApprovalNotPending") ? t.already : errorText(e), "danger");
    } finally {
      setBusy(false);
      listRef.current?.focus();
    }
  };

  const openCurrent = () => {
    if (current) void navigate({ to: "/workspace/$workspaceId", params: { workspaceId: current.workspace_id } });
  };

  useCommands(
    current
      ? [
          {
            id: "approval.approve",
            title: `${t.approve}: ${current.summary}`,
            group: "workspace",
            run: () => void decide(true),
          },
          {
            id: "approval.deny",
            title: `${t.deny}: ${current.summary}`,
            group: "workspace",
            run: () => void decide(false),
          },
        ]
      : [],
  );

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const keys: Record<string, () => void> = {
      j: () => {
        setActive(Math.min(list.length - 1, active + 1));
      },
      ArrowDown: () => {
        setActive(Math.min(list.length - 1, active + 1));
      },
      k: () => {
        setActive(Math.max(0, active - 1));
      },
      ArrowUp: () => {
        setActive(Math.max(0, active - 1));
      },
      a: () => void decide(true),
      d: () => void decide(false),
      m: () => messageRef.current?.focus(),
      Enter: openCurrent,
    };
    const run = keys[e.key];
    if (!run) return;
    e.preventDefault();
    run();
  };

  return (
    <div className="sy-screen">
      <header className="sy-screen-header">
        <h1>{t.title}</h1>
        <span className="sy-faint">{t.pending(list.length)}</span>
        <span className="sy-spacer" />
        {list.length > 0 && <span className="sy-faint">{t.keys}</span>}
      </header>
      <div className="sy-screen-body" data-flush="true">
        {list.length === 0 ? (
          <EmptyState icon={<Icon.Inbox size={28} />} title={t.empty} body={t.emptyBody} />
        ) : (
          <div className="sy-inbox">
            <div
              ref={listRef}
              className="sy-listbox sy-inbox-list"
              role="listbox"
              aria-label={t.title}
              tabIndex={0}
              aria-activedescendant={current ? `apr-${current.id}` : undefined}
              onKeyDown={onKeyDown}
              // eslint-disable-next-line jsx-a11y/no-autofocus
              autoFocus
            >
              {list.map((a, i) => {
                const ws = workspaces[a.workspace_id];
                return (
                  // The list owns focus (aria-activedescendant); clicks still select.
                  // eslint-disable-next-line jsx-a11y/click-events-have-key-events
                  <div
                    key={a.id}
                    id={`apr-${a.id}`}
                    role="option"
                    aria-selected={a === current}
                    tabIndex={-1}
                    className="sy-option sy-inbox-item"
                    onClick={() => {
                      setActive(i);
                      listRef.current?.focus();
                    }}
                  >
                    <div className="sy-stack" style={{ gap: 2, minWidth: 0 }}>
                      <span className="sy-truncate" style={{ fontWeight: 600 }}>
                        {a.summary}
                      </span>
                      <span className="sy-faint sy-truncate">
                        {ws ? `${agentName(agents, ws.agent_id)} ${t.in} ${ws.title}` : a.workspace_id} ·{" "}
                        {formatRelative(a.requested_at)}
                      </span>
                    </div>
                  </div>
                );
              })}
            </div>
            {current && (
              <section className="sy-inbox-detail" aria-label={current.summary}>
                <div className="sy-stack">
                  <span className="sy-section-title">{t.kinds[current.kind]}</span>
                  <h2>{current.summary}</h2>
                  {workspaces[current.workspace_id] && (
                    <p className="sy-muted">
                      {agentName(agents, workspaces[current.workspace_id]?.agent_id ?? "")} ·{" "}
                      {workspaces[current.workspace_id]?.title} ·{" "}
                      {projects[workspaces[current.workspace_id]?.project_id ?? ""]?.name}
                    </p>
                  )}
                  <ApprovalDetail approval={current} />
                  <TextField
                    ref={messageRef}
                    label={t.message}
                    hint={t.messageHint}
                    value={message}
                    onChange={(e) => {
                      setMessage(e.target.value);
                    }}
                    onKeyDown={(e) => {
                      if (e.key === "Escape") {
                        e.preventDefault();
                        listRef.current?.focus();
                      }
                    }}
                  />
                  <div className="sy-row">
                    <Button variant="primary" icon={<Icon.Check />} disabled={busy} onClick={() => void decide(true)}>
                      {t.approve}
                    </Button>
                    <Button variant="danger" icon={<Icon.Close />} disabled={busy} onClick={() => void decide(false)}>
                      {t.deny}
                    </Button>
                    <span className="sy-spacer" />
                    <Button variant="ghost" icon={<Icon.External />} onClick={openCurrent}>
                      {t.openWorkspace}
                    </Button>
                  </div>
                </div>
              </section>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

/** Pending approvals of one workspace, as a banner (spec 0011, AC-5). */
export function WorkspaceApprovals({ workspaceId }: { workspaceId: string }) {
  const pending = useApprovals((s) => s.pending);
  const mine = sortedPending(pending).filter((a) => a.workspace_id === workspaceId);
  const first = mine[0];
  if (!first) return null;
  return (
    <div className="sy-inbox-banner" role="status">
      <Icon.Alert />
      <div className="sy-stack" style={{ gap: 2, flex: 1, minWidth: 0 }}>
        <strong>{t.banner(mine.length)}</strong>
        <span className="sy-truncate">{first.summary}</span>
      </div>
      <Button
        size="sm"
        variant="primary"
        onClick={() => {
          respond(first.id, true).catch((e: unknown) => toast(errorText(e), "danger"));
        }}
      >
        {t.approve}
      </Button>
      <Button
        size="sm"
        variant="danger"
        onClick={() => {
          respond(first.id, false).catch((e: unknown) => toast(errorText(e), "danger"));
        }}
      >
        {t.deny}
      </Button>
    </div>
  );
}
