// Fill a template's variables, then open New task with the prompt (spec 0026).

import { useMemo, useState } from "react";
import { strings } from "../../strings.ts";
import { Button, Dialog, TextField } from "../../ui/index.ts";
import { openNewTask } from "../work/dialogs.ts";
import { fillTemplate, templateVariables, useTemplates } from "./store.ts";

const t = strings.work.templates;

export function FillDialog() {
  const template = useTemplates((s) => s.filling);
  const [values, setValues] = useState<Record<string, string>>({});
  const vars = useMemo(() => (template ? templateVariables(template.body) : []), [template]);
  if (!template) return null;
  const close = () => {
    useTemplates.setState({ filling: null });
    setValues({});
  };
  const { text, missing } = fillTemplate(template.body, values);
  const go = () => {
    if (missing) return;
    close();
    openNewTask(template.project_id, text, template.id);
  };
  return (
    <Dialog
      title={t.fillTitle(template.name)}
      onClose={close}
      footer={
        <>
          <span className="sy-faint sy-small sy-spacer">{missing && t.missing(missing)}</span>
          <Button onClick={close}>{strings.ui.common.cancel}</Button>
          <Button variant="primary" disabled={missing !== null} onClick={go}>
            {t.continue}
          </Button>
        </>
      }
    >
      <form
        className="sy-stack"
        onSubmit={(e) => {
          e.preventDefault();
          go();
        }}
      >
        {vars.map((v, i) => (
          <TextField
            key={v.name}
            label={v.name}
            placeholder={v.fallback ?? ""}
            value={values[v.name] ?? ""}
            // eslint-disable-next-line jsx-a11y/no-autofocus
            autoFocus={i === 0}
            onChange={(e) => {
              setValues((prev) => ({ ...prev, [v.name]: e.target.value }));
            }}
          />
        ))}
        <div className="sy-field">
          <span className="sy-field-label">{t.preview}</span>
          <pre className="sy-code">{text}</pre>
        </div>
        <button type="submit" hidden />
      </form>
    </Dialog>
  );
}
