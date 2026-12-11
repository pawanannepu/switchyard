// The board: every workspace at a glance, grouped by what it needs from you
// (spec 0007; spec 0008 adds keyboard navigation, attention and the queue).

import { useNavigate } from "@tanstack/react-router";
import { useMemo, useRef, useState, type KeyboardEvent } from "react";
import type { DisplayStatus, Workspace } from "@switchyard/protocol";
import { strings } from "../../strings.ts";
import { Button, EmptyState, Icon, Select, Switch, useCommands } from "../../ui/index.ts";
import { openAddProject, openNewTask } from "../work/dialogs.ts";
import { setShowClosed, useWorkStore } from "../work/store.ts";
import { InterruptedBanner } from "../workspace/resume.tsx";
import { TerminalGrid } from "./TerminalGrid.tsx";
import { WorkspaceCard } from "./WorkspaceCard.tsx";
import "./board.css";

const t = strings.work.board;

type Group = keyof typeof t.groups;

/** Which board group a workspace sits in. */
export function groupOf(ws: Workspace): Group {
  const urgent: DisplayStatus[] = ["waiting_input", "failed", "lost"];
  const working: DisplayStatus[] = ["queued", "preparing", "starting", "running", "paused"];
  const closed: DisplayStatus[] = ["merged", "discarded"];
  if (ws.error) return "attention";
  if (closed.includes(ws.status)) return "closed";
  if (urgent.includes(ws.status) || ws.attention_at != null) return "attention";
  if (working.includes(ws.status)) return "active";
  return "done";
}

const ORDER: Group[] = ["attention", "active", "done", "closed"];

export function BoardScreen({ projectId, taskId }: { projectId?: string; taskId?: string }) {
  const navigate = useNavigate();
  const workspaces = useWorkStore((s) => s.workspaces);
  const projects = useWorkStore((s) => s.projects);
  const order = useWorkStore((s) => s.projectOrder);
  const showClosed = useWorkStore((s) => s.showClosed);
  const loaded = useWorkStore((s) => s.loaded);
  const project = projectId ? projects[projectId] : undefined;

  const groups = useMemo(() => {
    const list = Object.values(workspaces)
      .filter((w) => (!projectId || w.project_id === projectId) && (!taskId || w.task_id === taskId))
      .sort((a, b) => b.created_at - a.created_at);
    const byGroup = new Map<Group, Workspace[]>(ORDER.map((g) => [g, []]));
    for (const w of list) byGroup.get(groupOf(w))?.push(w);
    return ORDER.map((g) => ({ group: g, items: byGroup.get(g) ?? [] })).filter((g) => g.items.length > 0);
  }, [workspaces, projectId, taskId]);

  // One flat order for keyboard navigation across groups.
  const flat = useMemo(() => groups.flatMap((g) => g.items.map((w) => w.id)), [groups]);
  const [active, setActive] = useState(0);
  const [view, setView] = useState<"cards" | "terminals">("cards");
  const current = Math.min(active, Math.max(0, flat.length - 1));
  const gridRef = useRef<HTMLDivElement>(null);

  const focusIndex = (i: number) => {
    setActive(i);
    const el = gridRef.current?.querySelectorAll<HTMLElement>(".sy-ws-card")[i];
    el?.focus();
  };

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (flat.length === 0) return;
    const cols = (() => {
      const first = gridRef.current?.querySelector<HTMLElement>(".sy-board-grid");
      if (!first) return 1;
      return getComputedStyle(first).gridTemplateColumns.split(" ").length;
    })();
    let next: number | null = null;
    if (e.key === "ArrowRight" || e.key === "l") next = Math.min(flat.length - 1, current + 1);
    else if (e.key === "ArrowLeft" || e.key === "h") next = Math.max(0, current - 1);
    else if (e.key === "ArrowDown" || e.key === "j") next = Math.min(flat.length - 1, current + cols);
    else if (e.key === "ArrowUp" || e.key === "k") next = Math.max(0, current - cols);
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = flat.length - 1;
    if (next === null) return;
    e.preventDefault();
    focusIndex(next);
  };

  useCommands([
    {
      id: "board.new-task",
      title: project ? strings.work.projects.newTaskIn(project.name) : strings.work.task.new,
      group: "task",
      shortcut: "mod+n",
      whileTyping: true,
      run: () => {
        openNewTask(projectId ?? null);
      },
    },
    {
      id: "board.view-terminals",
      title: `${strings.work.boardGrid.view}: ${strings.work.boardGrid.terminals}`,
      group: "view",
      run: () => {
        setView((v) => (v === "cards" ? "terminals" : "cards"));
      },
    },
    {
      id: "board.toggle-closed",
      title: t.showClosed,
      group: "view",
      run: () => void setShowClosed(!useWorkStore.getState().showClosed),
    },
    ...flat.slice(0, 9).map((id, i) => ({
      id: `board.open-${String(i + 1)}`,
      title: workspaces[id]?.title ?? id,
      group: "workspace" as const,
      shortcut: `mod+${String(i + 1)}`,
      keywords: workspaces[id]?.branch ?? "",
      run: () => void navigate({ to: "/workspace/$workspaceId", params: { workspaceId: id } }),
    })),
  ]);

  const title = project ? project.name : t.title;

  return (
    <div className="sy-screen">
      <header className="sy-screen-header">
        <h1>{title}</h1>
        <span className="sy-faint">{t.count(flat.length)}</span>
        <span className="sy-spacer" />
        {!projectId && order.length > 1 && (
          <div style={{ width: 200 }}>
            <Select
              label={t.filterProject}
              hideLabel
              value=""
              options={[
                { value: "", label: t.allProjects },
                ...order.map((id) => ({ value: id, label: projects[id]?.name ?? id })),
              ]}
              onChange={(e) => {
                if (e.target.value) void navigate({ to: "/project/$projectId", params: { projectId: e.target.value } });
              }}
            />
          </div>
        )}
        <div style={{ width: 130 }}>
          <Select
            label={strings.work.boardGrid.view}
            hideLabel
            value={view}
            options={[
              { value: "cards", label: strings.work.boardGrid.cards },
              { value: "terminals", label: strings.work.boardGrid.terminals },
            ]}
            onChange={(e) => {
              setView(e.target.value === "terminals" ? "terminals" : "cards");
            }}
          />
        </div>
        <Switch label={t.showClosed} checked={showClosed} onChange={(v) => void setShowClosed(v)} />
        <Button
          variant="primary"
          icon={<Icon.Plus />}
          onClick={() => {
            openNewTask(projectId ?? null);
          }}
        >
          {strings.work.task.new}
        </Button>
      </header>
      <div className="sy-screen-body">
        <InterruptedBanner />
        {view === "terminals" ? (
          <TerminalGrid workspaces={groups.flatMap((g) => g.items)} />
        ) : loaded && flat.length === 0 ? (
          <EmptyState
            icon={<Icon.Board size={28} />}
            title={order.length === 0 ? strings.ui.shell.noProjects : t.empty}
            body={order.length === 0 ? strings.work.projects.none : t.emptyBody}
            action={
              order.length === 0 ? (
                <Button variant="primary" onClick={openAddProject}>
                  {strings.work.projects.add}
                </Button>
              ) : (
                <Button
                  variant="primary"
                  onClick={() => {
                    openNewTask(projectId ?? null);
                  }}
                >
                  {strings.work.task.new}
                </Button>
              )
            }
          />
        ) : (
          <div className="sy-board" ref={gridRef} role="presentation" onKeyDown={onKeyDown}>
            {groups.map(({ group, items }) => (
              <section key={group} className="sy-board-group" aria-labelledby={`board-${group}`}>
                <h2 id={`board-${group}`}>
                  {t.groups[group]} <span className="sy-faint">{items.length}</span>
                </h2>
                <ul className="sy-board-grid">
                  {items.map((w) => {
                    const index = flat.indexOf(w.id);
                    return (
                      <li key={w.id}>
                        <WorkspaceCard
                          id={w.id}
                          active={index === current}
                          onFocus={() => {
                            setActive(index);
                          }}
                        />
                      </li>
                    );
                  })}
                </ul>
              </section>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
