// A project's prompt templates (spec 0026, AC-5).

import { useState } from "react";
import type { PromptTemplate } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { strings } from "../../strings.ts";
import { Button, Icon, IconButton, TextArea, TextField, confirm, toast, toastError } from "../../ui/index.ts";
import { loadTemplates, templateVariables, useTemplates } from "../templates/store.ts";

const t = strings.work.templates;

export function TemplatesSection({ projectId }: { projectId: string }) {
  const all = useTemplates((s) => s.all).filter((x) => x.project_id === projectId);
  const [editing, setEditing] = useState<{ id: string | null; name: string; body: string } | null>(null);

  const save = async () => {
    if (!editing) return;
    try {
      await engine.call("template.save", {
        project_id: projectId,
        name: editing.name,
        body: editing.body,
        ...(editing.id ? { template_id: editing.id } : {}),
      });
      toast(t.saved, "success");
      setEditing(null);
      await loadTemplates();
    } catch (e) {
      toastError(t.save, e);
    }
  };
  const remove = async (tpl: PromptTemplate) => {
    const ok = await confirm({
      title: t.removeTitle(tpl.name),
      body: "",
      confirmLabel: strings.ui.common.delete,
      danger: true,
    });
    if (!ok) return;
    try {
      await engine.call("template.delete", { template_id: tpl.id });
      toast(t.removed);
      await loadTemplates();
    } catch (e) {
      toastError(t.remove(tpl.name), e);
    }
  };

  return (
    <section className="sy-stack" aria-labelledby="ps-templates">
      <h2 id="ps-templates">{t.title}</h2>
      <p className="sy-muted">{t.intro}</p>
      {all.length === 0 && !editing && <p className="sy-faint">{t.none}</p>}
      {all.map((tpl) => (
        <div key={tpl.id} className="sy-row sy-card" style={{ padding: "var(--sy-space-2) var(--sy-space-3)" }}>
          <Icon.Template />
          <strong style={{ flex: 1 }}>{tpl.name}</strong>
          <span className="sy-faint">{t.variables(tpl.variables.length)}</span>
          <IconButton
            label={t.edit(tpl.name)}
            icon={<Icon.Editor />}
            onClick={() => {
              setEditing({ id: tpl.id, name: tpl.name, body: tpl.body });
            }}
          />
          <IconButton label={t.remove(tpl.name)} icon={<Icon.Trash />} onClick={() => void remove(tpl)} />
        </div>
      ))}
      {editing ? (
        <div className="sy-card sy-stack" style={{ padding: "var(--sy-space-4)" }}>
          <TextField
            label={t.name}
            value={editing.name}
            onChange={(e) => {
              setEditing({ ...editing, name: e.target.value });
            }}
          />
          <TextArea
            label={t.body}
            rows={8}
            value={editing.body}
            onChange={(e) => {
              setEditing({ ...editing, body: e.target.value });
            }}
          />
          <p className="sy-faint">
            {templateVariables(editing.body)
              .map((v) => v.name)
              .join(", ")}
          </p>
          <div className="sy-row">
            <span className="sy-spacer" />
            <Button
              onClick={() => {
                setEditing(null);
              }}
            >
              {strings.ui.common.cancel}
            </Button>
            <Button
              variant="primary"
              disabled={!editing.name.trim() || !editing.body.trim()}
              onClick={() => void save()}
            >
              {t.save}
            </Button>
          </div>
        </div>
      ) : (
        <div>
          <Button
            icon={<Icon.Plus />}
            onClick={() => {
              setEditing({ id: null, name: "", body: "" });
            }}
          >
            {t.add}
          </Button>
        </div>
      )}
    </section>
  );
}
