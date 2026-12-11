// A project's environment variables and secrets (spec 0013, AC-6). Secret
// values are typed into a password field and never come back from the engine.

import { useEffect, useState } from "react";
import type { EnvTargets, EnvVarInfo } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { strings } from "../../strings.ts";
import { Button, Checkbox, Icon, IconButton, Select, TextField, confirm, toast, toastError } from "../../ui/index.ts";

const t = strings.work.env;

interface Draft {
  name: string;
  value: string;
  secret: boolean;
  targets: EnvTargets;
  editing: boolean;
}

const EMPTY: Draft = { name: "", value: "", secret: false, targets: "all", editing: false };

export function EnvSection({ projectId }: { projectId: string }) {
  const [vars, setVars] = useState<EnvVarInfo[]>([]);
  const [draft, setDraft] = useState<Draft | null>(null);

  useEffect(() => {
    engine
      .call("env.list", { project_id: projectId })
      .then((r) => {
        setVars(r.vars);
      })
      .catch((e: unknown) => {
        toastError(t.title, e);
      });
  }, [projectId]);

  const save = async () => {
    if (!draft) return;
    try {
      const keepSecret = draft.secret && draft.editing && draft.value === "";
      const r = await engine.call("env.set", {
        project_id: projectId,
        name: draft.name.trim(),
        secret: draft.secret,
        targets: draft.targets,
        ...(keepSecret ? {} : { value: draft.value }),
      });
      setVars(r.vars);
      toast(t.saved(draft.name.trim()), "success");
      setDraft(null);
    } catch (e) {
      toastError(t.save, e);
    }
  };

  const remove = async (name: string) => {
    const ok = await confirm({
      title: t.removeTitle(name),
      body: t.removeBody,
      confirmLabel: strings.ui.common.delete,
      danger: true,
    });
    if (!ok) return;
    try {
      const r = await engine.call("env.delete", { project_id: projectId, name });
      setVars(r.vars);
      toast(t.removed(name));
    } catch (e) {
      toastError(t.remove(name), e);
    }
  };

  const targetOptions = (Object.keys(t.targetNames) as EnvTargets[]).map((k) => ({
    value: k,
    label: t.targetNames[k],
  }));

  return (
    <section className="sy-stack" aria-labelledby="ps-env">
      <h2 id="ps-env">{t.title}</h2>
      <p className="sy-muted">{t.intro}</p>
      {vars.length === 0 ? (
        <p className="sy-faint">{t.none}</p>
      ) : (
        <table className="sy-table">
          <thead>
            <tr>
              <th scope="col">{t.name}</th>
              <th scope="col">{t.value}</th>
              <th scope="col">{t.targets}</th>
              <th scope="col">
                <span className="sy-visually-hidden">{strings.ui.common.more}</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {vars.map((v) => (
              <tr key={v.name}>
                <td className="sy-mono">{v.name}</td>
                <td className="sy-mono">
                  {v.secret ? (
                    <span className="sy-row">
                      <span aria-label={t.secret}>{t.masked}</span>
                      <span className="sy-status">
                        <Icon.Key size={12} />
                        {t.secret}
                      </span>
                    </span>
                  ) : (
                    <span className="sy-truncate" style={{ display: "inline-block", maxWidth: 260 }}>
                      {v.value}
                    </span>
                  )}
                </td>
                <td>{t.targetNames[v.targets]}</td>
                <td className="sy-num">
                  <IconButton
                    label={t.edit(v.name)}
                    icon={<Icon.Editor />}
                    size="sm"
                    onClick={() => {
                      setDraft({
                        name: v.name,
                        value: v.secret ? "" : (v.value ?? ""),
                        secret: v.secret,
                        targets: v.targets,
                        editing: true,
                      });
                    }}
                  />
                  <IconButton
                    label={t.remove(v.name)}
                    icon={<Icon.Trash />}
                    size="sm"
                    onClick={() => void remove(v.name)}
                  />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {draft ? (
        <form
          className="sy-card sy-stack"
          style={{ padding: "var(--sy-space-4)" }}
          onSubmit={(e) => {
            e.preventDefault();
            void save();
          }}
        >
          <div className="sy-row" style={{ alignItems: "flex-start" }}>
            <div style={{ flex: 1 }}>
              <TextField
                label={t.name}
                hint={t.nameHint}
                value={draft.name}
                readOnly={draft.editing}
                className="sy-mono"
                spellCheck={false}
                autoComplete="off"
                onChange={(e) => {
                  setDraft({ ...draft, name: e.target.value });
                }}
              />
            </div>
            <div style={{ flex: 2 }}>
              <TextField
                label={t.value}
                type={draft.secret ? "password" : "text"}
                hint={draft.secret ? (draft.editing ? t.keepSecret : t.secretHint) : undefined}
                value={draft.value}
                className="sy-mono"
                spellCheck={false}
                autoComplete="off"
                onChange={(e) => {
                  setDraft({ ...draft, value: e.target.value });
                }}
              />
            </div>
          </div>
          <div className="sy-row">
            <Checkbox
              label={t.secret}
              checked={draft.secret}
              onChange={(e) => {
                setDraft({ ...draft, secret: e.target.checked });
              }}
            />
            <div style={{ width: 220 }}>
              <Select
                label={t.targets}
                hideLabel
                value={draft.targets}
                options={targetOptions}
                onChange={(e) => {
                  setDraft({ ...draft, targets: e.target.value as EnvTargets });
                }}
              />
            </div>
            <span className="sy-spacer" />
            <Button
              onClick={() => {
                setDraft(null);
              }}
            >
              {strings.ui.common.cancel}
            </Button>
            <Button type="submit" variant="primary" disabled={!draft.name.trim()}>
              {t.save}
            </Button>
          </div>
        </form>
      ) : (
        <div>
          <Button
            icon={<Icon.Plus />}
            onClick={() => {
              setDraft({ ...EMPTY });
            }}
          >
            {t.add}
          </Button>
        </div>
      )}
    </section>
  );
}
