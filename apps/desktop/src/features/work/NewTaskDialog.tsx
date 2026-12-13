// Start a task (spec 0007, AC-3, AC-13; spec 0016 adds several agents and
// models for a comparison; spec 0022 adds templates; spec 0033 a permission
// mode of its own). What you write comes first; the rest has good defaults.

import { useNavigate } from "@tanstack/react-router";
import { useEffect, useMemo, useRef, useState } from "react";
import type { AgentInfo, TaskAgent } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { isString } from "../../engine/guards.ts";
import { strings } from "../../strings.ts";
import { Banner, Button, Dialog, Icon, IconButton, Select, TextArea, TextField, toast } from "../../ui/index.ts";
import { loadProjectSettings, useProjectSetting } from "../project/settings.ts";
import { closeNewTask, openAddProject, useWorkDialogs } from "./dialogs.ts";
import { errorText } from "./errors.ts";
import { ModelPicker } from "./ModelPicker.tsx";
import { isModelName } from "./models.ts";
import { agentName, launchableAgents, putWorkspace, useWorkStore } from "./store.ts";
import "./work.css";

const t = strings.work.task;

/** One agent slot of a task: an agent and an optional model. */
interface Slot {
  key: number;
  agentId: string;
  model: string;
}

let nextKey = 1;

/** A prompt you wrote and didn't start, while the app is open. */
let unsent = "";

const LAST_AGENTS = "sy.last-agents";

/** The agents and models of the last task, as far as they are still there. */
function lastSlots(runnable: readonly AgentInfo[]): Slot[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(LAST_AGENTS) ?? "[]");
    if (!Array.isArray(saved)) return [];
    return saved.flatMap((s: unknown) => {
      const { agentId, model } = (typeof s === "object" && s !== null ? s : {}) as Record<string, unknown>;
      const known = runnable.some((a) => a.id === agentId && a.detection?.installed !== false);
      return known && typeof agentId === "string" && typeof model === "string"
        ? [{ key: nextKey++, agentId, model }]
        : [];
    });
  } catch {
    return [];
  }
}

function rememberSlots(slots: readonly Slot[]): void {
  try {
    localStorage.setItem(LAST_AGENTS, JSON.stringify(slots.map(({ agentId, model }) => ({ agentId, model }))));
  } catch {
    // Then the next task starts with the first agent again.
  }
}

/** Empty leaves it to the project's setting. */
type Mode = "" | keyof typeof modes;
const modes = strings.approvals.modes;

export function NewTaskDialog() {
  const navigate = useNavigate();
  const request = useWorkDialogs((s) => s.newTask);
  const projects = useWorkStore((s) => s.projects);
  const order = useWorkStore((s) => s.projectOrder);
  const agents = useWorkStore((s) => s.agents);
  const runnable = useMemo(() => launchableAgents(agents), [agents]);
  const firstAgent = runnable.find((a) => a.detection?.installed)?.id ?? runnable[0]?.id ?? "";

  const [projectId, setProjectId] = useState(request?.projectId ?? order[0] ?? "");
  const [prompt, setPrompt] = useState(request?.prompt ?? unsent);
  const [title, setTitle] = useState("");
  const [slots, setSlots] = useState<Slot[]>(() => {
    const last = lastSlots(runnable);
    return last.length > 0 ? last : [{ key: nextKey++, agentId: firstAgent, model: "" }];
  });
  const [mode, setMode] = useState<Mode>("");
  const usual = useProjectSetting(projectId, "approvals.default_mode", isString);
  const [baseRef, setBaseRef] = useState("");
  const [branches, setBranches] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const promptRef = useRef<HTMLTextAreaElement>(null);
  const project = projects[projectId];

  useEffect(() => {
    if (!projectId) return;
    let alive = true;
    engine
      .call("project.branches", { project_id: projectId })
      .then((r) => {
        if (alive) setBranches(r.branches);
      })
      .catch(() => {
        if (alive) setBranches([]);
      });
    return () => {
      alive = false;
    };
  }, [projectId]);

  useEffect(() => {
    if (projectId) void loadProjectSettings(projectId).catch(() => {});
  }, [projectId]);

  // The agents can load after the dialog opens: fill the slots still empty.
  if (firstAgent && slots.some((s) => !s.agentId)) {
    setSlots(slots.map((slot) => (slot.agentId ? slot : { ...slot, agentId: firstAgent })));
  }

  const canStart =
    Boolean(project) && prompt.trim().length > 0 && slots.every((s) => s.agentId && isModelName(s.model)) && !busy;

  const submit = async () => {
    if (!canStart) return;
    setBusy(true);
    setError(null);
    try {
      const taskAgents: TaskAgent[] = slots.map((s) => ({
        agent_id: s.agentId,
        options: {
          ...(s.model.trim() ? { model: s.model.trim() } : {}),
          // An agent from a config of your own has no such thing.
          ...(mode && !agents.find((a) => a.id === s.agentId)?.generic ? { permission_mode: mode } : {}),
        },
      }));
      const result = await engine.call("task.create", {
        project_id: projectId,
        prompt,
        agents: taskAgents,
        ...(title.trim() ? { title: title.trim() } : {}),
        ...(baseRef ? { base_ref: baseRef } : {}),
        ...(request?.templateId ? { template_id: request.templateId } : {}),
      });
      for (const ws of result.workspaces) putWorkspace(ws);
      unsent = "";
      rememberSlots(slots);
      toast(t.started, "success");
      closeNewTask();
      const first = result.workspaces[0];
      if (result.workspaces.length > 1) {
        void navigate({ to: "/task/$taskId", params: { taskId: result.task.id } });
      } else if (first) {
        void navigate({ to: "/workspace/$workspaceId", params: { workspaceId: first.id } });
      }
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  if (order.length === 0) {
    return (
      <Dialog
        title={t.newTitle}
        onClose={closeNewTask}
        footer={
          <>
            <Button onClick={closeNewTask}>{strings.ui.common.cancel}</Button>
            <Button
              variant="primary"
              onClick={() => {
                closeNewTask();
                openAddProject();
              }}
            >
              {strings.work.projects.add}
            </Button>
          </>
        }
      >
        <p>{t.noProjects}</p>
      </Dialog>
    );
  }

  const agentOptions = runnable.map((a) => ({
    value: a.id,
    label: a.detection?.installed === false ? `${a.display_name} (${t.notInstalled})` : a.display_name,
  }));

  const usualMode = usual && usual in modes ? modes[usual as keyof typeof modes] : modes.default;
  return (
    <Dialog
      title={t.newTitle}
      className="sy-newtask"
      onClose={closeNewTask}
      initialFocus={promptRef}
      footer={
        <>
          <span className="sy-faint sy-small sy-spacer">{t.submitHint}</span>
          <Button onClick={closeNewTask}>{strings.ui.common.cancel}</Button>
          <Button variant="primary" disabled={!canStart} onClick={() => void submit()}>
            {busy ? t.starting : slots.length > 1 ? t.startMany(slots.length) : t.start}
          </Button>
        </>
      }
    >
      <div
        className="sy-stack"
        role="presentation"
        onKeyDown={(e) => {
          if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
            e.preventDefault();
            void submit();
          }
        }}
      >
        <TextArea
          ref={promptRef}
          label={t.prompt}
          hideLabel
          placeholder={t.promptPlaceholder}
          rows={7}
          className="sy-newtask-prompt"
          value={prompt}
          onChange={(e) => {
            setPrompt(e.target.value);
            if (!request?.prompt) unsent = e.target.value;
          }}
        />
        <div className="sy-newtask-facts">
          <Select
            label={t.project}
            value={projectId}
            options={order.map((id) => ({ value: id, label: projects[id]?.name ?? id }))}
            onChange={(e) => {
              setProjectId(e.target.value);
              setBaseRef("");
            }}
          />
          <Select
            label={t.baseRef}
            value={baseRef}
            options={[
              { value: "", label: project ? project.base_branch : "" },
              ...branches.filter((b) => b !== project?.base_branch).map((b) => ({ value: b, label: b })),
            ]}
            onChange={(e) => {
              setBaseRef(e.target.value);
            }}
          />
          <Select
            label={t.mode}
            value={mode}
            options={[
              { value: "", label: t.modeUsual(usualMode) },
              ...(Object.keys(modes) as (keyof typeof modes)[]).map((m) => ({ value: m, label: modes[m] })),
            ]}
            onChange={(e) => {
              setMode(e.target.value as Mode);
            }}
          />
        </div>
        {mode === "bypassPermissions" && <Banner tone="warning">{strings.approvals.bypassWarning}</Banner>}
        <fieldset className="sy-newtask-agents">
          <legend className="sy-field-label">{slots.length > 1 ? t.agents : t.agent}</legend>
          {runnable.length === 0 && <Banner tone="warning">{t.noAgents}</Banner>}
          {slots.map((slot, i) => (
            <div key={slot.key} className="sy-newtask-agent">
              <Select
                label={`${t.agent} ${String(i + 1)}`}
                hideLabel
                value={slot.agentId}
                options={agentOptions}
                onChange={(e) => {
                  const agentId = e.target.value;
                  // One agent's model means nothing to another.
                  setSlots((s) => s.map((x) => (x.key === slot.key ? { ...x, agentId, model: "" } : x)));
                }}
              />
              <ModelPicker
                key={slot.agentId}
                agentId={slot.agentId}
                agentName={agentName(agents, slot.agentId)}
                projectId={projectId}
                label={`${t.model} ${String(i + 1)}`}
                hideLabel
                value={slot.model}
                onChange={(model) => {
                  setSlots((s) => s.map((x) => (x.key === slot.key ? { ...x, model } : x)));
                }}
              />
              {slots.length > 1 && (
                <IconButton
                  label={`${strings.ui.common.remove} ${t.agent} ${String(i + 1)}`}
                  icon={<Icon.Close size={14} />}
                  onClick={() => {
                    setSlots((s) => s.filter((x) => x.key !== slot.key));
                  }}
                />
              )}
            </div>
          ))}
          {slots.length < 8 && runnable.length > 0 && (
            <div className="sy-row">
              <Button
                size="sm"
                variant="ghost"
                icon={<Icon.Plus size={14} />}
                onClick={() => {
                  setSlots((s) => [...s, { key: nextKey++, agentId: firstAgent, model: "" }]);
                }}
              >
                {strings.work.compare.addAgent}
              </Button>
              <span className="sy-faint sy-small">{t.agentsHint}</span>
            </div>
          )}
        </fieldset>
        <TextField
          label={t.title}
          placeholder={prompt.trim().split("\n")[0]?.slice(0, 80) || t.titleHint}
          autoComplete="off"
          value={title}
          onChange={(e) => {
            setTitle(e.target.value);
          }}
        />
        {error && <Banner tone="danger">{error}</Banner>}
      </div>
    </Dialog>
  );
}
