// What features add to the shell: nav items, the sidebar, the status bar,
// palette commands, dialogs and settings to load. One place, so the shell
// stays small and each feature plugs in here.

import type { useNavigate } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { AddProjectDialog } from "../features/work/AddProjectDialog.tsx";
import { NewTaskDialog } from "../features/work/NewTaskDialog.tsx";
import { ProjectsNav, WorkStatus } from "../features/work/ProjectsNav.tsx";
import { openAddProject, openNewTask, useWorkDialogs } from "../features/work/dialogs.ts";
import { FillDialog } from "../features/templates/FillDialog.tsx";
import { useTemplates } from "../features/templates/store.ts";
import { useWorkStore } from "../features/work/store.ts";
import { ONBOARDING_SETTING, Welcome } from "../features/agents/Welcome.tsx";
import { useApprovals } from "../features/approvals/store.ts";
import { strings } from "../strings.ts";
import { Icon, type Command } from "../ui/index.ts";
import { NavLink } from "./NavLink.tsx";

type Navigate = ReturnType<typeof useNavigate>;

function NavItems() {
  const approvals = useApprovals((st) => Object.keys(st.pending).length);
  return (
    <>
      <NavLink to="/inbox" icon={<Icon.Inbox />} label={strings.ui.shell.inbox} count={approvals} />
      <NavLink to="/history" icon={<Icon.History />} label={strings.ui.shell.history} />
      <NavLink to="/agents" icon={<Icon.Agent />} label={strings.ui.shell.agents} />
      <NavLink to="/usage" icon={<Icon.History />} label={strings.ui.shell.usage} />
    </>
  );
}

/** Open workspaces, newest first: the order next and previous walk. */
function openWorkspaceIds(): string[] {
  return Object.values(useWorkStore.getState().workspaces)
    .filter((w) => w.state === "ready" || w.state === "preparing")
    .sort((a, b) => b.created_at - a.created_at)
    .map((w) => w.id);
}

function stepWorkspace(navigate: Navigate, step: number): void {
  const ids = openWorkspaceIds();
  if (ids.length === 0) return;
  const match = /^\/workspace\/(.+)$/.exec(currentPath());
  const at = match?.[1] ? ids.indexOf(match[1]) : -1;
  const next = ids[(at + step + ids.length) % ids.length] ?? ids[0];
  if (next) void navigate({ to: "/workspace/$workspaceId", params: { workspaceId: next } });
}

let pathReader: () => string = () => "";
/** The router registers how to read the current path (memory history). */
export function setPathReader(read: () => string): void {
  pathReader = read;
}
function currentPath(): string {
  return pathReader();
}

function Dialogs() {
  const addProject = useWorkDialogs((s) => s.addProject);
  const newTask = useWorkDialogs((s) => s.newTask);
  return (
    <>
      {addProject && <AddProjectDialog />}
      {newTask && <NewTaskDialog />}
      <Welcome />
      <FillDialog />
    </>
  );
}

export const shellSlots = {
  settingKeys: [
    ONBOARDING_SETTING,
    "limits.global_running",
    "updates.check",
    "notifications.enabled",
    "notifications.waiting_input",
    "notifications.approval",
    "notifications.finished",
    "notifications.failed",
  ] as string[],
  navItems: (): ReactNode => <NavItems />,
  sidebar: (): ReactNode => <ProjectsNav />,
  statusBar: (): ReactNode => <WorkStatus />,
  dialogs: (): ReactNode => <Dialogs />,
  commands: (navigate: Navigate): Command[] => [
    {
      id: "nav.history",
      title: strings.ui.shell.history,
      group: "navigation",
      shortcut: "g h",
      run: () => void navigate({ to: "/history" }),
    },
    {
      id: "nav.usage",
      title: strings.ui.shell.usage,
      group: "navigation",
      shortcut: "g u",
      run: () => void navigate({ to: "/usage" }),
    },
    {
      id: "nav.agents",
      title: strings.ui.shell.agents,
      group: "navigation",
      shortcut: "g a",
      run: () => void navigate({ to: "/agents" }),
    },
    {
      id: "nav.inbox",
      title: strings.ui.shell.inbox,
      group: "navigation",
      shortcut: "g i",
      run: () => void navigate({ to: "/inbox" }),
    },
    {
      id: "ws.next",
      title: strings.work.boardGrid.next,
      group: "navigation",
      shortcut: "mod+shift+]",
      whileTyping: true,
      run: () => {
        stepWorkspace(navigate, 1);
      },
    },
    {
      id: "ws.previous",
      title: strings.work.boardGrid.previous,
      group: "navigation",
      shortcut: "mod+shift+[",
      whileTyping: true,
      run: () => {
        stepWorkspace(navigate, -1);
      },
    },
    {
      id: "project.add",
      title: strings.work.projects.add,
      group: "project",
      shortcut: "mod+shift+o",
      run: openAddProject,
    },
    {
      id: "task.new",
      title: strings.work.task.new,
      group: "task",
      shortcut: "mod+n",
      whileTyping: true,
      run: () => {
        openNewTask(null);
      },
    },
    ...useTemplates.getState().all.map((tpl) => ({
      id: `template.${tpl.id}`,
      title: strings.work.templates.start(useWorkStore.getState().projects[tpl.project_id]?.name ?? "", tpl.name),
      group: "template" as const,
      keywords: tpl.body.slice(0, 200),
      run: () => {
        useTemplates.setState({ filling: tpl });
      },
    })),
    ...useWorkStore.getState().projectOrder.map((id) => ({
      id: `nav.project.${id}`,
      title: useWorkStore.getState().projects[id]?.name ?? id,
      group: "navigation" as const,
      keywords: "project",
      run: () => void navigate({ to: "/project/$projectId", params: { projectId: id } }),
    })),
  ],
};
