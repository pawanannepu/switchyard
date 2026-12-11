// Global settings mirrored from the engine (`setting.get`, `setting.set`,
// `setting.changed`). Components read one key with `useSetting`.

import { create } from "zustand";
import { engine } from "./client.ts";
import { receiveTheme, THEME_SETTING } from "../ui/theme.ts";
import { log } from "../log.ts";
import { narrowSetting, type Guard } from "./guards.ts";

interface SettingsState {
  values: Record<string, unknown>;
}

export const useSettingsStore = create<SettingsState>(() => ({ values: {} }));

function receive(key: string, value: unknown): void {
  useSettingsStore.setState((s) => ({ values: { ...s.values, [key]: value } }));
  if (key === THEME_SETTING) receiveTheme(value);
}

engine.on("setting.changed", (p) => {
  receive(p.key, p.value);
});

/** Fetch these keys from the engine (on connect, and when a screen opens). */
export async function loadSettings(keys: readonly string[]): Promise<void> {
  await Promise.all(
    keys.map(async (key) => {
      try {
        const r = await engine.call("setting.get", { key });
        receive(r.key, r.value);
      } catch (error) {
        log.warn(`setting.get ${key} failed`, error);
      }
    }),
  );
}

/** Write a setting; the engine journals it and broadcasts `setting.changed`. */
export async function saveSetting(key: string, value: unknown): Promise<void> {
  receive(key, value);
  await engine.call("setting.set", { key, value: value as never });
}

/** One setting's value (undefined until loaded, null when unset or not a `T`). */
export function useSetting<T>(key: string, is: Guard<T>): T | null | undefined {
  return useSettingsStore((s) => narrowSetting(s.values[key], is));
}
