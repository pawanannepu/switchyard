// One workspace: its live terminal, its changes, follow ups, merge and
// discard (spec 0007, AC-13). Later features add review, handoff, scripts,
// pull requests and history.

import { useNavigate } from "@tanstack/react-router";
import { useEffect, useMemo, useState } from "react";
import type { RunSummary, WorkspaceDetail } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { focusWorkspace } from "../../engine/host.ts";
import { formatRelative } from "../../i18n/format.ts";
import { strings } from "../../strings.ts";
import {
  Banner,
  Button,
  EmptyState,
  Icon,
  MenuButton,
  Select,
  Spinner,
  StatusBadge,
  TabPanel,
  Tabs,
  TextArea,
  useCommands,
  type MenuItem,
} from "../../ui/index.ts";
import { WorkspaceApprovals } from "../approvals/InboxScreen.tsx";
import { errorText } from "../work/errors.ts";
import { agentName, useWorkStore } from "../work/store.ts";
import { DiffView } from "./DiffView.tsx";
import { TerminalPane } from "./TerminalPane.tsx";
import { discardWorkspace, followUp, mergeWorkspace, stopRun } from "./actions.ts";
import { useWorkspaceExtensions } from "./extensions.tsx";
import { useReview } from "./ReviewLayer.tsx";
import "./workspace.css";

const t = strings.work.workspace;

function isLive(run: RunSummary): boolean {
  return run.status === "starting" || run.status === "running" || run.status === "waiting_input";
}

export function WorkspaceScreen({ workspaceId }: { workspaceId: string }) {
  const navigate = useNavigate();
  const ws = useWorkStore((s) => s.workspaces[workspaceId]);
  const agents = useWorkStore((s) => s.agents);
  const [detail, setDetail] = useState<WorkspaceDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  // "terminal", "changes" or an extension tab's id.
  const [tab, setTab] = useState("terminal");
  const [focusKey, setFocusKey] = useState(0);
  const [pickedRun, setPickedRun] = useState<string | null>(null);
  const [message, setMessage] = useState("");
  const [sending, setSending] = useState(false);
  const [diffVersion, setDiffVersion] = useState(0);

  // The detail (task, project, runs) reloads whenever the board row changes.
  const rowStamp = ws ? `${ws.status}|${ws.state}|${ws.latest_run?.id ?? ""}|${ws.live_run_id ?? ""}` : "";
  useEffect(() => {
    let alive = true;
    engine
      .call("workspace.get", { workspace_id: workspaceId })
      .then((d) => {
        if (!alive) return;
        setDetail(d);
        setError(null);
        useWorkStore.setState((s) => ({ workspaces: { ...s.workspaces, [d.workspace.id]: d.workspace } }));
      })
      .catch((e: unknown) => {
        if (alive) setError(errorText(e));
      });
    return () => {
      alive = false;
    };
  }, [workspaceId, rowStamp]);

  // The router keys this screen by workspace, so its state starts fresh for each.
  useEffect(() => {
    focusWorkspace(workspaceId);
    return () => {
      focusWorkspace(null);
    };
  }, [workspaceId]);

  // Seen on open, and again when attention arrives while you look (spec 0009, AC-5).
  const attention = ws?.attention_at ?? null;
  useEffect(() => {
    if (attention === null && ws) return;
    void engine.call("workspace.mark_seen", { workspace_id: workspaceId }).catch(() => {});
  }, [workspaceId, attention, ws]);

  // Refresh the diff when the agent finishes a turn.
  const status = ws?.status;
  const [seenStatus, setSeenStatus] = useState(status);
  if (status !== seenStatus) {
    setSeenStatus(status);
    if (status === "waiting_input" || status === "finished") setDiffVersion((v) => v + 1);
  }

  const runs = useMemo(() => (detail?.runs ?? []).filter((r) => r.kind !== "run_script"), [detail]);
  const shownRun = useMemo(() => {
    if (pickedRun) return runs.find((r) => r.id === pickedRun);
    const live = [...runs].reverse().find(isLive);
    return live ?? runs.at(-1);
  }, [runs, pickedRun]);

  const live = shownRun ? isLive(shownRun) : false;
  const open = ws?.state === "ready";
  const extensions = useWorkspaceExtensions(workspaceId);
  const { review, toolbar, editor } = useReview(workspaceId, () => {
    setDiffVersion((v) => v + 1);
  });

  // The diff follows the agent while it works (spec 0017, AC-6).
  const working = ws?.status === "running" || ws?.status === "starting";
  useEffect(() => {
    if (!working || tab !== "changes") return;
    const timer = setInterval(() => {
      setDiffVersion((v) => v + 1);
    }, 5000);
    return () => {
      clearInterval(timer);
    };
  }, [working, tab]);

  const actions: MenuItem[] = [
    ...(live && shownRun
      ? [{ id: "stop", label: t.stop, icon: <Icon.Stop />, onSelect: () => void stopRun(shownRun.id) }]
      : []),
    ...extensions.menu,
    ...(ws && ws.state !== "merged" && ws.state !== "discarded"
      ? [
          {
            id: "discard",
            label: t.discard,
            danger: true,
            icon: <Icon.Trash />,
            onSelect: () => {
              void discardWorkspace(workspaceId).then((done) => {
                if (done) void navigate({ to: "/" });
              });
            },
          },
        ]
      : []),
  ];

  useCommands(
    ws
      ? [
          {
            id: "ws.terminal",
            title: t.terminal,
            group: "workspace",
            shortcut: "mod+1",
            whileTyping: true,
            run: () => {
              setTab("terminal");
              setFocusKey((k) => k + 1);
            },
          },
          {
            id: "ws.changes",
            title: t.changes,
            group: "workspace",
            shortcut: "mod+2",
            whileTyping: true,
            run: () => {
              setTab("changes");
            },
          },
          ...(open
            ? [
                {
                  id: "ws.merge",
                  title: `${t.merge}: ${ws.title}`,
                  group: "workspace" as const,
                  shortcut: "mod+shift+m",
                  run: () => void mergeWorkspace(workspaceId),
                },
              ]
            : []),
          ...(ws.state !== "merged" && ws.state !== "discarded"
            ? [
                {
                  id: "ws.discard",
                  title: `${t.discard}: ${ws.title}`,
                  group: "workspace" as const,
                  run: () => void discardWorkspace(workspaceId),
                },
              ]
            : []),
          ...(live && shownRun
            ? [
                {
                  id: "ws.stop",
                  title: t.stop,
                  group: "workspace" as const,
                  shortcut: "mod+.",
                  run: () => void stopRun(shownRun.id),
                },
              ]
            : []),
          ...extensions.commands,
        ]
      : [],
  );

  if (error && !ws) {
    return <EmptyState title={t.notFound} body={error} />;
  }
  if (!ws) return <Spinner />;

  const send = async () => {
    if (!message.trim() || sending) return;
    setSending(true);
    if (await followUp(workspaceId, message)) {
      setMessage("");
      setPickedRun(null);
      setTab("terminal");
    }
    setSending(false);
  };

  const tabs = [
    { id: "terminal", label: t.terminal },
    { id: "changes", label: t.changes },
    ...extensions.tabs.map((x) => ({ id: x.id, label: x.label, count: x.count })),
  ];

  return (
    <div className="sy-screen">
      <div className="sy-ws-head">
        <div className="sy-ws-head-row">
          <StatusBadge status={ws.status} />
          <h1 title={ws.title}>{ws.title}</h1>
          <span className="sy-spacer" />
          {extensions.header}
          {open && (
            <Button variant="primary" icon={<Icon.Merge />} onClick={() => void mergeWorkspace(workspaceId)}>
              {t.merge}
            </Button>
          )}
          {actions.length > 0 && <MenuButton label={strings.ui.common.more} items={actions} />}
        </div>
        <div className="sy-ws-meta">
          <span>
            <Icon.Agent size={12} />
            {agentName(agents, ws.agent_id)}
            {typeof ws.agent_options.model === "string" ? ` · ${ws.agent_options.model}` : ""}
          </span>
          <span>
            <Icon.Branch size={12} />
            <span className="sy-mono">{ws.branch}</span>
          </span>
          {detail && (
            <span>
              <Icon.Folder size={12} />
              {detail.project.name} · {t.base} {detail.task.base_ref}
            </span>
          )}
          <span>{formatRelative(ws.created_at)}</span>
          {runs.length > 1 && (
            <span style={{ width: 170 }}>
              <Select
                label={t.runs}
                hideLabel
                value={shownRun?.id ?? ""}
                options={runs.map((r, i) => ({
                  value: r.id,
                  label: `${r.kind === "setup" ? (r.script_id ?? "setup") : t.runLabel(i + 1)} · ${strings.ui.status[r.status]}`,
                }))}
                onChange={(e) => {
                  setPickedRun(e.target.value);
                }}
              />
            </span>
          )}
        </div>
        <Tabs
          label={t.tabs}
          tabs={tabs}
          selected={tab}
          onSelect={(id) => {
            setTab(id);
          }}
        />
      </div>

      <WorkspaceApprovals workspaceId={workspaceId} />
      <div className="sy-ws-panel">
        {ws.error && (
          <div className="sy-ws-closed">
            <Banner tone="danger">
              <strong>{t.failed}.</strong> {ws.error}
            </Banner>
          </div>
        )}
        {ws.state === "merged" && (
          <div className="sy-ws-closed">
            <Banner tone="info">{t.closedMerged}</Banner>
          </div>
        )}
        {ws.state === "discarded" && !ws.error && (
          <div className="sy-ws-closed">
            <Banner tone="info">{t.closedDiscarded}</Banner>
          </div>
        )}

        {tab === "terminal" && (
          <TabPanel id="terminal">
            {ws.state === "preparing" && !shownRun ? (
              <EmptyState icon={<Spinner />} title={t.preparing} />
            ) : shownRun ? (
              <>
                {!live && (
                  <div style={{ padding: "var(--sy-space-2) var(--sy-space-3)" }}>
                    <span className="sy-muted">{t.runEnded(strings.ui.status[shownRun.status])}</span>
                  </div>
                )}
                <TerminalPane
                  key={`${shownRun.id}-${String(live)}`}
                  runId={shownRun.id}
                  live={live}
                  logBytes={shownRun.log_bytes}
                  label={t.terminalLabel(ws.title)}
                  focusKey={focusKey}
                />
              </>
            ) : (
              <EmptyState title={t.noRun} />
            )}
          </TabPanel>
        )}
        {tab === "changes" && (
          <TabPanel id="changes">
            {open ? (
              <>
                <DiffView workspaceId={workspaceId} version={diffVersion} review={review} toolbar={toolbar} />
                {editor}
              </>
            ) : (
              <EmptyState title={ws.state === "preparing" ? t.preparing : t.closedMerged} />
            )}
          </TabPanel>
        )}
        {extensions.tabs
          .filter((x) => x.id === tab)
          .map((x) => (
            <TabPanel key={x.id} id={x.id}>
              {x.render()}
            </TabPanel>
          ))}

        {open && (
          <form
            className="sy-followup"
            onSubmit={(e) => {
              e.preventDefault();
              void send();
            }}
          >
            <TextArea
              label={t.followUp}
              hideLabel
              rows={1}
              placeholder={t.followUpPlaceholder}
              value={message}
              onChange={(e) => {
                setMessage(e.target.value);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
                  e.preventDefault();
                  void send();
                }
              }}
            />
            <Button type="submit" variant="primary" disabled={!message.trim() || sending}>
              {t.send}
            </Button>
          </form>
        )}
      </div>
    </div>
  );
}
