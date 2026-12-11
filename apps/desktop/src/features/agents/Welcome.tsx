// First run onboarding (spec 0016, AC-2): your Mac, your agents, a first
// project, a first task. Every step can be skipped.

import { useNavigate } from "@tanstack/react-router";
import { useEffect, useMemo, useState } from "react";
import type { SystemCheck } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { inTauri, pickFolder } from "../../engine/host.ts";
import { isBoolean } from "../../engine/guards.ts";
import { saveSetting, useSetting } from "../../engine/settings.ts";
import { useEngineStore } from "../../engine/store.ts";
import { strings } from "../../strings.ts";
import {
  Banner,
  Button,
  Dialog,
  Icon,
  Select,
  Spinner,
  StatusBadge,
  TextArea,
  TextField,
  toastError,
} from "../../ui/index.ts";
import { errorText } from "../work/errors.ts";
import { launchableAgents, putWorkspace, useWorkStore } from "../work/store.ts";
import { DetectionActions, DetectionTable } from "./AgentsScreen.tsx";

const t = strings.agents.welcome;
export const ONBOARDING_SETTING = "onboarding.done";

function MachineStep() {
  const [check, setCheck] = useState<SystemCheck | null>(null);
  useEffect(() => {
    engine
      .call("system.check", {})
      .then(setCheck)
      .catch(() => {});
  }, []);
  if (!check) return <Spinner />;
  const m = t.machine;
  return (
    <ul className="sy-stack" style={{ listStyle: "none", padding: 0, margin: 0 }}>
      <li className="sy-row" style={{ alignItems: "flex-start" }}>
        <StatusBadge status={check.git.ok ? "finished" : "failed"} label={m.git} />
        <span>{check.git.ok ? m.gitOk(check.git.version ?? "") : check.git.message}</span>
      </li>
      <li className="sy-row" style={{ alignItems: "flex-start" }}>
        <StatusBadge status={check.login_env?.status === "fallback" ? "waiting_input" : "finished"} label={m.shell} />
        <span>{check.login_env?.status === "fallback" ? m.shellFallback : m.shellOk}</span>
      </li>
      <li className="sy-row" style={{ alignItems: "flex-start" }}>
        <StatusBadge status={check.sandbox.available ? "finished" : "waiting_input"} label={m.sandbox} />
        <span>{check.sandbox.available ? m.sandboxOk : m.sandboxNo}</span>
      </li>
    </ul>
  );
}

function AgentsStep() {
  const agents = useWorkStore((s) => s.agents);
  const ready = launchableAgents(agents).some((a) => a.detection?.installed);
  return (
    <div className="sy-stack">
      <DetectionTable />
      {!ready && <Banner tone="warning">{t.agentsNone}</Banner>}
      <DetectionActions />
    </div>
  );
}

function ProjectStep({ onDone }: { onDone: (projectId: string) => void }) {
  const [path, setPath] = useState("");
  const [error, setError] = useState<string | null>(null);
  const add = async (p: string) => {
    try {
      const { project } = await engine.call("project.add", { path: p });
      useWorkStore.setState((s) => ({
        projects: { ...s.projects, [project.id]: project },
        projectOrder: s.projectOrder.includes(project.id) ? s.projectOrder : [...s.projectOrder, project.id],
      }));
      onDone(project.id);
    } catch (e) {
      const existing = (e as { data?: { project?: { id: string } } }).data?.project;
      if (existing) onDone(existing.id);
      else setError(errorText(e));
    }
  };
  return (
    <div className="sy-stack">
      <p>{t.projectBody}</p>
      {inTauri ? (
        <div>
          <Button
            variant="primary"
            icon={<Icon.Folder />}
            onClick={() => {
              void pickFolder(strings.work.projects.addTitle).then((p) => {
                if (p) void add(p);
              });
            }}
          >
            {strings.work.projects.choose}
          </Button>
        </div>
      ) : (
        <form
          className="sy-row"
          style={{ alignItems: "flex-end" }}
          onSubmit={(e) => {
            e.preventDefault();
            if (path.trim()) void add(path.trim());
          }}
        >
          <div style={{ flex: 1 }}>
            <TextField
              label={strings.work.projects.path}
              value={path}
              spellCheck={false}
              onChange={(e) => {
                setPath(e.target.value);
              }}
            />
          </div>
          <Button type="submit" variant="primary">
            {strings.work.projects.add}
          </Button>
        </form>
      )}
      {error && <Banner tone="danger">{error}</Banner>}
    </div>
  );
}

function TaskStep({ projectId, onStarted }: { projectId: string; onStarted: (workspaceId: string) => void }) {
  const agents = useWorkStore((s) => s.agents);
  const runnable = useMemo(() => launchableAgents(agents).filter((a) => a.detection?.installed !== false), [agents]);
  const [agentId, setAgentId] = useState(runnable[0]?.id ?? "");
  const [prompt, setPrompt] = useState("");
  const [busy, setBusy] = useState(false);
  const start = async () => {
    setBusy(true);
    try {
      const r = await engine.call("task.create", { project_id: projectId, prompt, agents: [{ agent_id: agentId }] });
      for (const w of r.workspaces) putWorkspace(w);
      if (r.workspaces[0]) onStarted(r.workspaces[0].id);
    } catch (e) {
      toastError(t.start, e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="sy-stack">
      <p>{t.taskBody}</p>
      <Select
        label={strings.work.task.agent}
        value={agentId}
        options={runnable.map((a) => ({ value: a.id, label: a.display_name }))}
        onChange={(e) => {
          setAgentId(e.target.value);
        }}
      />
      <TextArea
        label={strings.work.task.prompt}
        rows={5}
        placeholder={t.taskPlaceholder}
        value={prompt}
        onChange={(e) => {
          setPrompt(e.target.value);
        }}
      />
      <div>
        <Button variant="primary" disabled={!prompt.trim() || !agentId || busy} onClick={() => void start()}>
          {t.start}
        </Button>
      </div>
    </div>
  );
}

/** Shown on first run until finished or skipped. */
export function Welcome() {
  const navigate = useNavigate();
  const connected = useEngineStore((s) => s.connection?.state === "connected");
  const done = useSetting(ONBOARDING_SETTING, isBoolean);
  const projects = useWorkStore((s) => s.projectOrder);
  const loaded = useWorkStore((s) => s.loaded);
  const [step, setStep] = useState(0);
  const [projectId, setProjectId] = useState<string | null>(null);
  const [closed, setClosed] = useState(false);

  // Only after the setting loaded (undefined) and it's not done, and only for
  // a fresh install with no project yet.
  if (!connected || done === undefined || done === true || closed || !loaded) return null;
  if (projects.length > 0 && step === 0) return null;

  const finish = () => {
    setClosed(true);
    saveSetting(ONBOARDING_SETTING, true).catch((e: unknown) => {
      toastError(t.skip, e);
    });
  };
  const steps = t.steps;
  const name = steps[step] ?? "";
  return (
    <Dialog
      title={t.title}
      description={step === 0 ? t.intro : t.step(step + 1, steps.length, name)}
      size="lg"
      onClose={finish}
      footer={
        <>
          <Button variant="ghost" onClick={finish}>
            {t.skip}
          </Button>
          <span className="sy-spacer" />
          {step > 0 && (
            <Button
              onClick={() => {
                setStep((s) => s - 1);
              }}
            >
              {t.back}
            </Button>
          )}
          {step < 2 && (
            <Button
              variant="primary"
              onClick={() => {
                setStep((s) => s + 1);
              }}
            >
              {t.next}
            </Button>
          )}
          {step >= 2 && (
            <Button
              onClick={() => {
                if (step === 2) setStep(3);
                else finish();
              }}
            >
              {t.skipStep}
            </Button>
          )}
        </>
      }
    >
      <div className="sy-stack">
        <h3>
          {step === 0
            ? t.machine.heading
            : step === 1
              ? t.agentsHeading
              : step === 2
                ? t.projectHeading
                : t.taskHeading}
        </h3>
        {step === 0 && <MachineStep />}
        {step === 1 && <AgentsStep />}
        {step === 2 && (
          <ProjectStep
            onDone={(id) => {
              setProjectId(id);
              setStep(3);
            }}
          />
        )}
        {step === 3 && (projectId ?? projects[0]) && (
          <TaskStep
            projectId={projectId ?? projects[0] ?? ""}
            onStarted={(id) => {
              finish();
              void navigate({ to: "/workspace/$workspaceId", params: { workspaceId: id } });
            }}
          />
        )}
      </div>
    </Dialog>
  );
}
