// A project's setup and run scripts (spec 0012, AC-6).

import { useEffect, useState } from "react";
import type { ScriptsResult } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { isString, isStringList, type Guard } from "../../engine/guards.ts";
import { strings } from "../../strings.ts";
import { Button, Icon, IconButton, TextArea, TextField, toast, toastError, useDraft } from "../../ui/index.ts";
import { setProjectSetting, useProjectSetting } from "./settings.ts";

const t = strings.work.scripts;

interface Row {
  key: string;
  name: string;
  command: string;
}

let nextKey = 1;

interface RunScript {
  name: string;
  command: string;
}

const isSetup: Guard<string | string[]> = (v) => isString(v) || isStringList(v);
const isRunScript: Guard<RunScript> = (v): v is RunScript =>
  typeof v === "object" && v !== null && "name" in v && isString(v.name) && "command" in v && isString(v.command);
const isRunScripts: Guard<RunScript[]> = (v) => Array.isArray(v) && v.every(isRunScript);

export function ScriptsSection({ projectId }: { projectId: string }) {
  const setup = useProjectSetting(projectId, "scripts.setup", isSetup);
  const run = useProjectSetting(projectId, "scripts.run", isRunScripts);
  const [setupText, setSetupText] = useDraft(setup, (s) => (Array.isArray(s) ? s.join("\n") : (s ?? "")));
  const [rows, setRows] = useDraft(run, (scripts): Row[] =>
    (scripts ?? []).map((r, i) => ({ key: `saved-${String(i)}`, name: r.name, command: r.command })),
  );
  const [repo, setRepo] = useState<ScriptsResult | null>(null);

  useEffect(() => {
    engine
      .call("project.scripts", { project_id: projectId })
      .then(setRepo)
      .catch(() => {
        setRepo(null);
      });
  }, [projectId, setup, run]);

  const save = async () => {
    const commands = setupText
      .split("\n")
      .map((l) => l.trim())
      .filter(Boolean);
    const scripts = rows
      .map((r) => ({ name: r.name.trim(), command: r.command.trim() }))
      .filter((r) => r.name && r.command);
    try {
      await setProjectSetting(projectId, "scripts.setup", commands.length ? commands : null);
      await setProjectSetting(projectId, "scripts.run", scripts.length ? scripts : null);
      toast(t.saved, "success");
    } catch (e) {
      toastError(t.save, e);
    }
  };

  const repoScripts = repo ? [...repo.setup, ...repo.run].filter((s) => s.source === "repo") : [];

  return (
    <section className="sy-stack" aria-labelledby="ps-scripts">
      <h2 id="ps-scripts">{t.title}</h2>
      <p className="sy-muted">{t.intro}</p>
      <TextArea
        label={t.setup}
        hint={t.setupHint}
        rows={3}
        spellCheck={false}
        className="sy-mono"
        placeholder="pnpm install"
        value={setupText}
        onChange={(e) => {
          setSetupText(e.target.value);
        }}
      />
      <div className="sy-stack" style={{ gap: "var(--sy-space-2)" }}>
        <span className="sy-field-label">{t.run}</span>
        <span className="sy-field-hint">{t.runHint}</span>
        {rows.map((row, i) => (
          <div key={row.key} className="sy-row" style={{ alignItems: "flex-end" }}>
            <div style={{ width: 160 }}>
              <TextField
                label={`${t.name} ${String(i + 1)}`}
                hideLabel
                placeholder={t.name}
                value={row.name}
                onChange={(e) => {
                  const name = e.target.value;
                  setRows((r) => r.map((x) => (x.key === row.key ? { ...x, name } : x)));
                }}
              />
            </div>
            <div style={{ flex: 1 }}>
              <TextField
                label={`${t.command} ${String(i + 1)}`}
                hideLabel
                placeholder="pnpm dev"
                className="sy-mono"
                spellCheck={false}
                value={row.command}
                onChange={(e) => {
                  const command = e.target.value;
                  setRows((r) => r.map((x) => (x.key === row.key ? { ...x, command } : x)));
                }}
              />
            </div>
            <IconButton
              label={t.removeScript(row.name || String(i + 1))}
              icon={<Icon.Close />}
              onClick={() => {
                setRows((r) => r.filter((x) => x.key !== row.key));
              }}
            />
          </div>
        ))}
        <div className="sy-row">
          <Button
            size="sm"
            icon={<Icon.Plus />}
            onClick={() => {
              const key = `new-${String(nextKey++)}`;
              setRows((r) => [...r, { key, name: "", command: "" }]);
            }}
          >
            {t.addScript}
          </Button>
        </div>
      </div>
      {repoScripts.length > 0 && (
        <div className="sy-stack" style={{ gap: "var(--sy-space-1)" }}>
          <p className="sy-muted">{t.repoNote}</p>
          {repoScripts.map((s) => (
            <span key={`${s.name}-${s.command}`} className="sy-faint">
              <strong>{s.name}</strong> <code>{s.command}</code> · {t.fromRepo}
            </span>
          ))}
        </div>
      )}
      <div>
        <Button variant="primary" onClick={() => void save()}>
          {t.save}
        </Button>
      </div>
    </section>
  );
}
