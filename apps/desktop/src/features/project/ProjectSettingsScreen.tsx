// One project's settings (specs 0009 to 0024): notifications, git, the
// sandbox, approvals, scripts, environment, limits, extensions, templates.
// Each feature adds a section in `sections.tsx`.

import { useEffect, useState } from "react";
import { isBoolean, isString, isStringList } from "../../engine/guards.ts";
import { useEngineStore } from "../../engine/store.ts";
import { strings } from "../../strings.ts";
import { Banner, Button, Spinner, Switch, TextArea, TextField, toast, toastError, useDraft } from "../../ui/index.ts";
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
    <TextField
      label={label}
      hint={hint}
      placeholder={placeholder}
      value={draft}
      spellCheck={false}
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
    <Switch
      label={label}
      checked={on}
      disabled={disabled}
      onChange={(next) => {
        setProjectSetting(projectId, setting, next).catch((e: unknown) => {
          toastError(label, e);
        });
      }}
    />
  );
}

function SandboxSection({ projectId }: { projectId: string }) {
  const available = useEngineStore((s) => s.info?.sandbox?.available ?? false);
  const writable = useProjectSetting(projectId, "sandbox.writable", isStringList);
  const [draft, setDraft] = useDraft(writable, (paths) => (paths ?? []).join("\n"));
  return (
    <section className="sy-stack" aria-labelledby="ps-sandbox">
      <h2 id="ps-sandbox">{t.sandbox}</h2>
      <p className="sy-muted">{t.sandboxIntro}</p>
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
    </section>
  );
}

export function ProjectSettingsScreen({ projectId }: { projectId: string }) {
  const project = useWorkStore((s) => s.projects[projectId]);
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
  if (!project) return <Spinner />;
  return (
    <div className="sy-screen">
      <header className="sy-screen-header">
        <h1>{t.title(project.name)}</h1>
        <span className="sy-faint sy-mono">{project.repo_path}</span>
      </header>
      <div className="sy-screen-body">
        {!loaded ? (
          <Spinner />
        ) : (
          <div className="sy-content sy-stack" style={{ gap: "var(--sy-space-7)" }}>
            <section className="sy-stack" aria-labelledby="ps-general">
              <h2 id="ps-general">{t.general}</h2>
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
            </section>
            <SandboxSection projectId={projectId} />
            {projectSections.map((Section, i) => (
              <Section key={i} projectId={projectId} />
            ))}
            <div>
              <Button onClick={() => void loadProjectSettings(projectId)}>{strings.work.diff.refresh}</Button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
