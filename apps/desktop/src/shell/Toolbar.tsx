// The bar at the top of every screen: where you are, how things stand, and
// what you can do about it. It is the window's title bar too, so the window
// moves when you drag it.

import type { ReactNode } from "react";
import { strings } from "../strings.ts";
import { Icon, IconButton } from "../ui/index.ts";
import { toggleSidebar, useLayout } from "./layout.ts";

const s = strings.ui.shell;

export function SidebarToggle() {
  return <IconButton label={`${s.toggleSidebar} (⌃⌘S)`} icon={<Icon.Sidebar />} onClick={toggleSidebar} />;
}

export function Toolbar({
  title,
  detail,
  mark,
  children,
}: {
  title: string;
  /** One line under the title. */
  detail?: ReactNode;
  /** A sign before the title. */
  mark?: ReactNode;
  /** Actions, on the right. */
  children?: ReactNode;
}) {
  const sidebar = useLayout((l) => l.sidebar);
  return (
    <header className="sy-toolbar" data-alone={!sidebar} data-tauri-drag-region="deep">
      {!sidebar && <SidebarToggle />}
      {mark}
      <div className="sy-toolbar-title">
        <h1 title={title}>{title}</h1>
        {detail && (
          <div className="sy-toolbar-detail">
            {typeof detail === "string" ? <span className="sy-truncate">{detail}</span> : detail}
          </div>
        )}
      </div>
      <div className="sy-toolbar-actions">{children}</div>
    </header>
  );
}
