// What later features add to the workspace screen: toolbar buttons, facts,
// palette commands, extra tabs. One place, so the screen itself stays small.

import { Link } from "@tanstack/react-router";
import { useEffect, type ReactNode } from "react";
import { isBoolean } from "../../engine/guards.ts";
import { useEngineStore } from "../../engine/store.ts";
import { strings } from "../../strings.ts";
import { Button, Icon, IconButton, type Command } from "../../ui/index.ts";
import { loadProjectSettings, useProjectSetting } from "../project/settings.ts";
import { WorkspaceUsage } from "../usage/UsageScreen.tsx";
import { useWorkStore } from "../work/store.ts";
import { ActivityTab } from "./ActivityTab.tsx";
import { PullRequestTab } from "./PullRequestTab.tsx";
import { ScriptsTab } from "./ScriptsTab.tsx";
import { isLive, pauseWorkspace } from "./actions.tsx";
import { openWorkspaceIn } from "./handoff.tsx";
import { restartWorkspace, resumeWorkspace } from "./resume.tsx";

export interface WorkspaceTab {
  id: string;
  label: string;
  count?: number | undefined;
  render: () => ReactNode;
}

export interface WorkspaceExtensions {
  /** Toolbar buttons. */
  header: ReactNode;
  /** Facts beside the agent and the branch. */
  facts: ReactNode;
  commands: Command[];
  tabs: WorkspaceTab[];
}

/** Whether this workspace's agent runs sandboxed (spec 0010, AC-2). */
function SandboxFact({ projectId }: { projectId: string }) {
  const available = useEngineStore((s) => s.info?.sandbox?.available ?? false);
  const enabled = useProjectSetting(projectId, "sandbox.enabled", isBoolean) !== false;
  useEffect(() => {
    void loadProjectSettings(projectId).catch(() => {});
  }, [projectId]);
  const t = strings.work.projectSettings;
  const on = available && enabled;
  return (
    <span title={on ? t.sandboxedHint : t.notSandboxedHint}>
      <Icon.Shield size={13} />
      {on ? t.sandboxed : t.notSandboxed}
    </span>
  );
}

/** The extensions for one workspace (a hook: call it unconditionally). */
export function useWorkspaceExtensions(workspaceId: string): WorkspaceExtensions {
  const ws = useWorkStore((s) => s.workspaces[workspaceId]);
  const l = strings.work.lifecycle;
  const r = strings.work.resume;
  const h = strings.work.handoff;
  const open = ws?.state === "ready";
  const live = ws ? isLive(ws) : false;
  // A queued run has no process yet, and will get one by itself.
  const idle = open && !live && ws.latest_run != null && ws.status !== "queued" && ws.status !== "starting";
  const canResume = idle && ws.latest_run?.resumable === true;
  const paused = ws?.status === "paused";

  const commands: (Command | false)[] = [
    live && {
      id: "ws.pause",
      icon: paused ? <Icon.Play /> : <Icon.Pause />,
      title: paused ? l.unpause : l.pause,
      menuTitle: paused ? l.unpause : l.pause,
      group: "workspace",
      run: () => void pauseWorkspace(workspaceId, !paused),
    },
    canResume && {
      id: "ws.resume",
      icon: <Icon.Play />,
      title: r.resume,
      group: "workspace",
      run: () => void resumeWorkspace(workspaceId),
    },
    idle && {
      id: "ws.restart",
      icon: <Icon.Restart />,
      title: r.restart,
      group: "workspace",
      run: () => void restartWorkspace(workspaceId),
    },
    open && {
      id: "ws.open-editor",
      icon: <Icon.Editor />,
      title: h.openEditor,
      group: "workspace",
      shortcut: "mod+o",
      whileTyping: true,
      run: () => void openWorkspaceIn(workspaceId, "editor"),
    },
    open && {
      id: "ws.open-terminal",
      icon: <Icon.Terminal />,
      title: h.openTerminal,
      group: "workspace",
      shortcut: "mod+shift+t",
      whileTyping: true,
      run: () => void openWorkspaceIn(workspaceId, "terminal"),
    },
  ];

  return {
    header: (
      <>
        {ws && ws.siblings > 1 && (
          <Link to="/task/$taskId" params={{ taskId: ws.task_id }} className="sy-button" data-variant="ghost">
            <Icon.Compare /> {strings.work.compare.title}
          </Link>
        )}
        {paused && (
          <Button icon={<Icon.Play />} onClick={() => void pauseWorkspace(workspaceId, false)}>
            {l.unpause}
          </Button>
        )}
        {canResume && (
          <Button icon={<Icon.Play />} onClick={() => void resumeWorkspace(workspaceId)}>
            {r.resume}
          </Button>
        )}
        {idle && !canResume && (
          <Button icon={<Icon.Restart />} onClick={() => void restartWorkspace(workspaceId)}>
            {r.restart}
          </Button>
        )}
        {open && (
          <IconButton
            label={`${h.openEditor} (⌘O)`}
            icon={<Icon.Editor />}
            onClick={() => void openWorkspaceIn(workspaceId, "editor")}
          />
        )}
      </>
    ),
    facts: ws ? <SandboxFact projectId={ws.project_id} /> : null,
    commands: commands.filter((c): c is Command => c !== false),
    tabs: [
      { id: "activity", label: strings.work.activity.tab, render: () => <ActivityTab workspaceId={workspaceId} /> },
      { id: "scripts", label: strings.work.scripts.title, render: () => <ScriptsTab workspaceId={workspaceId} /> },
      { id: "pr", label: strings.work.pr.tab, render: () => <PullRequestTab workspaceId={workspaceId} /> },
      { id: "usage", label: strings.work.usage.tab, render: () => <WorkspaceUsage workspaceId={workspaceId} /> },
    ],
  };
}
