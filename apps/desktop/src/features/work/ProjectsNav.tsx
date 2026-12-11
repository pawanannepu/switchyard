// The sidebar's project list (spec 0007, AC-13).

import { Link, useNavigate } from "@tanstack/react-router";
import { useMemo } from "react";
import { engine } from "../../engine/client.ts";
import { strings } from "../../strings.ts";
import { Icon, IconButton, MenuButton, confirm, toast, toastError } from "../../ui/index.ts";
import { openAddProject, openNewTask } from "./dialogs.ts";
import { useWorkStore } from "./store.ts";

const t = strings.work.projects;

async function toggleMute(id: string, name: string): Promise<void> {
  try {
    const current = await engine.call("project.settings", { project_id: id });
    const muted = current.values["notifications.muted"] === true;
    await engine.call("project.setting_set", {
      project_id: id,
      key: "notifications.muted",
      value: !muted as never,
    });
    toast(muted ? strings.work.notifications.unmuted(name) : strings.work.notifications.muted(name));
  } catch (e) {
    toastError(strings.work.notifications.mute, e);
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

export function ProjectsNav() {
  const navigate = useNavigate();
  const projects = useWorkStore((s) => s.projects);
  const order = useWorkStore((s) => s.projectOrder);
  const workspaces = useWorkStore((s) => s.workspaces);
  const counts = useMemo(() => {
    const c: Record<string, { open: number; attention: number }> = {};
    for (const w of Object.values(workspaces)) {
      if (w.state === "merged" || w.state === "discarded") continue;
      const entry = (c[w.project_id] ??= { open: 0, attention: 0 });
      entry.open += 1;
      if (w.attention_at != null || w.status === "waiting_input") entry.attention += 1;
    }
    return c;
  }, [workspaces]);

  return (
    <>
      <div className="sy-sidebar-section">
        <span className="sy-section-title sy-spacer">{strings.ui.shell.projects}</span>
        <IconButton label={t.add} icon={<Icon.Plus />} size="sm" onClick={openAddProject} />
      </div>
      <nav className="sy-nav sy-sidebar-projects" aria-label={strings.ui.shell.projects}>
        {order.length === 0 && (
          <p className="sy-faint" style={{ padding: "0 var(--sy-space-2)" }}>
            {strings.ui.shell.noProjects}
          </p>
        )}
        {order.map((id) => {
          const p = projects[id];
          if (!p) return null;
          const count = counts[id];
          return (
            <div key={id} className="sy-row" style={{ gap: 0 }}>
              <Link
                to="/project/$projectId"
                params={{ projectId: id }}
                className="sy-nav-link"
                style={{ flex: 1, minWidth: 0 }}
              >
                <Icon.Folder />
                <span className="sy-truncate">{p.name}</span>
                {count && count.attention > 0 ? (
                  <span className="sy-nav-count">{count.attention}</span>
                ) : count ? (
                  <span className="sy-faint" style={{ marginLeft: "auto" }}>
                    {count.open}
                  </span>
                ) : null}
              </Link>
              <MenuButton
                label={t.menu(p.name)}
                trigger={<Icon.ChevronDown size={12} />}
                items={[
                  {
                    id: "new",
                    label: t.newTaskIn(p.name),
                    icon: <Icon.Plus />,
                    onSelect: () => {
                      openNewTask(id);
                    },
                  },
                  {
                    id: "mute",
                    label: `${strings.work.notifications.mute} / ${strings.work.notifications.unmute.toLowerCase()}`,
                    icon: <Icon.BellOff />,
                    onSelect: () => void toggleMute(id, p.name),
                  },
                  {
                    id: "settings",
                    label: strings.work.projectSettings.open,
                    icon: <Icon.Settings />,
                    onSelect: () => void navigate({ to: "/project/$projectId/settings", params: { projectId: id } }),
                  },
                  { id: "archive", label: t.archive, onSelect: () => void archive(id, p.name) },
                ]}
              />
            </div>
          );
        })}
      </nav>
    </>
  );
}

export function WorkStatus() {
  const workspaces = useWorkStore((s) => s.workspaces);
  let running = 0;
  let queued = 0;
  let waiting = 0;
  for (const w of Object.values(workspaces)) {
    if (w.status === "running" || w.status === "starting") running += 1;
    else if (w.status === "queued") queued += 1;
    else if (w.status === "waiting_input") waiting += 1;
  }
  const s = strings.ui.shell;
  return (
    <span className="sy-row" style={{ gap: "var(--sy-space-3)" }}>
      <span>{s.running(running)}</span>
      {queued > 0 && <span>{s.queued(queued)}</span>}
      {waiting > 0 && <span style={{ color: "var(--sy-status-waiting)" }}>{s.waiting(waiting)}</span>}
    </span>
  );
}

export function WorkDialogs() {
  return null;
}
