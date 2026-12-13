// The inbox (spec 0011, AC-1 to AC-3; spec 0032, AC-9 to AC-12): everything
// that needs you, from every agent, in one keyboard driven list.

import { useNavigate } from "@tanstack/react-router";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import type { Approval, Workspace } from "@switchyard/protocol";
import { Toolbar } from "../../shell/Toolbar.tsx";
import { strings } from "../../strings.ts";
import {
  AgentTile,
  Button,
  EmptyState,
  Icon,
  Segmented,
  SplitPane,
  StatusMark,
  useCommands,
  type StatusKey,
} from "../../ui/index.ts";
import { Age } from "../../ui/time.tsx";
import { QuickActions } from "../board/QuickActions.tsx";
import { countWorkspaces, needsYou } from "../work/status.ts";
import { agentName, useWorkStore } from "../work/store.ts";
import { ApprovalHistory } from "./History.tsx";
import { LedUp } from "./LedUp.tsx";
import { Request, type RequestHandle } from "./Request.tsx";
import { sortedPending, useApprovals } from "./store.ts";
import "./approvals.css";

const t = strings.approvals;

/** One row: a request, or a workspace that needs you for another reason. */
interface Item {
  id: string;
  workspaceId: string;
  ws: Workspace | undefined;
  approval: Approval | null;
  title: string;
  since: number;
}

/** Keys this soon (ms) after the row under them changed are ignored. */
const SETTLE_MS = 600;

function itemsOf(pending: Record<string, Approval>, workspaces: Record<string, Workspace>): Item[] {
  const requests = sortedPending(pending);
  const asking = new Set(requests.map((a) => a.workspace_id));
  return [
    ...requests.map((a) => ({
      id: a.id,
      workspaceId: a.workspace_id,
      ws: workspaces[a.workspace_id],
      approval: a,
      // Its kind says it all; what differs is the task.
      title: a.kind === "trust" ? (workspaces[a.workspace_id]?.title ?? a.summary) : a.summary,
      since: a.requested_at,
    })),
    ...Object.values(workspaces)
      .filter((w) => needsYou(w) && !asking.has(w.id))
      .map((w) => ({
        id: w.id,
        workspaceId: w.id,
        ws: w,
        approval: null,
        title: w.error ?? w.detail ?? strings.ui.status[w.status],
        since: w.status_since ?? w.created_at,
      }))
      .sort((a, b) => a.since - b.since),
  ];
}

function statusOf(item: Item): StatusKey {
  if (item.approval) return item.approval.kind === "question" ? "needs_answer" : "needs_approval";
  return item.ws?.status ?? "waiting_input";
}

export function InboxScreen() {
  const navigate = useNavigate();
  const pending = useApprovals((s) => s.pending);
  const workspaces = useWorkStore((s) => s.workspaces);
  const projects = useWorkStore((s) => s.projects);
  const agents = useWorkStore((s) => s.agents);
  const [tab, setTab] = useState<"waiting" | "answered">("waiting");
  const list = useMemo(() => itemsOf(pending, workspaces), [pending, workspaces]);
  const count = useMemo(() => countWorkspaces(Object.values(workspaces)).needsYou, [workspaces]);

  // The pick is an id, so that a request that comes or goes never puts
  // another one under your keys. The index only says where to go next.
  const [picked, setPicked] = useState<{ id: string | null; index: number }>({ id: null, index: 0 });
  const found = list.findIndex((i) => i.id === picked.id);
  const active = found >= 0 ? found : Math.min(picked.index, Math.max(0, list.length - 1));
  const current = list[active];
  const currentId = current?.id;
  const shownAt = useRef(0);
  const choose = (index: number) => {
    setPicked({ id: list[index]?.id ?? null, index });
  };
  const listRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    shownAt.current = Date.now();
    // The keys work at once, unless you are somewhere else on the page.
    if (document.activeElement === document.body) listRef.current?.focus();
  }, [currentId]);

  const request = useRef<RequestHandle>(null);
  const openCurrent = () => {
    if (current) void navigate({ to: "/workspace/$workspaceId", params: { workspaceId: current.workspaceId } });
  };

  const approval = current?.approval;
  useCommands(
    approval
      ? [
          {
            id: "approval.approve",
            title: `${t.approve}: ${approval.summary}`,
            group: "workspace",
            run: () => request.current?.approve(),
          },
          {
            id: "approval.deny",
            title: `${t.deny}: ${approval.summary}`,
            group: "workspace",
            run: () => request.current?.deny(),
          },
        ]
      : [],
  );

  const answer = (run: ((r: RequestHandle) => void) | null) => {
    if (run && request.current && Date.now() - shownAt.current >= SETTLE_MS) run(request.current);
  };
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const next = () => {
      choose(Math.min(list.length - 1, active + 1));
    };
    const previous = () => {
      choose(Math.max(0, active - 1));
    };
    const keys: Record<string, () => void> = {
      j: next,
      ArrowDown: next,
      k: previous,
      ArrowUp: previous,
      a: () => {
        answer((r) => {
          r.approve();
        });
      },
      A: () => {
        answer((r) => {
          r.always();
        });
      },
      d: () => {
        answer((r) => {
          r.deny();
        });
      },
      m: () => request.current?.focusMessage(),
      Enter: openCurrent,
    };
    const run = keys[e.key];
    if (!run) return;
    e.preventDefault();
    run();
  };

  const ws = current?.ws;
  const name = ws ? agentName(agents, ws.agent_id) : "";
  return (
    <div className="sy-screen">
      <Toolbar title={t.title} detail={count > 0 ? strings.ui.shell.waiting(count) : t.empty}>
        <Segmented
          label={t.title}
          selected={tab}
          onSelect={setTab}
          segments={[
            { id: "waiting", label: t.waiting },
            { id: "answered", label: t.history },
          ]}
        />
      </Toolbar>
      <div className="sy-screen-body" data-flush="true">
        {tab === "answered" ? (
          <ApprovalHistory />
        ) : list.length === 0 || !current ? (
          <EmptyState icon={<StatusMark status="finished" size={30} />} title={t.empty} body={t.emptyBody} />
        ) : (
          <SplitPane
            name="inbox"
            label={t.listWidth}
            initial={340}
            min={260}
            max={520}
            stacks
            start={
              <div
                ref={listRef}
                className="sy-listbox sy-inbox-list"
                role="listbox"
                aria-label={t.list}
                tabIndex={0}
                aria-activedescendant={`apr-${current.id}`}
                onKeyDown={onKeyDown}
              >
                {list.map((item, i) => (
                  // The list owns focus (aria-activedescendant); clicks still select.
                  // eslint-disable-next-line jsx-a11y/click-events-have-key-events
                  <div
                    key={item.id}
                    id={`apr-${item.id}`}
                    role="option"
                    aria-selected={item === current}
                    tabIndex={-1}
                    className="sy-option sy-inbox-item"
                    onClick={() => {
                      choose(i);
                      listRef.current?.focus();
                    }}
                  >
                    <StatusMark status={statusOf(item)} />
                    <div className="sy-inbox-item-main">
                      <div className="sy-inbox-item-top">
                        <span className="sy-truncate">
                          {item.approval ? t.kinds[item.approval.kind] : strings.ui.status[statusOf(item)]}
                        </span>
                        <span className="sy-spacer" />
                        <span className="sy-faint sy-small">
                          <Age at={item.since} />
                        </span>
                      </div>
                      <div className="sy-inbox-item-title">{item.title}</div>
                      {item.ws && (
                        <div className="sy-inbox-item-who">
                          <AgentTile id={item.ws.agent_id} name={agentName(agents, item.ws.agent_id)} />
                          <span className="sy-truncate">{item.ws.title}</span>
                        </div>
                      )}
                    </div>
                  </div>
                ))}
              </div>
            }
            end={
              <section className="sy-inbox-detail" aria-label={current.title}>
                <div className="sy-inbox-card">
                  <header className="sy-inbox-head">
                    <StatusMark status={statusOf(current)} size={20} />
                    <div className="sy-inbox-head-main">
                      <h2>
                        {current.approval ? t.kinds[current.approval.kind] : strings.ui.status[statusOf(current)]}
                      </h2>
                      {ws && (
                        <p className="sy-muted sy-small">
                          {[name, ws.title, projects[ws.project_id]?.name].filter(Boolean).join(" · ")}
                        </p>
                      )}
                    </div>
                    <Button icon={<Icon.Terminal />} onClick={openCurrent}>
                      {t.openWorkspace}
                    </Button>
                  </header>
                  {current.approval ? (
                    <Request
                      key={current.approval.id}
                      approval={current.approval}
                      agent={name}
                      home={ws?.worktree_path}
                      handle={request}
                      onDone={() => listRef.current?.focus()}
                    />
                  ) : (
                    <>
                      <p className="sy-inbox-said">{current.title}</p>
                      {ws && (
                        <div className="sy-request-actions">
                          <QuickActions ws={ws} approval={undefined} />
                        </div>
                      )}
                    </>
                  )}
                </div>
                {ws && (
                  <LedUp
                    key={current.id}
                    workspaceId={ws.id}
                    approvalId={current.approval?.id ?? null}
                    agent={{ id: ws.agent_id, name }}
                  />
                )}
              </section>
            }
          />
        )}
      </div>
    </div>
  );
}

/** The oldest pending request of one workspace, to answer in place (spec 0011, AC-5). */
export function WorkspaceApprovals({ workspaceId }: { workspaceId: string }) {
  const pending = useApprovals((s) => s.pending);
  const agentId = useWorkStore((s) => s.workspaces[workspaceId]?.agent_id ?? "");
  const home = useWorkStore((s) => s.workspaces[workspaceId]?.worktree_path);
  const agent = useWorkStore((s) => agentName(s.agents, agentId));
  const mine = sortedPending(pending).filter((a) => a.workspace_id === workspaceId);
  const first = mine[0];
  if (!first) return null;
  return (
    <section className="sy-inbox-card sy-request-dock" aria-label={t.kinds[first.kind]}>
      <header className="sy-inbox-head">
        <StatusMark status={first.kind === "question" ? "needs_answer" : "needs_approval"} size={18} />
        <h2>{t.kinds[first.kind]}</h2>
        {mine.length > 1 && <span className="sy-faint sy-small">{t.more(mine.length - 1)}</span>}
      </header>
      <Request key={first.id} approval={first} agent={agent} home={home} />
    </section>
  );
}
