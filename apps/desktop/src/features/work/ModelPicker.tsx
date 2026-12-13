// Choose an agent's model from the ones it says it has now, or type any other
// name (spec 0014, AC-5). Shared by New task and first run setup.

import { useMemo, type ReactNode } from "react";
import { strings } from "../../strings.ts";
import { Button, Combobox, type ComboboxOption } from "../../ui/index.ts";
import { isModelName, loadModels, useModels, type ModelsEntry } from "./models.ts";

const t = strings.work.task.models;
const NONE: ComboboxOption[] = [];

export interface ModelPickerProps {
  agentId: string;
  agentName: string;
  projectId: string;
  label: string;
  hideLabel?: boolean;
  /** The model's id; empty leaves it to the agent. */
  value: string;
  onChange: (model: string) => void;
}

function hintFor({ loading, answer, error }: ModelsEntry, name: string, value: string, retry: () => void): ReactNode {
  if (answer?.takes_model === false) return t.notTaken(name);
  if (!isModelName(value)) return t.notAName(value);
  const models = answer?.models ?? [];
  if (models.length > 0) {
    return value && !models.some((m) => m.id === value) ? t.notListed(name, value) : t.count(models.length, name);
  }
  const problem = error ?? answer?.problem;
  if (loading || !problem) return t.asking(name);
  return (
    <>
      {t.noList(name, problem)}{" "}
      <Button size="sm" onClick={retry}>
        {strings.ui.common.retry}
      </Button>
    </>
  );
}

export function ModelPicker({ agentId, agentName, projectId, label, hideLabel, value, onChange }: ModelPickerProps) {
  const entry = useModels(agentId, projectId);
  const models = entry.answer?.models;
  const options = useMemo(
    () => models?.map((m): ComboboxOption => ({ value: m.id, label: m.name, description: m.description })) ?? NONE,
    [models],
  );
  const empty = useMemo(() => ({ label: t.default, description: t.defaultHint(agentName) }), [agentName]);
  return (
    <Combobox
      label={label}
      hideLabel={hideLabel ?? false}
      value={value}
      onChange={onChange}
      options={options}
      empty={empty}
      accepts={isModelName}
      disabled={entry.answer?.takes_model === false}
      hint={hintFor(entry, agentName, value.trim(), () => void loadModels(agentId, projectId))}
    />
  );
}
