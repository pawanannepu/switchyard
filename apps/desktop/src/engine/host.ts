// What only the app host can do: the native folder picker, the menu bar, the
// window, the browser. In the dev bridge these are unavailable.

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { HostCommandId } from "@switchyard/protocol";

export const inTauri = "__TAURI_INTERNALS__" in window;

/** Pick a folder with the native dialog; `null` if cancelled or unavailable. */
export async function pickFolder(title: string): Promise<string | null> {
  if (!inTauri) return null;
  return invoke<string | null>("pick_folder", { title });
}

/** Tell the host which workspace is on screen (it skips notifying about it). */
export function focusWorkspace(workspaceId: string | null): void {
  if (!inTauri) return;
  void invoke("focus_workspace", { workspaceId }).catch(() => {});
}

export interface MenuItem {
  id: HostCommandId;
  /** What to call it now; `null` for its usual name. */
  title: string | null;
}

/** Tell the host which of its menu bar commands can run now. */
export function showMenu(available: readonly MenuItem[]): void {
  if (!inTauri) return;
  void invoke("menu_state", { available }).catch(() => {});
}

/** Follow whether the window fills the whole screen, where it has no buttons of its own. */
export function watchFullScreen(changed: (fullScreen: boolean) => void): void {
  if (!inTauri) return;
  const host = getCurrentWindow();
  const look = () => {
    void host
      .isFullscreen()
      .then(changed)
      .catch(() => {});
  };
  look();
  void host.onResized(look).catch(() => {});
}

/** Open a web address in the browser (the app host does it; the dev bridge uses a new tab). */
export function openExternal(url: string): void {
  if (!/^https?:\/\//i.test(url)) return;
  if (inTauri) {
    void invoke("open_external", { url }).catch(() => {});
  } else {
    window.open(url, "_blank", "noopener");
  }
}
