// What you can do with a workspace, shared by its screen, the cards, the
// menus and the palette (spec 0007; spec 0032, AC-16).

import type { Workspace } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { strings } from "../../strings.ts";
import { Icon, confirm, copyText, toast, toastError, type MenuItem } from "../../ui/index.ts";
import { errorText, hasCode } from "../work/errors.ts";
import { agentName, putWorkspace, useWorkStore } from "../work/store.ts";
import { openWorkspaceIn } from "./handoff.tsx";
import { restartWorkspace, resumeWorkspace } from "./resume.tsx";

const t = strings.work.workspace;
const l = strings.work.lifecycle;

function find(id: string) {
  const { workspaces, projects, agents } = useWorkStore.getState();
  const ws = workspaces[id];
  if (!ws) return null;
  return { ws, base: projects[ws.project_id]?.base_branch ?? "main", agent: agentName(agents, ws.agent_id) };
}

/** The agent's process is there, working or waiting. */
export function isLive(ws: Workspace): boolean {
  return ws.live_run_id != null;
}

/** There is something to merge, as far as is known. */
export function canMerge(ws: Workspace): boolean {
  return ws.state === "ready" && ws.changes?.files !== 0;
}

/** The files an engine error names. */
function pathsOf(error: unknown): string[] {
  const data = (error as { data?: { paths?: unknown } }).data;
  return Array.isArray(data?.paths) ? data.paths.filter((p): p is string => typeof p === "string") : [];
}

function Paths({ why, paths }: { why: string; paths: readonly string[] }) {
  return (
    <>
      <p>{why}</p>
      {paths.length > 0 && (
        <ul className="sy-code sy-paths">
          {paths.map((p) => (
            <li key={p}>{p}</li>
          ))}
        </ul>
      )}
    </>
  );
}

interface MergeChoice {
  squash: boolean;
  deleteBranch: boolean;
}

/** Merge, and when it can't be done yet, say why and offer the way on. */
async function tryMerge(id: string, choice: MergeChoice): Promise<boolean> {
  const found = find(id);
  if (!found) return false;
  const { base, agent } = found;
  try {
    const result = await engine.call("workspace.merge", {
      workspace_id: id,
      strategy: choice.squash ? "squash" : "merge",
      delete_branch: choice.deleteBranch,
      confirm: true,
    });
    putWorkspace(result.workspace);
    toast(t.merged(result.commit), "success");
    return true;
  } catch (e) {
    const paths = pathsOf(e);
    if (hasCode(e, "MergeConflict")) {
      const ask = await confirm({
        title: t.conflictTitle(paths.length),
        body: <Paths why={t.conflictBody(base, paths.length)} paths={paths} />,
        confirmLabel: t.conflictAsk(agent),
      });
      if (ask) await followUp(id, t.conflictPrompt(base, paths));
      return false;
    }
    const dirty = hasCode(e, "BaseDirty");
    if (dirty || hasCode(e, "BaseMoved")) {
      const again = await confirm({
        title: dirty ? t.dirtyTitle : t.movedTitle(base),
        body: dirty ? <Paths why={t.dirtyBody(base)} paths={paths} /> : <p>{t.movedBody}</p>,
        confirmLabel: t.mergeAgain,
      });
      return again ? tryMerge(id, choice) : false;
    }
    toast(errorText(e), "danger");
    return false;
  }
}

/** Merge after a confirmation. Resolves true when merged. */
export async function mergeWorkspace(id: string): Promise<boolean> {
  const found = find(id);
  if (!found) return false;
  const answer = await confirm({
    title: t.mergeTitle(found.base),
    body: t.mergeBody(found.ws.branch, found.base),
    confirmLabel: t.merge,
    options: [
      { id: "squash", label: t.squash, initial: false },
      { id: "deleteBranch", label: t.deleteBranch, initial: true },
    ],
  });
  if (!answer) return false;
  return tryMerge(id, { squash: answer.squash ?? false, deleteBranch: answer.deleteBranch ?? true });
}

/** Discard after a confirmation. Resolves true when discarded. */
export async function discardWorkspace(id: string): Promise<boolean> {
  const answer = await confirm({
    title: t.discardTitle,
    body: t.discardBody,
    confirmLabel: t.discard,
    danger: true,
    options: [{ id: "deleteBranch", label: t.discardBranch, initial: true }],
  });
  if (!answer) return false;
  try {
    const result = await engine.call("workspace.discard", {
      workspace_id: id,
      delete_branch: answer.deleteBranch ?? true,
      confirm: true,
    });
    putWorkspace(result.workspace);
    toast(t.discarded, "success");
    return true;
  } catch (e) {
    toastError(t.discard, e);
    return false;
  }
}

/** End the workspace's live run. */
export async function stopRun(runId: string): Promise<void> {
  try {
    await engine.call("run.stop", { run_id: runId });
    toast(t.stopped);
  } catch (e) {
    toastError(t.stop, e);
  }
}

/** Stop the turn the agent is in, and leave it running. */
export async function interruptWorkspace(id: string): Promise<void> {
  try {
    await engine.call("workspace.interrupt", { workspace_id: id });
  } catch (e) {
    toastError(t.interrupt, e);
  }
}

/** Hold the agent's process still, or let it go on. */
export async function pauseWorkspace(id: string, pause: boolean): Promise<void> {
  try {
    await engine.call(pause ? "workspace.pause" : "workspace.unpause", { workspace_id: id });
  } catch (e) {
    toastError(pause ? l.pause : l.unpause, e);
  }
}

/** Send a message. Resolves true when it reached the agent. */
export async function followUp(id: string, text: string): Promise<boolean> {
  try {
    const r = await engine.call("workspace.follow_up", { workspace_id: id, text });
    if (r.started) toast(t.resumed, "success");
    return true;
  } catch (e) {
    toastError(t.followUp, e);
    return false;
  }
}

/** Put the branch's name on the clipboard. */
export async function copyBranch(branch: string): Promise<void> {
  try {
    await copyText(branch);
    toast(t.copiedBranch, "success");
  } catch (e) {
    toastError(t.copyBranch, e);
  }
}

/** Put the path of the workspace's folder on the clipboard. */
async function copyPath(path: string): Promise<void> {
  try {
    await copyText(path);
    toast(t.copiedPath, "success");
  } catch (e) {
    toastError(t.copyPath, e);
  }
}

/**
 * Everything you can do with a workspace now. `open` is there where its
 * screen isn't; `onGone` runs when you discarded it.
 */
export function workspaceMenu(
  ws: Workspace,
  { open, onGone }: { open?: () => void; onGone?: () => void } = {},
): MenuItem[] {
  const ready = ws.state === "ready";
  const live = isLive(ws);
  const items: (MenuItem | false | undefined)[] = [
    open && { id: "open", label: t.open, icon: <Icon.ArrowRight />, onSelect: open },
    ready && {
      id: "editor",
      label: strings.work.handoff.openEditor,
      icon: <Icon.Editor />,
      shortcut: "mod+o",
      onSelect: () => void openWorkspaceIn(ws.id, "editor"),
    },
    ready && {
      id: "terminal",
      label: strings.work.handoff.openTerminal,
      icon: <Icon.Terminal />,
      shortcut: "mod+shift+t",
      onSelect: () => void openWorkspaceIn(ws.id, "terminal"),
    },
    { id: "branch", label: t.copyBranch, icon: <Icon.Copy />, onSelect: () => void copyBranch(ws.branch) },
    ready && { id: "path", label: t.copyPath, icon: <Icon.Folder />, onSelect: () => void copyPath(ws.worktree_path) },
    live &&
      ws.status === "running" && {
        id: "interrupt",
        label: t.interrupt,
        icon: <Icon.Bolt />,
        shortcut: "mod+.",
        apart: true,
        onSelect: () => void interruptWorkspace(ws.id),
      },
    live && {
      id: "pause",
      label: ws.status === "paused" ? l.unpause : l.pause,
      icon: ws.status === "paused" ? <Icon.Play /> : <Icon.Pause />,
      apart: ws.status !== "running",
      onSelect: () => void pauseWorkspace(ws.id, ws.status !== "paused"),
    },
    live && {
      id: "stop",
      label: t.stop,
      icon: <Icon.Stop />,
      onSelect: () => void stopRun(ws.live_run_id ?? ""),
    },
    ready &&
      !live &&
      ws.latest_run?.resumable && {
        id: "resume",
        label: strings.work.resume.resume,
        icon: <Icon.Play />,
        apart: true,
        onSelect: () => void resumeWorkspace(ws.id),
      },
    ready &&
      !live &&
      ws.latest_run != null && {
        id: "restart",
        label: strings.work.resume.restart,
        icon: <Icon.Restart />,
        apart: !ws.latest_run.resumable,
        onSelect: () => void restartWorkspace(ws.id),
      },
    canMerge(ws) && {
      id: "merge",
      label: `${t.merge}…`,
      icon: <Icon.Merge />,
      shortcut: "mod+shift+m",
      apart: true,
      onSelect: () => void mergeWorkspace(ws.id),
    },
    ws.state !== "merged" &&
      ws.state !== "discarded" && {
        id: "discard",
        label: `${t.discard}…`,
        icon: <Icon.Trash />,
        danger: true,
        apart: !canMerge(ws),
        onSelect: () => {
          void discardWorkspace(ws.id).then((gone) => {
            if (gone) onGone?.();
          });
        },
      },
  ];
  return items.filter((i): i is MenuItem => Boolean(i));
}
