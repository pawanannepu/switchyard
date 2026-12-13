// Project settings sections added by later features (approvals, scripts,
// environment, limits, extensions, templates).

import type { ComponentType } from "react";
import { isNumber, isString } from "../../engine/guards.ts";
import { strings } from "../../strings.ts";
import { Banner, SelectControl, SettingRow, SettingsGroup, toastError } from "../../ui/index.ts";
import { LimitField } from "../settings/LimitSettings.tsx";
import { SwitchSetting } from "./ProjectSettingsScreen.tsx";
import { EnvSection } from "./EnvSection.tsx";
import { ExtensionsSection } from "./ExtensionsSection.tsx";
import { ScriptsSection } from "./ScriptsSection.tsx";
import { TemplatesSection } from "./TemplatesSection.tsx";
import { setProjectSetting, useProjectSetting } from "./settings.ts";

function ApprovalsSection({ projectId }: { projectId: string }) {
  const t = strings.approvals;
  const mode = useProjectSetting(projectId, "approvals.default_mode", isString) ?? "default";
  const route = useProjectSetting(projectId, "approvals.route", isString) ?? "inbox";
  const save = (key: string, value: string) => {
    setProjectSetting(projectId, key, value).catch((e: unknown) => {
      toastError(t.title, e);
    });
  };
  return (
    <SettingsGroup id="ps-approvals" title={t.settings}>
      <SettingRow label={t.defaultMode} hint={t.defaultModeHint}>
        {(id) => (
          <SelectControl
            id={id}
            style={{ width: 260 }}
            value={mode}
            options={(Object.keys(t.modes) as (keyof typeof t.modes)[]).map((m) => ({ value: m, label: t.modes[m] }))}
            onChange={(e) => {
              save("approvals.default_mode", e.target.value);
            }}
          />
        )}
      </SettingRow>
      {mode === "bypassPermissions" && <Banner tone="warning">{t.bypassWarning}</Banner>}
      <SettingRow label={t.route}>
        {(id) => (
          <SelectControl
            id={id}
            style={{ width: 260 }}
            value={route}
            options={(Object.keys(t.routes) as (keyof typeof t.routes)[]).map((r) => ({
              value: r,
              label: t.routes[r],
            }))}
            onChange={(e) => {
              save("approvals.route", e.target.value);
            }}
          />
        )}
      </SettingRow>
    </SettingsGroup>
  );
}

function AgentControlSection({ projectId }: { projectId: string }) {
  const t = strings.work.agentControl;
  return (
    <SettingsGroup id="ps-agentctl" title={t.heading} intro={t.intro}>
      <SwitchSetting projectId={projectId} setting="agent.workspace_control" label={t.toggle} defaultOn={false} />
    </SettingsGroup>
  );
}

function LimitsSection({ projectId }: { projectId: string }) {
  const t = strings.work.limits;
  const value = useProjectSetting(projectId, "limits.running", isNumber);
  return (
    <SettingsGroup id="ps-limits" title={t.heading}>
      <LimitField
        label={t.project}
        hint={t.projectHint}
        value={value}
        onSave={(v) => setProjectSetting(projectId, "limits.running", v)}
      />
    </SettingsGroup>
  );
}

/** Every section, with what the index beside them says. */
export const projectSections: { id: string; title: string; Section: ComponentType<{ projectId: string }> }[] = [
  { id: "ps-approvals", title: strings.approvals.settings, Section: ApprovalsSection },
  { id: "ps-templates", title: strings.work.templates.title, Section: TemplatesSection },
  { id: "ps-scripts", title: strings.work.scripts.title, Section: ScriptsSection },
  { id: "ps-env", title: strings.work.env.title, Section: EnvSection },
  { id: "ps-ext", title: strings.work.extensions.title, Section: ExtensionsSection },
  { id: "ps-agentctl", title: strings.work.agentControl.heading, Section: AgentControlSection },
  { id: "ps-limits", title: strings.work.limits.heading, Section: LimitsSection },
];
