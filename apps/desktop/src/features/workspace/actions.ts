// Workspace actions shared by buttons, menus and the palette (spec 0007).

import { engine } from "../../engine/client.ts";
import { strings } from "../../strings.ts";
import { confirm, toast, toastError } from "../../ui/index.ts";
import { errorText, hasCode } from "../work/errors.ts";
import { putWorkspace, useWorkStore } from "../work/store.ts";

const t = strings.work.workspace;

/** Merge after a confirmation. Resolves true when merged. */
export async function mergeWorkspace(id: string): Promise<boolean> {
  const ws = useWorkStore.getState().workspaces[id];
  const project = ws ? useWorkStore.getState().projects[ws.project_id] : undefined;
  if (!ws) return false;
  const answer = await confirm({
    title: t.mergeTitle,
    body: t.mergeBody(ws.branch, project?.base_branch ?? "the base branch"),
    confirmLabel: t.merge,
    options: [
      { id: "squash", label: t.squash, initial: false },
      { id: "deleteBranch", label: t.deleteBranch, initial: true },
    ],
  });
  if (!answer) return false;
  try {
    const result = await engine.call("workspace.merge", {
      workspace_id: id,
      strategy: answer.squash ? "squash" : "merge",
      delete_branch: answer.deleteBranch ?? true,
      confirm: true,
    });
    putWorkspace(result.workspace);
    toast(t.merged(result.commit), "success");
    return true;
  } catch (e) {
    if (hasCode(e, "MergeConflict")) {
      const paths = (e as { data?: { paths?: string[] } }).data?.paths ?? [];
      toast(t.conflict(paths.length), "danger");
    } else {
      toast(errorText(e), "danger");
    }
    return false;
  }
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

/** Stop the workspace's live run. */
export async function stopRun(runId: string): Promise<void> {
  try {
    await engine.call("run.stop", { run_id: runId });
    toast(t.stopped);
  } catch (e) {
    toastError(t.stop, e);
  }
}

/** Send a follow up. Resolves true when it reached the agent. */
export async function followUp(id: string, text: string): Promise<boolean> {
  try {
    const r = await engine.call("workspace.follow_up", { workspace_id: id, text });
    toast(r.started ? t.resumed : t.sent, "success");
    return true;
  } catch (e) {
    toastError(t.followUp, e);
    return false;
  }
}
