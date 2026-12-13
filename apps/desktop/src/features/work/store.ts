// Projects, workspaces and agents, mirrored from the engine (spec 0007).
// Loaded on connect, then kept current by `project.changed`,
// `workspace.changed` and `run.status`. Components select narrowly, so one
// status tick redraws one card.

import { create } from "zustand";
import type { AgentInfo, Project, Workspace } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { useEngineStore } from "../../engine/store.ts";
import { log } from "../../log.ts";

interface WorkState {
  loaded: boolean;
  projects: Record<string, Project>;
  /** Project ids, oldest first. */
  projectOrder: string[];
  workspaces: Record<string, Workspace>;
  agents: AgentInfo[];
  /** Include merged and discarded workspaces on the board. */
  showClosed: boolean;
}

export const useWorkStore = create<WorkState>(() => ({
  loaded: false,
  projects: {},
  projectOrder: [],
  workspaces: {},
  agents: [],
  showClosed: false,
}));

function putProject(project: Project): void {
  useWorkStore.setState((s) => {
    const projects = { ...s.projects, [project.id]: project };
    const order = s.projectOrder.includes(project.id) ? s.projectOrder : [...s.projectOrder, project.id];
    return { projects, projectOrder: order.filter((id) => !projects[id]?.archived_at) };
  });
}

export function putWorkspace(ws: Workspace): void {
  useWorkStore.setState((s) => ({ workspaces: { ...s.workspaces, [ws.id]: ws } }));
}

export async function loadProjects(): Promise<void> {
  const { projects } = await engine.call("project.list", { include_archived: false });
  useWorkStore.setState({
    projects: Object.fromEntries(projects.map((p) => [p.id, p])),
    projectOrder: projects.map((p) => p.id),
  });
}

export async function loadWorkspaces(): Promise<void> {
  const { workspaces } = await engine.call("workspace.list", {
    include_closed: useWorkStore.getState().showClosed,
  });
  useWorkStore.setState({ workspaces: Object.fromEntries(workspaces.map((w) => [w.id, w])) });
}

export async function loadAgents(): Promise<void> {
  const { agents } = await engine.call("agent.list", {});
  useWorkStore.setState({ agents });
}

export async function setShowClosed(show: boolean): Promise<void> {
  useWorkStore.setState({ showClosed: show });
  await loadWorkspaces();
}

/** Re-read one workspace (after a run status change). Coalesced per id. */
const pending = new Map<string, ReturnType<typeof setTimeout>>();
export function refreshWorkspace(id: string): void {
  if (pending.has(id)) return;
  pending.set(
    id,
    setTimeout(() => {
      pending.delete(id);
      engine
        .call("workspace.get", { workspace_id: id })
        .then((d) => {
          putWorkspace(d.workspace);
        })
        .catch((error: unknown) => {
          log.warn("workspace refresh failed", error);
        });
    }, 120),
  );
}

async function loadAll(): Promise<void> {
  try {
    await Promise.all([loadProjects(), loadWorkspaces(), loadAgents()]);
    useWorkStore.setState({ loaded: true });
  } catch (error) {
    log.warn("loading projects and workspaces failed", error);
  }
}

engine.on("project.changed", ({ project }) => {
  putProject(project);
});
engine.on("workspace.changed", ({ workspace }) => {
  putWorkspace(workspace);
});
engine.on("run.status", ({ workspace_id }) => {
  refreshWorkspace(workspace_id);
});

let wasConnected = false;
useEngineStore.subscribe((state) => {
  const connected = state.connection?.state === "connected";
  if (connected && !wasConnected) void loadAll();
  wasConnected = connected;
});

/** Open workspaces as the sidebar lists them: by project, newest first. */
export function openWorkspaces(
  workspaces: Readonly<Record<string, Workspace>>,
  order: readonly string[],
): { projectId: string; items: Workspace[] }[] {
  const open = Object.values(workspaces)
    .filter((w) => w.state === "ready" || w.state === "preparing")
    .sort((a, b) => b.created_at - a.created_at);
  return order.map((projectId) => ({ projectId, items: open.filter((w) => w.project_id === projectId) }));
}

/** Agents that can run tasks, installed first. */
export function launchableAgents(agents: readonly AgentInfo[]): AgentInfo[] {
  return agents
    .filter((a) => a.capabilities.launch && a.id !== "fake")
    .sort((a, b) => Number(b.detection?.installed ?? false) - Number(a.detection?.installed ?? false));
}

/** An agent's display name, from its id. */
export function agentName(agents: readonly AgentInfo[], id: string): string {
  return agents.find((a) => a.id === id)?.display_name ?? id;
}
