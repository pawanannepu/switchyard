// The sidebar: where to go, every agent under its project, and how the
// engine is doing (spec 0006, AC-9; spec 0033).

import { Link } from "@tanstack/react-router";
import { useMemo, type KeyboardEvent } from "react";
import { useEngineStore } from "../engine/store.ts";
import { ProjectsNav } from "../features/work/ProjectsNav.tsx";
import { openNewTask } from "../features/work/dialogs.ts";
import { countWorkspaces } from "../features/work/status.ts";
import { useWorkStore } from "../features/work/store.ts";
import { strings } from "../strings.ts";
import { Icon, Kbd, openPalette } from "../ui/index.ts";
import { NavLink } from "./NavLink.tsx";
import { SidebarToggle } from "./Toolbar.tsx";

const s = strings.ui.shell;

/** The arrow keys walk the rows; Enter opens one, as for any link. */
function walk(e: KeyboardEvent<HTMLElement>): void {
  const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
  if (step === 0 || e.metaKey || e.ctrlKey || e.altKey) return;
  const rows = [...e.currentTarget.querySelectorAll<HTMLElement>(".sy-nav-link")];
  const at = rows.findIndex((row) => row === document.activeElement);
  if (at < 0) return;
  e.preventDefault();
  rows[Math.min(rows.length - 1, Math.max(0, at + step))]?.focus();
}

/** How the engine is, and how much it has to do. */
function EngineStatus() {
  const state = useEngineStore((st) => st.connection?.state ?? "connecting");
  const workspaces = useWorkStore((st) => st.workspaces);
  const { running, queued } = useMemo(() => countWorkspaces(Object.values(workspaces)), [workspaces]);
  const c = strings.connection;
  const load = [running > 0 ? s.running(running) : s.quiet, ...(queued > 0 ? [s.queued(queued)] : [])].join(" · ");
  const says = {
    connected: load,
    stopped: c.stopped,
    failed: c.failed,
    incompatible: c.incompatible,
    connecting: c.connecting,
  }[state];
  return (
    <Link
      to="/settings"
      className="sy-engine"
      data-state={state}
      aria-label={`${s.engine}: ${state === "connected" ? `${c.connected}, ${load}` : says}`}
      title={state === "connected" ? `${s.engine}: ${c.connected}` : says}
    >
      <span className="sy-engine-dot" aria-hidden="true" />
      <span className="sy-truncate">{says}</span>
    </Link>
  );
}

export function Sidebar() {
  const workspaces = useWorkStore((st) => st.workspaces);
  const needsYou = useMemo(() => countWorkspaces(Object.values(workspaces)).needsYou, [workspaces]);
  return (
    // The rows inside take the focus; this only moves it between them.
    // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions
    <aside className="sy-sidebar" aria-label={s.sidebar} onKeyDown={walk}>
      <div className="sy-sidebar-top" data-tauri-drag-region>
        <SidebarToggle />
      </div>
      <div className="sy-sidebar-main">
        <button
          type="button"
          className="sy-nav-link"
          onClick={() => {
            openNewTask(null);
          }}
        >
          <Icon.Plus />
          <span>{strings.work.task.new}</span>
          <span className="sy-spacer" />
          <Kbd shortcut="mod+n" decorative />
        </button>
        <button type="button" className="sy-nav-link" aria-label={s.openPalette} onClick={openPalette}>
          <Icon.Search />
          <span>{strings.ui.common.search}</span>
          <span className="sy-spacer" />
          <Kbd shortcut="mod+k" decorative />
        </button>
        <nav className="sy-nav" aria-label={strings.nav.main}>
          <NavLink to="/" icon={<Icon.Board />} label={s.board} />
          <NavLink
            to="/inbox"
            icon={<Icon.Inbox />}
            label={s.inbox}
            count={needsYou}
            countLabel={s.waiting(needsYou)}
          />
        </nav>
        <ProjectsNav />
        <nav className="sy-nav sy-nav-more" aria-label={strings.nav.more}>
          <NavLink to="/history" icon={<Icon.History />} label={s.history} />
          <NavLink to="/usage" icon={<Icon.Chart />} label={s.usage} />
          <NavLink to="/agents" icon={<Icon.Agent />} label={s.agents} />
          <NavLink to="/settings" icon={<Icon.Settings />} label={s.settings} />
          {__SWITCHYARD_DEVTOOLS__ && <NavLink to="/dev/load" icon={<Icon.Terminal />} label={strings.nav.loadCheck} />}
        </nav>
      </div>
      <EngineStatus />
    </aside>
  );
}
