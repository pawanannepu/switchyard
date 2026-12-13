// What the window looks like, remembered on this Mac only.

import { create } from "zustand";
import { inTauri, watchFullScreen } from "../engine/host.ts";
import { IS_MAC } from "../ui/keymap.ts";

const SIDEBAR = "sy.sidebar";
const FOLDED = "sy.folded";

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function write(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Private mode or a full store: it lasts until the window closes.
  }
}

interface Layout {
  sidebar: boolean;
  /** Projects whose workspaces are folded away in the sidebar. */
  folded: readonly string[];
}

export const useLayout = create<Layout>(() => ({
  sidebar: read(SIDEBAR) !== "hidden",
  folded: (read(FOLDED) ?? "").split(",").filter(Boolean),
}));

export function toggleSidebar(): void {
  const sidebar = !useLayout.getState().sidebar;
  useLayout.setState({ sidebar });
  write(SIDEBAR, sidebar ? "shown" : "hidden");
}

export function toggleFolded(projectId: string): void {
  const { folded } = useLayout.getState();
  const next = folded.includes(projectId) ? folded.filter((id) => id !== projectId) : [...folded, projectId];
  useLayout.setState({ folded: next });
  write(FOLDED, next.join(","));
}

// The page reaches under the window's own buttons, and has to leave them room.
// They are gone while the window fills the screen.
if (inTauri && IS_MAC) {
  document.documentElement.dataset.window = "mac";
  watchFullScreen((fullScreen) => {
    if (fullScreen) delete document.documentElement.dataset.window;
    else document.documentElement.dataset.window = "mac";
  });
}
