// Project settings mirrored from the engine (spec 0009, AC-6).

import { create } from "zustand";
import { engine } from "../../engine/client.ts";
import { narrowSetting, type Guard } from "../../engine/guards.ts";

interface ProjectSettingsState {
  byProject: Record<string, Record<string, unknown>>;
}

export const useProjectSettings = create<ProjectSettingsState>(() => ({ byProject: {} }));

export async function loadProjectSettings(projectId: string): Promise<Record<string, unknown>> {
  const r = await engine.call("project.settings", { project_id: projectId });
  useProjectSettings.setState((s) => ({ byProject: { ...s.byProject, [projectId]: r.values } }));
  return r.values;
}

export async function setProjectSetting(projectId: string, key: string, value: unknown): Promise<void> {
  const r = await engine.call("project.setting_set", { project_id: projectId, key, value: value as never });
  useProjectSettings.setState((s) => ({ byProject: { ...s.byProject, [projectId]: r.values } }));
}

/** One project setting (undefined until loaded or unset, null when not a `T`). */
export function useProjectSetting<T>(projectId: string | undefined, key: string, is: Guard<T>): T | null | undefined {
  return useProjectSettings((s) => (projectId ? narrowSetting(s.byProject[projectId]?.[key], is) : undefined));
}
