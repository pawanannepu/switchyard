// Host only features: the native folder picker (and, in the app, later
// notifications and updates). In the dev bridge these are unavailable.

import { invoke } from "@tauri-apps/api/core";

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

/** Open an https link in the browser (the app host does it; the dev bridge uses a new tab). */
export function openExternal(url: string): void {
  if (!url.startsWith("https://")) return;
  if (inTauri) {
    void invoke("open_external", { url }).catch(() => {});
  } else {
    window.open(url, "_blank", "noopener");
  }
}
