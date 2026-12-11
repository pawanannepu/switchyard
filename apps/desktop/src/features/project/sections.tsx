// Project settings sections added by later features (approvals, scripts,
// environment, limits, extensions, templates).

import type { ComponentType } from "react";
import { isNumber, isString } from "../../engine/guards.ts";
import { strings } from "../../strings.ts";
import { Banner, Select, toastError } from "../../ui/index.ts";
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
    <section className="sy-stack" aria-labelledby="ps-approvals">
      <h2 id="ps-approvals">{t.title}</h2>
      <Select
        label={t.defaultMode}
        hint={t.defaultModeHint}
        value={mode}
        options={(Object.keys(t.modes) as (keyof typeof t.modes)[]).map((m) => ({ value: m, label: t.modes[m] }))}
        onChange={(e) => {
          save("approvals.default_mode", e.target.value);
        }}
      />
      {mode === "bypassPermissions" && <Banner tone="warning">{t.bypassWarning}</Banner>}
      <Select
        label={t.route}
        value={route}
        options={(Object.keys(t.routes) as (keyof typeof t.routes)[]).map((r) => ({ value: r, label: t.routes[r] }))}
        onChange={(e) => {
          save("approvals.route", e.target.value);
        }}
      />
    </section>
  );
}

function AgentControlSection({ projectId }: { projectId: string }) {
  const t = strings.work.agentControl;
  return (
    <section className="sy-stack" aria-labelledby="ps-agentctl">
      <h2 id="ps-agentctl">{t.heading}</h2>
      <p className="sy-muted">{t.intro}</p>
      <SwitchSetting projectId={projectId} setting="agent.workspace_control" label={t.toggle} defaultOn={false} />
    </section>
  );
}

function LimitsSection({ projectId }: { projectId: string }) {
  const t = strings.work.limits;
  const value = useProjectSetting(projectId, "limits.running", isNumber);
  return (
    <section className="sy-stack" aria-labelledby="ps-limits">
      <h2 id="ps-limits">{t.heading}</h2>
      <LimitField
        label={t.project}
        hint={t.projectHint}
        value={value}
        onSave={(v) => setProjectSetting(projectId, "limits.running", v)}
      />
    </section>
  );
}

export const projectSections: ComponentType<{ projectId: string }>[] = [
  TemplatesSection,
  ApprovalsSection,
  ScriptsSection,
  EnvSection,
  ExtensionsSection,
  AgentControlSection,
  LimitsSection,
];
