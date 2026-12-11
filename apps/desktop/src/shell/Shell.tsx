// The app shell (spec 0006, AC-9): sidebar, main area and status bar, plus
// the hosts every screen relies on (confirmations, toasts, the palette).

import { Link, Outlet, useNavigate } from "@tanstack/react-router";
import { useEffect } from "react";
import { engine } from "../engine/client.ts";
import { useEngineStore } from "../engine/store.ts";
import { loadSettings } from "../engine/settings.ts";
import { DiagnosticsRoot } from "../features/diagnostics/ExportDialog.tsx";
import { strings } from "../strings.ts";
import { CommandHost, ConfirmHost, Icon, IconButton, Toasts, openPalette, useCommands } from "../ui/index.ts";
import { THEME_SETTING } from "../ui/theme.ts";
import { useTemplates } from "../features/templates/store.ts";
import { useWorkStore } from "../features/work/store.ts";
import { UpdateBanner } from "../features/settings/updates.tsx";
import { NavLink } from "./NavLink.tsx";
import { shellSlots } from "./slots.tsx";

const s = strings.ui.shell;

function ConnectionIndicator() {
  const connection = useEngineStore((st) => st.connection);
  const state = connection?.state ?? "connecting";
  const c = strings.connection;
  const label =
    state === "connected"
      ? c.connected
      : state === "stopped"
        ? c.stopped
        : state === "failed"
          ? c.failed
          : state === "incompatible"
            ? c.incompatible
            : c.connecting;
  return (
    <Link to="/settings" className="sy-conn" data-state={state} style={{ color: "inherit", textDecoration: "none" }}>
      <span className="sy-conn-dot" aria-hidden="true" />
      <span>
        {s.engine}: {label}
      </span>
    </Link>
  );
}

export function Shell() {
  const navigate = useNavigate();
  const connected = useEngineStore((st) => st.connection?.state === "connected");
  // Re-register project commands when the project list changes.
  useWorkStore((st) => st.projectOrder.join(","));
  useTemplates((st) => st.all.map((x) => x.id + x.name).join(","));

  useEffect(() => {
    if (connected) void loadSettings([THEME_SETTING, ...shellSlots.settingKeys]);
  }, [connected]);

  // A notification asked to open a workspace (spec 0009, AC-4).
  useEffect(
    () =>
      engine.on("host.navigate", ({ workspace_id }) => {
        void navigate({ to: "/workspace/$workspaceId", params: { workspaceId: workspace_id } });
      }),
    [navigate],
  );

  useCommands([
    { id: "nav.home", title: s.board, group: "navigation", shortcut: "g b", run: () => void navigate({ to: "/" }) },
    {
      id: "nav.settings",
      title: s.settings,
      group: "navigation",
      shortcut: "mod+,",
      run: () => void navigate({ to: "/settings" }),
    },
    ...shellSlots.commands(navigate),
  ]);

  return (
    <div className="sy-shell">
      <aside className="sy-sidebar" aria-label={s.sidebar}>
        <div className="sy-sidebar-head">
          <span className="sy-brand">{strings.app.name}</span>
          <span className="sy-spacer" />
          <IconButton label={s.openPalette} icon={<Icon.Search />} onClick={openPalette} />
        </div>
        <nav className="sy-nav" aria-label={strings.nav.main}>
          <NavLink to="/" icon={<Icon.Board />} label={s.board} />
          {shellSlots.navItems()}
          <NavLink to="/settings" icon={<Icon.Settings />} label={s.settings} />
          {__SWITCHYARD_DEVTOOLS__ && <NavLink to="/dev/load" icon={<Icon.Terminal />} label={strings.nav.loadCheck} />}
        </nav>
        {shellSlots.sidebar()}
      </aside>
      <main className="sy-main" id="main">
        <UpdateBanner />
        <Outlet />
      </main>
      <footer className="sy-statusbar" aria-label={s.statusBar}>
        <ConnectionIndicator />
        {shellSlots.statusBar()}
        <span className="sy-spacer" />
        <button type="button" className="sy-button" data-variant="ghost" data-size="sm" onClick={openPalette}>
          {s.commandPalette} <span className="sy-faint">⌘K</span>
        </button>
      </footer>
      {shellSlots.dialogs()}
      <ConfirmHost />
      <CommandHost />
      <Toasts />
      <DiagnosticsRoot />
    </div>
  );
}
