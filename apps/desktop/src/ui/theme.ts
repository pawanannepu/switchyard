// The theme (spec 0006, AC-2): `ui.theme` in the engine's settings, mirrored
// to localStorage so the first paint is already right.

import { create } from "zustand";

export type ThemePreference = "system" | "light" | "dark";
const STORAGE_KEY = "sy.theme";
export const THEME_SETTING = "ui.theme";

function isPreference(value: unknown): value is ThemePreference {
  return value === "system" || value === "light" || value === "dark";
}

function systemDark(): boolean {
  return typeof window !== "undefined" && window.matchMedia("(prefers-color-scheme: dark)").matches;
}

function apply(pref: ThemePreference): void {
  const dark = pref === "dark" || (pref === "system" && systemDark());
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

function stored(): ThemePreference {
  try {
    const value = localStorage.getItem(STORAGE_KEY);
    return isPreference(value) ? value : "system";
  } catch {
    return "system";
  }
}

export const useThemeStore = create<{ preference: ThemePreference }>(() => ({ preference: stored() }));

/** Apply the stored theme before React renders, and follow system changes. */
export function bootTheme(): void {
  apply(useThemeStore.getState().preference);
  window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
    apply(useThemeStore.getState().preference);
  });
}

/** Take a theme value from the engine (`setting.get` or `setting.changed`). */
export function receiveTheme(value: unknown): void {
  const pref = isPreference(value) ? value : "system";
  useThemeStore.setState({ preference: pref });
  try {
    localStorage.setItem(STORAGE_KEY, pref);
  } catch {
    // Private mode or a full store: the engine setting still holds it.
  }
  apply(pref);
}
