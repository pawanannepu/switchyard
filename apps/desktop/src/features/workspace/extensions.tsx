// What later features add to the workspace screen: header buttons, menu
// items, palette commands, extra tabs and the diff's review layer. One
// place, so the screen itself stays small.

import { Link } from "@tanstack/react-router";
import { useEffect, type ReactNode } from "react";
import { useEngineStore } from "../../engine/store.ts";
import { strings } from "../../strings.ts";
import type { Command, MenuItem } from "../../ui/index.ts";
import { Button, Icon, IconButton } from "../../ui/index.ts";
import { openWorkspaceIn } from "./handoff.tsx";
import { restartWorkspace, resumeWorkspace } from "./resume.tsx";
import { isBoolean } from "../../engine/guards.ts";
import { loadProjectSettings, useProjectSetting } from "../project/settings.ts";
import { useWorkStore } from "../work/store.ts";
import type { DiffReview } from "./DiffView.tsx";
import { WorkspaceUsage } from "../usage/UsageScreen.tsx";
import { engine } from "../../engine/client.ts";
import { toast, toastError } from "../../ui/index.ts";
import { ActivityTab } from "./ActivityTab.tsx";
import { PullRequestTab } from "./PullRequestTab.tsx";
import { ScriptsTab } from "./ScriptsTab.tsx";

export interface WorkspaceTab {
  id: string;
  label: string;
  count?: number | undefined;
  render: () => ReactNode;
}

export interface WorkspaceExtensions {
  header: ReactNode;
  menu: MenuItem[];
  commands: Command[];
  tabs: WorkspaceTab[];
  diffProps: { review?: DiffReview; toolbar?: ReactNode };
}

/** Whether this workspace's agent runs sandboxed (spec 0010, AC-2). */
function SandboxChip({ projectId }: { projectId: string }) {
  const available = useEngineStore((s) => s.info?.sandbox?.available ?? false);
  const enabled = useProjectSetting(projectId, "sandbox.enabled", isBoolean) !== false;
  useEffect(() => {
    void loadProjectSettings(projectId).catch(() => {});
  }, [projectId]);
  const t = strings.work.projectSettings;
  const on = available && enabled;
  return (
    <span
      className="sy-status"
      data-tone={on ? "finished" : "neutral"}
      title={on ? t.sandboxedHint : t.notSandboxedHint}
    >
      <Icon.Key size={12} />
      {on ? t.sandboxed : t.notSandboxed}
    </span>
  );
}

/** The extensions for one workspace (a hook: call it unconditionally). */
export function useWorkspaceExtensions(workspaceId: string): WorkspaceExtensions {
  const projectId = useWorkStore((s) => s.workspaces[workspaceId]?.project_id);
  const open = useWorkStore((s) => s.workspaces[workspaceId]?.state === "ready");
  const latest = useWorkStore((s) => s.workspaces[workspaceId]?.latest_run);
  const liveAgent = latest ? ["queued", "starting", "running", "waiting_input"].includes(latest.status) : false;
  const canResume = open && !liveAgent && latest?.resumable === true;
  const status = useWorkStore((s) => s.workspaces[workspaceId]?.status);
  const l = strings.work.lifecycle;
  const pauseOrContinue = (pause: boolean) => {
    engine
      .call(pause ? "workspace.pause" : "workspace.unpause", { workspace_id: workspaceId })
      .then(() => {
        toast(pause ? l.paused : l.continued);
      })
      .catch((e: unknown) => {
        toastError(pause ? l.pause : l.unpause, e);
      });
  };
  const canRestart = open && !liveAgent;
  const r = strings.work.resume;
  const compareTask = useWorkStore((s) => {
    const w = s.workspaces[workspaceId];
    return w && w.siblings > 1 ? w.task_id : null;
  });
  const h = strings.work.handoff;
  return {
    header: (
      <>
        {projectId ? <SandboxChip projectId={projectId} /> : null}
        {compareTask && (
          <Link
            to="/task/$taskId"
            params={{ taskId: compareTask }}
            className="sy-button"
            data-variant="ghost"
            data-size="sm"
          >
            <Icon.Compare /> {strings.work.compare.title}
          </Link>
        )}
        {open && liveAgent && status !== "paused" && (
          <IconButton
            label={l.pause}
            icon={<Icon.Pause />}
            onClick={() => {
              pauseOrContinue(true);
            }}
          />
        )}
        {status === "paused" && (
          <Button
            size="sm"
            variant="primary"
            icon={<Icon.Play />}
            onClick={() => {
              pauseOrContinue(false);
            }}
          >
            {l.unpause}
          </Button>
        )}
        {canResume && (
          <Button size="sm" variant="primary" icon={<Icon.Play />} onClick={() => void resumeWorkspace(workspaceId)}>
            {r.resume}
          </Button>
        )}
        {canRestart && latest && (
          <Button size="sm" icon={<Icon.Restart />} onClick={() => void restartWorkspace(workspaceId)}>
            {r.restart}
          </Button>
        )}
        {open && (
          <>
            <IconButton
              label={h.openEditor}
              icon={<Icon.Editor />}
              onClick={() => void openWorkspaceIn(workspaceId, "editor")}
            />
            <IconButton
              label={h.openTerminal}
              icon={<Icon.Terminal />}
              onClick={() => void openWorkspaceIn(workspaceId, "terminal")}
            />
          </>
        )}
      </>
    ),
    menu: [],
    commands: open
      ? [
          ...(liveAgent && status !== "paused"
            ? [
                {
                  id: "ws.pause",
                  title: l.pause,
                  group: "workspace" as const,
                  run: () => {
                    pauseOrContinue(true);
                  },
                },
              ]
            : []),
          ...(status === "paused"
            ? [
                {
                  id: "ws.unpause",
                  title: l.unpause,
                  group: "workspace" as const,
                  run: () => {
                    pauseOrContinue(false);
                  },
                },
              ]
            : []),
          ...(canResume
            ? [
                {
                  id: "ws.resume",
                  title: r.resume,
                  group: "workspace" as const,
                  run: () => void resumeWorkspace(workspaceId),
                },
              ]
            : []),
          ...(canRestart
            ? [
                {
                  id: "ws.restart",
                  title: r.restart,
                  group: "workspace" as const,
                  run: () => void restartWorkspace(workspaceId),
                },
              ]
            : []),
          {
            id: "ws.open-editor",
            title: h.openEditor,
            group: "workspace",
            shortcut: "mod+o",
            run: () => void openWorkspaceIn(workspaceId, "editor"),
          },
          {
            id: "ws.open-terminal",
            title: h.openTerminal,
            group: "workspace",
            shortcut: "mod+shift+t",
            run: () => void openWorkspaceIn(workspaceId, "terminal"),
          },
        ]
      : [],
    tabs: [
      { id: "activity", label: strings.work.activity.tab, render: () => <ActivityTab workspaceId={workspaceId} /> },
      { id: "scripts", label: strings.work.scripts.title, render: () => <ScriptsTab workspaceId={workspaceId} /> },
      { id: "pr", label: strings.work.pr.tab, render: () => <PullRequestTab workspaceId={workspaceId} /> },
      { id: "usage", label: strings.work.usage.tab, render: () => <WorkspaceUsage workspaceId={workspaceId} /> },
    ],
    diffProps: {},
  };
}
