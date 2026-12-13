// What features add to the shell: palette commands, dialogs and settings to
// load. One place, so the shell stays small and each feature plugs in here.

import type { useNavigate } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { AddProjectDialog } from "../features/work/AddProjectDialog.tsx";
import { NewTaskDialog } from "../features/work/NewTaskDialog.tsx";
import { openAddProject, openNewTask, useWorkDialogs } from "../features/work/dialogs.ts";
import { FillDialog } from "../features/templates/FillDialog.tsx";
import { useTemplates } from "../features/templates/store.ts";
import { GROUPS, groupOf } from "../features/work/status.ts";
import { agentName, openWorkspaces, useWorkStore } from "../features/work/store.ts";
import { ONBOARDING_SETTING, Welcome } from "../features/agents/Welcome.tsx";
import { strings } from "../strings.ts";
import { Icon, StatusMark, type Command } from "../ui/index.ts";

type Navigate = ReturnType<typeof useNavigate>;

function stepWorkspace(navigate: Navigate, step: number): void {
  // The order the sidebar shows them in.
  const { workspaces, projectOrder } = useWorkStore.getState();
  const ids = openWorkspaces(workspaces, projectOrder).flatMap((g) => g.items.map((w) => w.id));
  if (ids.length === 0) return;
  const here = shownWorkspace();
  const at = here ? ids.indexOf(here) : -1;
  const next = ids[(at + step + ids.length) % ids.length] ?? ids[0];
  if (next) void navigate({ to: "/workspace/$workspaceId", params: { workspaceId: next } });
}

let pathReader: () => string = () => "";
/** The router registers how to read the current path (memory history). */
export function setPathReader(read: () => string): void {
  pathReader = read;
}
/** The workspace on the screen, if that is what it shows. */
function shownWorkspace(): string | undefined {
  return /^\/workspace\/(.+)$/.exec(pathReader())?.[1];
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

/** Those that need you come first; the one you are in needs no way to it. */
function rankOf(id: string): number | null {
  const ws = useWorkStore.getState().workspaces[id];
  if (!ws || id === shownWorkspace()) return null;
  return GROUPS.indexOf(groupOf(ws));
}

/** A workspace's sign in the palette, right also while the list is open. */
function LiveMark({ id }: { id: string }) {
  const status = useWorkStore((s) => s.workspaces[id]?.status);
  return status ? <StatusMark status={status} /> : null;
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
  dialogs: (): ReactNode => <Dialogs />,
  commands: (navigate: Navigate): Command[] => [
    ...openWorkspaces(useWorkStore.getState().workspaces, useWorkStore.getState().projectOrder).flatMap(({ items }) =>
      items.map((w) => ({
        id: `open.${w.id}`,
        title: w.title,
        group: "open" as const,
        icon: <LiveMark id={w.id} />,
        detail: [
          agentName(useWorkStore.getState().agents, w.agent_id),
          useWorkStore.getState().projects[w.project_id]?.name,
        ]
          .filter(Boolean)
          .join(" · "),
        rank: () => rankOf(w.id),
        keywords: [w.branch, w.agent_id, useWorkStore.getState().projects[w.project_id]?.name].join(" "),
        run: () => void navigate({ to: "/workspace/$workspaceId", params: { workspaceId: w.id } }),
      })),
    ),
    {
      id: "nav.history",
      icon: <Icon.History />,
      title: strings.ui.shell.history,
      group: "navigation",
      shortcut: "g h",
      run: () => void navigate({ to: "/history" }),
    },
    {
      id: "nav.usage",
      icon: <Icon.Chart />,
      title: strings.ui.shell.usage,
      group: "navigation",
      shortcut: "g u",
      run: () => void navigate({ to: "/usage" }),
    },
    {
      id: "nav.agents",
      icon: <Icon.Agent />,
      title: strings.ui.shell.agents,
      group: "navigation",
      shortcut: "g a",
      run: () => void navigate({ to: "/agents" }),
    },
    {
      id: "nav.inbox",
      icon: <Icon.Inbox />,
      title: strings.ui.shell.inbox,
      group: "navigation",
      shortcut: "g i",
      run: () => void navigate({ to: "/inbox" }),
    },
    {
      id: "ws.next",
      icon: <Icon.ArrowDown />,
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
      icon: <Icon.ArrowUp />,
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
      icon: <Icon.Folder />,
      title: strings.work.projects.add,
      group: "project",
      shortcut: "mod+shift+o",
      run: openAddProject,
    },
    {
      id: "task.new",
      icon: <Icon.Plus />,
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
      icon: <Icon.Template />,
      title: strings.work.templates.start(useWorkStore.getState().projects[tpl.project_id]?.name ?? "", tpl.name),
      group: "template" as const,
      keywords: tpl.body.slice(0, 200),
      run: () => {
        useTemplates.setState({ filling: tpl });
      },
    })),
    ...useWorkStore.getState().projectOrder.map((id) => ({
      id: `nav.project.${id}`,
      icon: <Icon.Folder />,
      title: useWorkStore.getState().projects[id]?.name ?? id,
      group: "navigation" as const,
      keywords: "project",
      run: () => void navigate({ to: "/project/$projectId", params: { projectId: id } }),
    })),
  ],
};
