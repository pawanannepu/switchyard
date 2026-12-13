// The app shell (spec 0006, AC-9; spec 0033): the sidebar, the screen, and
// the hosts every screen relies on (confirmations, menus, toasts, the palette).

import { Outlet, useNavigate } from "@tanstack/react-router";
import { useEffect } from "react";
import { engine } from "../engine/client.ts";
import { loadSettings } from "../engine/settings.ts";
import { useEngineStore } from "../engine/store.ts";
import { DiagnosticsRoot } from "../features/diagnostics/ExportDialog.tsx";
import { UpdateBanner } from "../features/settings/updates.tsx";
import { useTemplates } from "../features/templates/store.ts";
import { useWorkStore } from "../features/work/store.ts";
import { strings } from "../strings.ts";
import { CommandHost, ConfirmHost, Icon, MenuHost, SplitPane, Toasts, useCommands } from "../ui/index.ts";
import { THEME_SETTING } from "../ui/theme.ts";
import { EngineBanner } from "./EngineDown.tsx";
import { Sidebar } from "./Sidebar.tsx";
import { toggleSidebar, useLayout } from "./layout.ts";
import { connectMenuBar } from "./menuBar.ts";
import { shellSlots } from "./slots.tsx";

const s = strings.ui.shell;

export function Shell() {
  const navigate = useNavigate();
  const connected = useEngineStore((st) => st.connection?.state === "connected");
  const sidebar = useLayout((l) => l.sidebar);
  const loaded = useWorkStore((st) => st.loaded);
  // Register the commands again when what they name changes.
  useWorkStore((st) => st.projectOrder.map((id) => id + (st.projects[id]?.name ?? "")).join(","));
  useWorkStore((st) => st.agents.map((a) => a.id + a.display_name).join(","));
  useWorkStore((st) =>
    Object.values(st.workspaces)
      .map((w) => `${w.id}${w.state}${w.title}`)
      .join(","),
  );
  useTemplates((st) => st.all.map((x) => x.id + x.name).join(","));

  useEffect(() => {
    if (connected) void loadSettings([THEME_SETTING, ...shellSlots.settingKeys]);
  }, [connected]);

  useEffect(connectMenuBar, []);

  // A notification asked to open a workspace (spec 0009, AC-4).
  useEffect(
    () =>
      engine.on("host.navigate", ({ workspace_id }) => {
        void navigate({ to: "/workspace/$workspaceId", params: { workspaceId: workspace_id } });
      }),
    [navigate],
  );

  useCommands([
    {
      id: "nav.home",
      icon: <Icon.Board />,
      title: s.board,
      group: "navigation",
      shortcut: "g b",
      run: () => void navigate({ to: "/" }),
    },
    {
      id: "nav.settings",
      icon: <Icon.Settings />,
      title: s.settings,
      group: "navigation",
      shortcut: "mod+,",
      whileTyping: true,
      run: () => void navigate({ to: "/settings" }),
    },
    {
      id: "view.sidebar",
      icon: <Icon.Sidebar />,
      title: s.toggleSidebar,
      menuTitle: sidebar ? strings.ui.menuBar.hideSidebar : strings.ui.menuBar.showSidebar,
      group: "view",
      shortcut: "ctrl+mod+s",
      whileTyping: true,
      run: toggleSidebar,
    },
    {
      id: "view.focus-sidebar",
      icon: <Icon.Sidebar />,
      title: s.focusSidebar,
      group: "view",
      shortcut: "mod+0",
      whileTyping: true,
      run: () => {
        if (!useLayout.getState().sidebar) toggleSidebar();
        // The sidebar may only just be on its way.
        requestAnimationFrame(() => {
          const rows = document.querySelector(".sy-sidebar");
          const row = rows?.querySelector<HTMLElement>('[data-status="active"]') ?? rows?.querySelector("a");
          row?.focus();
        });
      },
    },
    ...shellSlots.commands(navigate),
  ]);

  return (
    <div className="sy-shell">
      <a className="sy-skip" href="#main">
        {s.skip}
      </a>
      <SplitPane
        name="sidebar"
        label={s.sidebarWidth}
        initial={248}
        min={200}
        max={380}
        collapsed={!sidebar}
        start={<Sidebar />}
        end={
          <main className="sy-main" id="main" tabIndex={-1}>
            <UpdateBanner />
            {loaded && <EngineBanner />}
            <Outlet />
          </main>
        }
      />
      {shellSlots.dialogs()}
      <MenuHost />
      <ConfirmHost />
      <CommandHost />
      <Toasts />
      <DiagnosticsRoot />
    </div>
  );
}
