// One workspace: what its agent does, its terminal, its changes, and the
// place to answer it (spec 0007, AC-13; spec 0032; spec 0033).

import { useNavigate } from "@tanstack/react-router";
import { useEffect, useMemo, useState } from "react";
import type { RunSummary, WorkspaceDetail } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { focusWorkspace } from "../../engine/host.ts";
import { useEngineStore } from "../../engine/store.ts";
import { formatDateTime } from "../../i18n/format.ts";
import { EngineDown } from "../../shell/EngineDown.tsx";
import { Toolbar } from "../../shell/Toolbar.tsx";
import { strings } from "../../strings.ts";
import { Age, Elapsed } from "../../ui/time.tsx";
import {
  AgentTile,
  Banner,
  Button,
  EmptyState,
  Icon,
  MenuButton,
  Select,
  Spinner,
  StatusMark,
  TabPanel,
  Tabs,
  statusTone,
  useCommands,
} from "../../ui/index.ts";
import { WorkspaceApprovals } from "../approvals/InboxScreen.tsx";
import { useApprovals } from "../approvals/store.ts";
import { errorText } from "../work/errors.ts";
import { groupOf } from "../work/status.ts";
import { agentName, refreshWorkspace, useWorkStore } from "../work/store.ts";
import { Composer } from "./Composer.tsx";
import { DiffView } from "./DiffView.tsx";
import { useReview } from "./ReviewLayer.tsx";
import { TerminalPane } from "./TerminalPane.tsx";
import {
  canMerge,
  copyBranch,
  discardWorkspace,
  interruptWorkspace,
  isLive,
  mergeWorkspace,
  stopRun,
  workspaceMenu,
} from "./actions.tsx";
import { useWorkspaceExtensions } from "./extensions.tsx";
import "./workspace.css";

const t = strings.work.workspace;

function isLiveRun(run: RunSummary): boolean {
  return run.status === "starting" || run.status === "running" || run.status === "waiting_input";
}

export function WorkspaceScreen({ workspaceId, tab }: { workspaceId: string; tab: string }) {
  const navigate = useNavigate();
  const ws = useWorkStore((s) => s.workspaces[workspaceId]);
  const agents = useWorkStore((s) => s.agents);
  const asking = useApprovals((s) => Object.values(s.pending).some((a) => a.workspace_id === workspaceId));
  const [detail, setDetail] = useState<WorkspaceDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [terminalFocus, setTerminalFocus] = useState(0);
  const [boxFocus, setBoxFocus] = useState(0);
  const [pickedRun, setPickedRun] = useState<string | null>(null);
  const [diffVersion, setDiffVersion] = useState(0);
  const setTab = (id: string) => {
    void navigate({
      to: "/workspace/$workspaceId",
      params: { workspaceId },
      search: id === "terminal" ? {} : { tab: id },
      replace: true,
    });
  };

  const connections = useEngineStore((s) => s.connections);
  // The detail (task, project, runs) reloads whenever the board row changes or the engine reconnects.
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
  }, [workspaceId, rowStamp, connections]);

  // The router keys this screen by workspace, so its state starts fresh for each.
  useEffect(() => {
    focusWorkspace(workspaceId);
    return () => {
      focusWorkspace(null);
    };
  }, [workspaceId]);

  // Seen on open, and again when attention arrives while you look (spec 0009, AC-5).
  const attention = ws?.attention_at ?? null;
  const known = ws !== undefined;
  useEffect(() => {
    if (attention === null && known) return;
    void engine.call("workspace.mark_seen", { workspace_id: workspaceId }).catch(() => {});
  }, [workspaceId, attention, known]);

  // The diff follows the agent (spec 0017, AC-6): the engine counts its
  // changes as it works, so a new count means a new diff.
  const changed = ws?.changes
    ? `${String(ws.changes.files)}/${String(ws.changes.additions)}/${String(ws.changes.deletions)}`
    : "";
  const diffStamp = `${changed}|${ws?.status ?? ""}|${String(diffVersion)}`;

  const runs = useMemo(() => (detail?.runs ?? []).filter((r) => r.kind !== "run_script"), [detail]);
  const shownRun = useMemo(() => {
    if (pickedRun) return runs.find((r) => r.id === pickedRun);
    const live = [...runs].reverse().find(isLiveRun);
    return live ?? runs.at(-1);
  }, [runs, pickedRun]);

  const live = shownRun ? isLiveRun(shownRun) : false;
  const open = ws?.state === "ready";
  const extensions = useWorkspaceExtensions(workspaceId);
  const { review, toolbar, editor } = useReview(workspaceId, () => {
    setDiffVersion((v) => v + 1);
  });

  // Back from your editor, its files may be different.
  useEffect(() => {
    const back = () => {
      refreshWorkspace(workspaceId);
      setDiffVersion((v) => v + 1);
    };
    window.addEventListener("focus", back);
    return () => {
      window.removeEventListener("focus", back);
    };
  }, [workspaceId]);

  // An edit that leaves the counts as they were shows soon, too.
  const working = ws?.status === "running";
  useEffect(() => {
    if (!working || tab !== "changes") return;
    const timer = setInterval(() => {
      setDiffVersion((v) => v + 1);
    }, 5000);
    return () => {
      clearInterval(timer);
    };
  }, [working, tab]);

  const tabs = [
    { id: "terminal", label: t.terminal },
    { id: "changes", label: t.changes, count: ws?.changes?.files },
    ...extensions.tabs.map((x) => ({ id: x.id, label: x.label, count: x.count })),
  ];

  useCommands(
    ws
      ? [
          ...tabs.map((x, i) => ({
            id: `ws.tab-${x.id}`,
            title: x.label,
            group: "workspace" as const,
            shortcut: `mod+${String(i + 1)}`,
            whileTyping: true,
            run: () => {
              setTab(x.id);
              if (x.id === "terminal") setTerminalFocus((k) => k + 1);
            },
          })),
          {
            id: "ws.focus-terminal",
            icon: <Icon.Terminal />,
            title: strings.terminal.focus,
            group: "workspace",
            shortcut: "mod+j",
            whileTyping: true,
            run: () => {
              setTab("terminal");
              setTerminalFocus((k) => k + 1);
            },
          },
          ...(open
            ? [
                {
                  id: "ws.focus-message",
                  icon: <Icon.Comment />,
                  title: t.followUp,
                  group: "workspace" as const,
                  shortcut: "mod+l",
                  whileTyping: true,
                  run: () => {
                    setBoxFocus((k) => k + 1);
                  },
                },
              ]
            : []),
          ...(canMerge(ws)
            ? [
                {
                  id: "ws.merge",
                  icon: <Icon.Merge />,
                  title: `${t.merge}: ${ws.title}`,
                  group: "workspace" as const,
                  shortcut: "mod+shift+m",
                  whileTyping: true,
                  run: () => void mergeWorkspace(workspaceId),
                },
              ]
            : []),
          ...(ws.state !== "merged" && ws.state !== "discarded"
            ? [
                {
                  id: "ws.discard",
                  icon: <Icon.Trash />,
                  title: `${t.discard}: ${ws.title}`,
                  group: "workspace" as const,
                  run: () => void discardWorkspace(workspaceId),
                },
              ]
            : []),
          ...(ws.status === "running" && isLive(ws)
            ? [
                {
                  id: "ws.interrupt",
                  icon: <Icon.Bolt />,
                  title: t.interrupt,
                  group: "workspace" as const,
                  shortcut: "mod+.",
                  whileTyping: true,
                  run: () => void interruptWorkspace(workspaceId),
                },
              ]
            : []),
          ...(live && shownRun
            ? [
                {
                  id: "ws.stop",
                  icon: <Icon.Stop />,
                  title: t.stop,
                  group: "workspace" as const,
                  run: () => void stopRun(shownRun.id),
                },
              ]
            : []),
          ...extensions.commands,
        ]
      : [],
  );

  if (error && !ws) {
    return (
      <div className="sy-screen">
        <Toolbar title={t.title} />
        <EmptyState title={t.notFound} body={error} />
      </div>
    );
  }
  if (!ws) {
    return (
      <div className="sy-screen">
        <Toolbar title={t.title} />
        <EngineDown />
      </div>
    );
  }

  const agent = agentName(agents, ws.agent_id);
  const since = ws.status_since ?? ws.created_at;
  const model = typeof ws.agent_options.model === "string" ? ws.agent_options.model : null;

  return (
    <div className="sy-screen">
      <Toolbar
        title={ws.title}
        mark={<StatusMark status={ws.status} size={18} />}
        detail={
          <>
            <span className="sy-status" data-tone={statusTone(ws.status)} role="status">
              {strings.ui.status[ws.status]}
            </span>
            <span className="sy-faint">{ws.status === "running" ? <Elapsed since={since} /> : <Age at={since} />}</span>
            {ws.detail && <span className="sy-truncate">{ws.detail}</span>}
          </>
        }
      >
        {extensions.header}
        <MenuButton
          label={strings.ui.common.more}
          items={workspaceMenu(ws, { onGone: () => void navigate({ to: "/" }) })}
        />
        {open && (
          <Button
            variant={groupOf(ws) === "done" && ws.changes && ws.changes.files > 0 ? "primary" : "default"}
            icon={<Icon.Merge />}
            title={canMerge(ws) ? `${t.merge} (⇧⌘M)` : t.nothingToMerge}
            disabled={!canMerge(ws)}
            onClick={() => void mergeWorkspace(workspaceId)}
          >
            {t.merge}
          </Button>
        )}
      </Toolbar>

      <div className="sy-ws-bar">
        <div>
          <Tabs label={t.tabs} tabs={tabs} selected={tab} onSelect={setTab} />
          <div className="sy-ws-meta">
            <span title={t.agent}>
              <AgentTile id={ws.agent_id} name={agent} />
              <span className="sy-truncate">{model ? `${agent} · ${model}` : agent}</span>
            </span>
            {extensions.facts}
            <button
              type="button"
              className="sy-ws-branch"
              title={[
                ws.branch,
                detail && t.branchedFrom(detail.task.base_ref, formatDateTime(ws.created_at)),
                t.copyBranch,
              ]
                .filter(Boolean)
                .join("\n")}
              onClick={() => void copyBranch(ws.branch)}
            >
              <Icon.Branch size={13} />
              <span className="sy-truncate sy-mono">{ws.branch}</span>
            </button>
            {runs.length > 1 && (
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
                  setTab("terminal");
                }}
              />
            )}
          </div>
        </div>
      </div>

      {(ws.error || ws.state === "merged" || ws.state === "discarded") && (
        <div className="sy-ws-notice">
          {ws.error ? (
            <Banner tone="danger">
              <strong>{t.failed}.</strong> {ws.error}
            </Banner>
          ) : (
            <Banner tone="info">{ws.state === "merged" ? t.closedMerged : t.closedDiscarded}</Banner>
          )}
        </div>
      )}

      {tab === "terminal" && (
        <TabPanel id="terminal">
          {ws.state === "preparing" && !shownRun ? (
            <EmptyState icon={<Spinner />} title={t.preparing} />
          ) : shownRun ? (
            <TerminalPane
              key={`${shownRun.id}-${String(live)}`}
              runId={shownRun.id}
              live={live}
              label={t.terminalLabel(ws.title)}
              focusKey={terminalFocus}
            />
          ) : detail ? (
            <EmptyState icon={<Icon.Terminal size={28} />} title={t.noRun} />
          ) : error ? (
            <EmptyState title={t.notLoaded} body={error} />
          ) : (
            <EmptyState icon={<Spinner />} title={strings.ui.common.loading} />
          )}
        </TabPanel>
      )}
      {tab === "changes" && (
        <TabPanel id="changes">
          {open ? (
            <>
              <DiffView workspaceId={workspaceId} version={diffStamp} review={review} toolbar={toolbar} />
              {editor}
            </>
          ) : (
            <EmptyState
              icon={<Icon.Diff size={28} />}
              title={
                ws.state === "preparing" ? t.preparing : ws.state === "merged" ? t.closedMerged : t.closedDiscarded
              }
            />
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
        <div className="sy-dock">
          {asking ? (
            <WorkspaceApprovals workspaceId={workspaceId} />
          ) : (
            <Composer
              ws={ws}
              agent={agent}
              focusKey={boxFocus}
              onSent={() => {
                setPickedRun(null);
              }}
            />
          )}
        </div>
      )}
    </div>
  );
}
