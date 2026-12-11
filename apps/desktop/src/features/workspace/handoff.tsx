// Open a workspace in your editor or a terminal (spec 0018).

import { useEffect, useState } from "react";
import type { HandoffApps, HandoffTarget } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { saveSetting } from "../../engine/settings.ts";
import { strings } from "../../strings.ts";
import { Select, toast, toastError } from "../../ui/index.ts";

const t = strings.work.handoff;

export async function openWorkspaceIn(workspaceId: string, target: HandoffTarget): Promise<void> {
  try {
    await engine.call("workspace.open", { workspace_id: workspaceId, target });
    toast(target === "editor" ? t.openEditor : t.openTerminal);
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
  return (
    <section className="sy-stack" aria-labelledby="settings-handoff">
      <h2 id="settings-handoff">{t.heading}</h2>
      <div className="sy-row" style={{ alignItems: "flex-start", gap: "var(--sy-space-4)" }}>
        <div style={{ width: 260 }}>
          <Select
            label={t.editor}
            value={apps.editor ?? ""}
            options={
              apps.editors.length
                ? apps.editors.map((a) => ({ value: a.id, label: a.name }))
                : [{ value: "", label: t.none }]
            }
            onChange={(e) => {
              save("editor.app", e.target.value);
            }}
          />
        </div>
        <div style={{ width: 260 }}>
          <Select
            label={t.terminal}
            value={apps.terminal ?? ""}
            options={
              apps.terminals.length
                ? apps.terminals.map((a) => ({ value: a.id, label: a.name }))
                : [{ value: "", label: t.none }]
            }
            onChange={(e) => {
              save("editor.terminal", e.target.value);
            }}
          />
        </div>
      </div>
    </section>
  );
}
