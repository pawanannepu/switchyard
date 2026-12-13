// One project's settings (specs 0009 to 0024): notifications, git, the
// sandbox, approvals, scripts, environment, limits, extensions, templates.
// Each feature adds a section in `sections.tsx`.

import { useEffect, useState } from "react";
import { isBoolean, isString, isStringList } from "../../engine/guards.ts";
import { useEngineStore } from "../../engine/store.ts";
import { EngineDown } from "../../shell/EngineDown.tsx";
import { Toolbar } from "../../shell/Toolbar.tsx";
import { strings } from "../../strings.ts";
import {
  Banner,
  EmptyState,
  Icon,
  SettingRow,
  SettingsGroup,
  SettingsPage,
  Spinner,
  Switch,
  TextArea,
  toast,
  toastError,
  useDraft,
} from "../../ui/index.ts";
import { useWorkStore } from "../work/store.ts";
import { projectSections } from "./sections.tsx";
import { loadProjectSettings, setProjectSetting, useProjectSetting } from "./settings.ts";

const t = strings.work.projectSettings;

/** A text setting saved on blur. */
export function TextSetting({
  projectId,
  setting,
  label,
  hint,
  placeholder,
}: {
  projectId: string;
  setting: string;
  label: string;
  hint?: string;
  placeholder?: string;
}) {
  const value = useProjectSetting(projectId, setting, isString);
  const [draft, setDraft] = useDraft(value, (v) => v ?? "");
  return (
    <SettingRow label={label} hint={hint}>
      {(id) => (
        <input
          id={id}
          className="sy-input sy-mono"
          style={{ width: 200 }}
          placeholder={placeholder}
          value={draft}
          spellCheck={false}
          autoComplete="off"
          onChange={(e) => {
            setDraft(e.target.value);
          }}
          onBlur={() => {
            if (draft === (value ?? "")) return;
            setProjectSetting(projectId, setting, draft.trim() ? draft.trim() : null)
              .then(() => {
                toast(t.saved);
              })
              .catch((e: unknown) => {
                toastError(label, e);
              });
          }}
        />
      )}
    </SettingRow>
  );
}

/** A boolean setting (default on unless `defaultOn` is false). */
export function SwitchSetting({
  projectId,
  setting,
  label,
  defaultOn = true,
  disabled = false,
}: {
  projectId: string;
  setting: string;
  label: string;
  defaultOn?: boolean;
  disabled?: boolean;
}) {
  const value = useProjectSetting(projectId, setting, isBoolean);
  const on = value === null || value === undefined ? defaultOn : value;
  return (
    <SettingRow label={label}>
      {(id) => (
        <Switch
          id={id}
          label={label}
          showLabel={false}
          checked={on}
          disabled={disabled}
          onChange={(next) => {
            setProjectSetting(projectId, setting, next).catch((e: unknown) => {
              toastError(label, e);
            });
          }}
        />
      )}
    </SettingRow>
  );
}

function SandboxSection({ projectId }: { projectId: string }) {
  const available = useEngineStore((s) => s.info?.sandbox?.available ?? false);
  const writable = useProjectSetting(projectId, "sandbox.writable", isStringList);
  const [draft, setDraft] = useDraft(writable, (paths) => (paths ?? []).join("\n"));
  return (
    <SettingsGroup id="ps-sandbox" title={t.sandbox} intro={t.sandboxIntro}>
      {!available && <Banner tone="warning">{t.sandboxUnavailable}</Banner>}
      <SwitchSetting projectId={projectId} setting="sandbox.enabled" label={t.sandboxOn} disabled={!available} />
      <TextArea
        label={t.writable}
        hint={t.writableHint}
        rows={3}
        value={draft}
        spellCheck={false}
        onChange={(e) => {
          setDraft(e.target.value);
        }}
        onBlur={() => {
          const paths = draft
            .split("\n")
            .map((l) => l.trim())
            .filter((l) => l.startsWith("/"));
          setProjectSetting(projectId, "sandbox.writable", paths.length ? paths : null).catch((e: unknown) => {
            toastError(t.writable, e);
          });
        }}
      />
    </SettingsGroup>
  );
}

export function ProjectSettingsScreen({ projectId }: { projectId: string }) {
  const project = useWorkStore((s) => s.projects[projectId]);
  const known = useWorkStore((s) => s.loaded);
  const [loaded, setLoaded] = useState(false);
  useEffect(() => {
    loadProjectSettings(projectId)
      .then(() => {
        setLoaded(true);
      })
      .catch((e: unknown) => {
        toastError(t.open, e);
      });
  }, [projectId]);
  if (!project) {
    return (
      <div className="sy-screen">
        <Toolbar title={t.open} />
        {known ? <EmptyState icon={<Icon.Folder size={28} />} title={t.gone} /> : <EngineDown />}
      </div>
    );
  }
  return (
    <div className="sy-screen">
      <Toolbar
        title={t.title(project.name)}
        detail={<span className="sy-truncate sy-selectable">{project.repo_path}</span>}
      />
      {!loaded ? (
        <EmptyState icon={<Spinner />} title={strings.ui.common.loading} />
      ) : (
        <SettingsPage
          label={strings.ui.shell.settingsIndex}
          index={[
            ["ps-general", t.general],
            ["ps-sandbox", t.sandbox],
            ...projectSections.map(({ id, title }) => [id, title] as const),
          ]}
        >
          <SettingsGroup id="ps-general" title={t.general}>
            <TextSetting
              projectId={projectId}
              setting="git.branch_prefix"
              label={t.branchPrefix}
              hint={t.branchPrefixHint}
              placeholder="switchyard/"
            />
            <SwitchSetting
              projectId={projectId}
              setting="notifications.muted"
              label={strings.work.notifications.mute}
              defaultOn={false}
            />
          </SettingsGroup>
          <SandboxSection projectId={projectId} />
          {projectSections.map(({ id, Section }) => (
            <Section key={id} projectId={projectId} />
          ))}
        </SettingsPage>
      )}
    </div>
  );
}
