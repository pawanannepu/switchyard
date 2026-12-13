// The sidebar's projects, each with its open workspaces and their live state
// (spec 0007, AC-13; spec 0033): every agent in sight from every screen.

import { Link, useNavigate } from "@tanstack/react-router";
import { memo, useEffect, useMemo } from "react";
import type { Project, Workspace } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { isBoolean } from "../../engine/guards.ts";
import { useEngineStore } from "../../engine/store.ts";
import { toggleFolded, useLayout } from "../../shell/layout.ts";
import { strings } from "../../strings.ts";
import {
  AgentTile,
  Badge,
  Icon,
  IconButton,
  MenuButton,
  StatusMark,
  confirm,
  contextMenu,
  toast,
  toastError,
  type MenuItem,
} from "../../ui/index.ts";
import { loadProjectSettings, setProjectSetting, useProjectSetting } from "../project/settings.ts";
import { workspaceMenu } from "../workspace/actions.tsx";
import { openAddProject, openNewTask } from "./dialogs.ts";
import { countWorkspaces, hasNews } from "./status.ts";
import { agentName, openWorkspaces, useWorkStore } from "./store.ts";

const t = strings.work.projects;
const s = strings.ui.shell;

const n = strings.work.notifications;
const MUTED = "notifications.muted";

async function mute(id: string, on: boolean): Promise<void> {
  try {
    await setProjectSetting(id, MUTED, on);
  } catch (e) {
    toastError(n.mute, e);
  }
}

async function archive(id: string, name: string): Promise<void> {
  const ok = await confirm({ title: t.archiveConfirm(name), body: t.archiveBody, confirmLabel: t.archive });
  if (!ok) return;
  try {
    await engine.call("project.archive", { project_id: id });
    toast(t.archived(name));
  } catch (e) {
    toastError(t.archive, e);
  }
}

/** One workspace: its sign, its title, and a dot for news you haven't seen. */
const WorkspaceRow = memo(function WorkspaceRow({ id }: { id: string }) {
  const navigate = useNavigate();
  const ws = useWorkStore((st) => st.workspaces[id]);
  const agent = useWorkStore((st) => (ws ? agentName(st.agents, ws.agent_id) : ""));
  if (!ws) return null;
  const status = strings.ui.status[ws.status];
  const says = [status, ws.detail].filter(Boolean).join(": ");
  return (
    <li>
      <Link
        to="/workspace/$workspaceId"
        params={{ workspaceId: id }}
        className="sy-nav-link sy-nav-ws"
        title={`${ws.title}\n${agent} · ${says}`}
        aria-label={`${ws.title}, ${agent}, ${status}`}
        onContextMenu={contextMenu(strings.work.workspace.menu(ws.title), () =>
          workspaceMenu(ws, {
            open: () => void navigate({ to: "/workspace/$workspaceId", params: { workspaceId: id } }),
          }),
        )}
      >
        <StatusMark status={ws.status} />
        <span className="sy-truncate">{ws.title}</span>
        <span className="sy-spacer" />
        {/* Agents that share a task share its title. */}
        {ws.siblings > 1 && <AgentTile id={ws.agent_id} name={agent} />}
        {hasNews(ws) && <span className="sy-unread" title={strings.work.board.unread} />}
      </Link>
    </li>
  );
});

function ProjectGroup({ project, items }: { project: Project; items: readonly Workspace[] }) {
  const navigate = useNavigate();
  const folded = useLayout((l) => l.folded.includes(project.id));
  const { needsYou } = useMemo(() => countWorkspaces(items), [items]);
  const { id, name } = project;
  const connections = useEngineStore((e) => e.connections);
  const muted = useProjectSetting(id, MUTED, isBoolean) === true;
  useEffect(() => {
    // Without it, the project only looks as if it weren't muted.
    loadProjectSettings(id).catch(() => {});
  }, [id, connections]);
  const menu = (): MenuItem[] => [
    {
      id: "new",
      label: t.newTaskIn(name),
      icon: <Icon.Plus />,
      onSelect: () => {
        openNewTask(id);
      },
    },
    {
      id: "settings",
      label: strings.work.projectSettings.open,
      icon: <Icon.Settings />,
      onSelect: () => void navigate({ to: "/project/$projectId/settings", params: { projectId: id } }),
    },
    {
      id: "mute",
      label: n.mute,
      icon: <Icon.BellOff />,
      checked: muted,
      onSelect: () => void mute(id, !muted),
    },
    {
      id: "archive",
      label: `${t.archive}…`,
      icon: <Icon.Trash />,
      apart: true,
      onSelect: () => void archive(id, name),
    },
  ];
  return (
    <li className="sy-nav-project">
      <div className="sy-nav-project-head">
        <button
          type="button"
          className="sy-nav-fold"
          aria-expanded={!folded}
          aria-label={folded ? s.unfold(name) : s.fold(name)}
          onClick={() => {
            toggleFolded(id);
          }}
        >
          <Icon.Chevron size={12} />
        </button>
        <Link
          to="/project/$projectId"
          params={{ projectId: id }}
          className="sy-nav-link"
          onContextMenu={contextMenu(t.menu(name), menu)}
        >
          <span className="sy-truncate">{name}</span>
          {muted && (
            <span className="sy-nav-muted" role="img" aria-label={n.mutedHere} title={n.mutedHere}>
              <Icon.BellOff size={12} />
            </span>
          )}
          {needsYou > 0 && <Badge count={needsYou} label={s.waiting(needsYou)} tone="waiting" />}
        </Link>
        <span className="sy-nav-project-actions">
          <IconButton
            size="sm"
            label={t.newTaskIn(name)}
            icon={<Icon.Plus size={14} />}
            onClick={() => {
              openNewTask(id);
            }}
          />
          <MenuButton size="sm" label={t.menu(name)} items={menu()} />
        </span>
      </div>
      {!folded && (
        <ul>
          {items.map((w) => (
            <WorkspaceRow key={w.id} id={w.id} />
          ))}
          {items.length === 0 && <li className="sy-nav-none">{t.nothingOpen}</li>}
        </ul>
      )}
    </li>
  );
}

export function ProjectsNav() {
  const projects = useWorkStore((st) => st.projects);
  const order = useWorkStore((st) => st.projectOrder);
  const workspaces = useWorkStore((st) => st.workspaces);
  const loaded = useWorkStore((st) => st.loaded);
  const groups = useMemo(() => openWorkspaces(workspaces, order), [workspaces, order]);
  return (
    <nav className="sy-nav sy-nav-projects" aria-labelledby="nav-projects">
      <div className="sy-nav-title">
        <h2 id="nav-projects" className="sy-section-title">
          {s.projects}
        </h2>
        <IconButton size="sm" label={t.add} icon={<Icon.Plus size={14} />} onClick={openAddProject} />
      </div>
      {loaded && order.length === 0 && <p className="sy-nav-none">{s.noProjects}</p>}
      <ul>
        {groups.map(({ projectId, items }) => {
          const project = projects[projectId];
          return project ? <ProjectGroup key={projectId} project={project} items={items} /> : null;
        })}
      </ul>
    </nav>
  );
}
