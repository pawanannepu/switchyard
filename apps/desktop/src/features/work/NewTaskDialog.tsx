// Start a task (spec 0007, AC-3, AC-13; spec 0016 adds several agents and
// models for a comparison; spec 0022 adds templates).

import { useNavigate } from "@tanstack/react-router";
import { useEffect, useMemo, useRef, useState } from "react";
import type { TaskAgent } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { strings } from "../../strings.ts";
import { Banner, Button, Dialog, Icon, IconButton, Select, TextArea, TextField, toast } from "../../ui/index.ts";
import { closeNewTask, openAddProject, useWorkDialogs } from "./dialogs.ts";
import { errorText } from "./errors.ts";
import { launchableAgents, putWorkspace, useWorkStore } from "./store.ts";

const t = strings.work.task;

/** One agent slot of a task: an agent and an optional model. */
interface Slot {
  key: number;
  agentId: string;
  model: string;
}

let nextKey = 1;

export function NewTaskDialog() {
  const navigate = useNavigate();
  const request = useWorkDialogs((s) => s.newTask);
  const projects = useWorkStore((s) => s.projects);
  const order = useWorkStore((s) => s.projectOrder);
  const agents = useWorkStore((s) => s.agents);
  const runnable = useMemo(() => launchableAgents(agents), [agents]);
  const firstAgent = runnable.find((a) => a.detection?.installed)?.id ?? runnable[0]?.id ?? "";

  const [projectId, setProjectId] = useState(request?.projectId ?? order[0] ?? "");
  const [prompt, setPrompt] = useState(request?.prompt ?? "");
  const [title, setTitle] = useState("");
  const [slots, setSlots] = useState<Slot[]>([{ key: nextKey++, agentId: firstAgent, model: "" }]);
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

  // The agents can load after the dialog opens: fill the slots still empty.
  if (firstAgent && slots.some((s) => !s.agentId)) {
    setSlots(slots.map((slot) => (slot.agentId ? slot : { ...slot, agentId: firstAgent })));
  }

  const canStart = Boolean(project) && prompt.trim().length > 0 && slots.every((s) => s.agentId) && !busy;

  const submit = async () => {
    if (!canStart) return;
    setBusy(true);
    setError(null);
    try {
      const taskAgents: TaskAgent[] = slots.map((s) => ({
        agent_id: s.agentId,
        options: s.model.trim() ? { model: s.model.trim() } : {},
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

  return (
    <Dialog
      title={t.newTitle}
      size="lg"
      onClose={closeNewTask}
      initialFocus={promptRef}
      footer={
        <>
          <span className="sy-faint sy-spacer">{t.submitHint}</span>
          <Button onClick={closeNewTask}>{strings.ui.common.cancel}</Button>
          <Button variant="primary" disabled={!canStart} onClick={() => void submit()}>
            {busy ? t.starting : t.start}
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
        <div className="sy-row" style={{ alignItems: "flex-start", gap: "var(--sy-space-3)" }}>
          <div style={{ flex: 1 }}>
            <Select
              label={t.project}
              value={projectId}
              options={order.map((id) => ({ value: id, label: projects[id]?.name ?? id }))}
              onChange={(e) => {
                setProjectId(e.target.value);
                setBaseRef("");
              }}
            />
          </div>
          <div style={{ flex: 1 }}>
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
          </div>
        </div>
        <TextArea
          ref={promptRef}
          label={t.prompt}
          hint={t.promptHint}
          rows={7}
          value={prompt}
          onChange={(e) => {
            setPrompt(e.target.value);
          }}
        />
        <TextField
          label={t.title}
          hint={t.titleHint}
          value={title}
          onChange={(e) => {
            setTitle(e.target.value);
          }}
        />
        <fieldset className="sy-stack" style={{ border: "none", padding: 0, margin: 0, gap: "var(--sy-space-2)" }}>
          <legend className="sy-field-label" style={{ marginBottom: "var(--sy-space-1)" }}>
            {slots.length > 1 ? t.agents : t.agent}
          </legend>
          {runnable.length === 0 && <Banner tone="warning">{t.noAgents}</Banner>}
          {slots.map((slot, i) => (
            <div key={slot.key} className="sy-row" style={{ alignItems: "flex-end" }}>
              <div style={{ flex: 2 }}>
                <Select
                  label={`${t.agent} ${String(i + 1)}`}
                  hideLabel
                  value={slot.agentId}
                  options={agentOptions}
                  onChange={(e) => {
                    const agentId = e.target.value;
                    setSlots((s) => s.map((x) => (x.key === slot.key ? { ...x, agentId } : x)));
                  }}
                />
              </div>
              <div style={{ flex: 1 }}>
                <TextField
                  label={`${t.model} ${String(i + 1)}`}
                  hideLabel
                  placeholder={t.model}
                  value={slot.model}
                  spellCheck={false}
                  onChange={(e) => {
                    const model = e.target.value;
                    setSlots((s) => s.map((x) => (x.key === slot.key ? { ...x, model } : x)));
                  }}
                />
              </div>
              {slots.length > 1 && (
                <IconButton
                  label={`${strings.ui.common.remove} ${t.agent} ${String(i + 1)}`}
                  icon={<Icon.Close />}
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
                icon={<Icon.Compare />}
                onClick={() => {
                  setSlots((s) => [...s, { key: nextKey++, agentId: firstAgent, model: "" }]);
                }}
              >
                {strings.work.compare.addAgent}
              </Button>
              <span className="sy-field-hint">{t.agentsHint}</span>
            </div>
          )}
        </fieldset>
        {error && <Banner tone="danger">{error}</Banner>}
      </div>
    </Dialog>
  );
}
