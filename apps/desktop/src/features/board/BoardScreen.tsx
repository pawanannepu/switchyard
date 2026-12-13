// The board (spec 0007, spec 0008, spec 0033): a column for what needs you,
// one for what is working and one for what waits for your turn. A column keeps
// its place when it is empty, so you always know where to look.

import { useNavigate } from "@tanstack/react-router";
import { useCallback, useMemo, useRef, useState, type KeyboardEvent } from "react";
import type { Workspace } from "@switchyard/protocol";
import { EngineDown } from "../../shell/EngineDown.tsx";
import { Toolbar } from "../../shell/Toolbar.tsx";
import { strings } from "../../strings.ts";
import { Button, EmptyState, Icon, IconButton, MenuButton, Segmented, useCommands } from "../../ui/index.ts";
import { openAddProject, openNewTask } from "../work/dialogs.ts";
import { GROUPS, groupOf, type Group } from "../work/status.ts";
import { setShowClosed, useWorkStore } from "../work/store.ts";
import { InterruptedBanner } from "../workspace/resume.tsx";
import { TerminalGrid } from "./TerminalGrid.tsx";
import { WorkspaceCard } from "./WorkspaceCard.tsx";
import { neighbour, type Direction } from "./neighbour.ts";
import { useGlide } from "./useGlide.ts";
import "./board.css";

const t = strings.work.board;
const g = strings.work.boardGrid;

const WAYS: Record<string, Direction> = {
  ArrowUp: "up",
  k: "up",
  ArrowDown: "down",
  j: "down",
  ArrowLeft: "left",
  h: "left",
  ArrowRight: "right",
  l: "right",
};

type View = "cards" | "terminals";

export function BoardScreen({ projectId }: { projectId?: string }) {
  const navigate = useNavigate();
  const workspaces = useWorkStore((s) => s.workspaces);
  const projects = useWorkStore((s) => s.projects);
  const order = useWorkStore((s) => s.projectOrder);
  const showClosed = useWorkStore((s) => s.showClosed);
  const loaded = useWorkStore((s) => s.loaded);
  const project = projectId ? projects[projectId] : undefined;
  const [view, setView] = useState<View>("cards");
  const [picked, setPicked] = useState<string | null>(null);
  const board = useRef<HTMLDivElement>(null);

  const columns = useMemo(() => {
    const by = new Map<Group, Workspace[]>(GROUPS.map((group) => [group, []]));
    for (const w of Object.values(workspaces)) {
      if (!projectId || w.project_id === projectId) by.get(groupOf(w))?.push(w);
    }
    // Whoever waits longest comes first; the rest, newest first.
    const since = (w: Workspace) => w.status_since ?? w.created_at;
    by.get("attention")?.sort((a, b) => since(a) - since(b));
    by.get("active")?.sort((a, b) => b.created_at - a.created_at);
    by.get("done")?.sort((a, b) => since(b) - since(a));
    by.get("closed")?.sort((a, b) => b.created_at - a.created_at);
    return GROUPS.filter((group) => showClosed || group !== "closed").map((group) => ({
      group,
      ids: (by.get(group) ?? []).map((w) => w.id),
    }));
  }, [workspaces, projectId, showClosed]);

  const all = useMemo(() => columns.flatMap((c) => c.ids), [columns]);
  const current = picked !== null && all.includes(picked) ? picked : all[0];
  useGlide(board, all.join(" "));

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const way = WAYS[e.key];
    if (e.metaKey || e.ctrlKey || e.altKey || !(e.target instanceof HTMLElement)) return;
    // Only from a card itself: in its buttons, the keys are theirs.
    if (!way || !e.target.classList.contains("sy-ws-card-link")) return;
    const links = [...e.currentTarget.querySelectorAll<HTMLElement>(".sy-ws-card-link")];
    const places = links.map((link) => {
      const { left, top } = (link.closest(".sy-ws-card") ?? link).getBoundingClientRect();
      return { left, top };
    });
    const to = neighbour(places, links.indexOf(e.target), way);
    e.preventDefault();
    if (to !== null) links[to]?.focus();
  };
  const onFocus = useCallback((id: string) => {
    setPicked(id);
  }, []);

  const start = () => {
    openNewTask(projectId ?? null);
  };
  useCommands([
    ...(project
      ? [
          {
            id: "board.new-task",
            icon: <Icon.Plus />,
            title: strings.work.projects.newTaskIn(project.name),
            group: "task" as const,
            shortcut: "mod+n",
            whileTyping: true,
            run: start,
          },
        ]
      : []),
    {
      id: "board.view-terminals",
      icon: view === "cards" ? <Icon.Terminal /> : <Icon.Cards />,
      title: `${g.view}: ${view === "cards" ? g.terminals : g.cards}`,
      menuTitle: view === "cards" ? strings.ui.menuBar.showTerminals : strings.ui.menuBar.showCards,
      group: "view",
      shortcut: "mod+shift+v",
      run: () => {
        setView((v) => (v === "cards" ? "terminals" : "cards"));
      },
    },
    {
      id: "board.toggle-closed",
      icon: <Icon.Eye />,
      title: t.showClosed,
      group: "view",
      run: () => void setShowClosed(!useWorkStore.getState().showClosed),
    },
    ...all.slice(0, 9).map((id, i) => ({
      id: `board.open-${String(i + 1)}`,
      title: workspaces[id]?.title ?? id,
      group: "open" as const,
      shortcut: `mod+${String(i + 1)}`,
      // Listed already, from anywhere; here it only has a key.
      hidden: true,
      run: () => void navigate({ to: "/workspace/$workspaceId", params: { workspaceId: id } }),
    })),
  ]);

  const summary = columns
    .filter((c) => c.ids.length > 0)
    .map((c) => t.summary[c.group](c.ids.length))
    .join(" · ");

  const body = () => {
    if (!loaded) return <EngineDown />;
    if (order.length === 0) {
      return (
        <EmptyState
          icon={<Icon.Folder size={28} />}
          title={t.first}
          body={strings.work.projects.none}
          action={
            <Button variant="primary" size="lg" onClick={openAddProject}>
              {strings.work.projects.add}
            </Button>
          }
        />
      );
    }
    if (all.length === 0) {
      return (
        <EmptyState
          icon={<Icon.Board size={28} />}
          title={t.empty}
          body={t.emptyBody}
          action={
            <Button variant="primary" size="lg" icon={<Icon.Plus />} onClick={start}>
              {strings.work.task.new}
            </Button>
          }
        />
      );
    }
    if (view === "terminals") {
      return <TerminalGrid workspaces={all.flatMap((id) => workspaces[id] ?? [])} />;
    }
    return (
      // The cards take the focus; this only moves it between them.
      <div className="sy-board" ref={board} role="presentation" onKeyDown={onKeyDown} data-columns={columns.length}>
        {columns.map(({ group, ids }) => (
          <section key={group} className="sy-board-column" data-group={group} aria-labelledby={`board-${group}`}>
            <h2 id={`board-${group}`}>
              {t.groups[group]}
              <span className="sy-badge" data-tone={group === "attention" && ids.length > 0 ? "waiting" : undefined}>
                {ids.length}
              </span>
            </h2>
            {ids.length === 0 ? (
              <p className="sy-board-none">{t.nothing[group]}</p>
            ) : (
              <ul>
                {ids.map((id) => (
                  <li key={id}>
                    <WorkspaceCard id={id} active={id === current} showProject={!projectId} onFocus={onFocus} />
                  </li>
                ))}
              </ul>
            )}
          </section>
        ))}
      </div>
    );
  };

  return (
    <div className="sy-screen">
      <Toolbar title={project?.name ?? t.title} detail={loaded && summary ? summary : undefined}>
        {project && (
          <IconButton
            label={strings.work.projectSettings.open}
            icon={<Icon.Settings />}
            onClick={() => void navigate({ to: "/project/$projectId/settings", params: { projectId: project.id } })}
          />
        )}
        <MenuButton
          label={t.options}
          items={[
            {
              id: "closed",
              label: t.showClosed,
              checked: showClosed,
              onSelect: () => void setShowClosed(!showClosed),
            },
          ]}
        />
        <Segmented
          label={g.view}
          selected={view}
          onSelect={setView}
          segments={[
            { id: "cards", label: g.cards, icon: <Icon.Cards size={14} /> },
            { id: "terminals", label: g.terminals, icon: <Icon.Terminal size={14} /> },
          ]}
        />
        <Button variant="primary" icon={<Icon.Plus />} title={`${strings.work.task.new} (⌘N)`} onClick={start}>
          {strings.work.task.new}
        </Button>
      </Toolbar>
      <div className="sy-screen-body sy-board-body">
        <InterruptedBanner />
        {body()}
      </div>
    </div>
  );
}
