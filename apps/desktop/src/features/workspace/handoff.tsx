// Open a workspace in your editor or a terminal (spec 0018).

import { useEffect, useState } from "react";
import type { HandoffApps, HandoffTarget } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { saveSetting } from "../../engine/settings.ts";
import { strings } from "../../strings.ts";
import { SelectControl, SettingRow, SettingsGroup, toastError } from "../../ui/index.ts";

const t = strings.work.handoff;

export async function openWorkspaceIn(workspaceId: string, target: HandoffTarget): Promise<void> {
  try {
    // The other app comes to the front, which says it all.
    await engine.call("workspace.open", { workspace_id: workspaceId, target });
  } catch (e) {
    toastError(target === "editor" ? t.openEditor : t.openTerminal, e);
  }
}

export function HandoffSettings() {
  const [apps, setApps] = useState<HandoffApps | null>(null);
  useEffect(() => {
    engine
      .call("handoff.apps", {})
      .then(setApps)
      .catch(() => {});
  }, []);
  if (!apps) return null;
  const save = (key: string, value: string) => {
    saveSetting(key, value)
      .then(() => engine.call("handoff.apps", {}))
      .then(setApps)
      .catch((e: unknown) => {
        toastError(t.heading, e);
      });
  };
  const choice = (label: string, setting: string, chosen: string | null | undefined, list: HandoffApps["editors"]) => (
    <SettingRow label={label}>
      {(id) => (
        <SelectControl
          id={id}
          style={{ width: 220 }}
          value={chosen ?? ""}
          disabled={list.length === 0}
          options={list.length > 0 ? list.map((a) => ({ value: a.id, label: a.name })) : [{ value: "", label: t.none }]}
          onChange={(e) => {
            save(setting, e.target.value);
          }}
        />
      )}
    </SettingRow>
  );
  return (
    <SettingsGroup id="settings-handoff" title={t.heading}>
      {choice(t.editor, "editor.app", apps.editor, apps.editors)}
      {choice(t.terminal, "editor.terminal", apps.terminal, apps.terminals)}
    </SettingsGroup>
  );
}
