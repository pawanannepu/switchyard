// First run onboarding (spec 0016, AC-2; spec 0033): your Mac, your agents, a
// first project, a first task. You can leave it at any step.

import { useNavigate } from "@tanstack/react-router";
import { useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import type { Project, SystemCheck } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { isBoolean } from "../../engine/guards.ts";
import { saveSetting, useSetting } from "../../engine/settings.ts";
import { useEngineStore } from "../../engine/store.ts";
import { strings } from "../../strings.ts";
import {
  Banner,
  Button,
  Dialog,
  Icon,
  Logo,
  Select,
  Spinner,
  StatusMark,
  TextArea,
  toastError,
  type StatusKey,
} from "../../ui/index.ts";
import { errorText } from "../work/errors.ts";
import {
  FolderField,
  INIT_DEFAULTS,
  InitFields,
  addLabel,
  initParams,
  storeProject,
  useFolder,
} from "../work/folderSetup.tsx";
import { ModelPicker } from "../work/ModelPicker.tsx";
import { isModelName } from "../work/models.ts";
import { agentName, launchableAgents, putWorkspace, useWorkStore } from "../work/store.ts";
import { CheckAgain, DetectionList } from "./AgentsScreen.tsx";
import "./welcome.css";

const t = strings.agents.welcome;
export const ONBOARDING_SETTING = "onboarding.done";
const FORM = "sy-welcome-form";
const [MACHINE, AGENTS, PROJECT, TASK] = [0, 1, 2, 3] as const;

// ---- 1. Your Mac ----

function Check({ status, name, children }: { status: StatusKey; name: string; children: ReactNode }) {
  return (
    <li className="sy-item">
      <StatusMark status={status} size={18} />
      <div className="sy-item-main">
        <strong>{name}</strong>
        <div className="sy-muted sy-small">{children}</div>
      </div>
    </li>
  );
}

function MachineStep() {
  const [check, setCheck] = useState<SystemCheck | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [round, setRound] = useState(0);
  useEffect(() => {
    let current = true;
    engine
      .call("system.check", {})
      .then((result) => {
        if (!current) return;
        setCheck(result);
        setError(null);
      })
      .catch((e: unknown) => {
        if (current) setError(errorText(e));
      });
    return () => {
      current = false;
    };
  }, [round]);

  const m = t.machine;
  const again = (
    <div>
      <Button
        icon={<Icon.Restart />}
        onClick={() => {
          setRound((n) => n + 1);
        }}
      >
        {strings.agents.checkAgain}
      </Button>
    </div>
  );
  if (error) {
    return (
      <>
        <Banner tone="danger">{error}</Banner>
        {again}
      </>
    );
  }
  if (!check) return <Spinner label={m.checking} />;
  const shellFailed = check.login_env?.status === "fallback";
  return (
    <>
      <ul className="sy-group-rows sy-welcome-checks">
        <Check status={check.git.ok ? "finished" : "failed"} name={m.git}>
          {check.git.ok ? m.gitOk(check.git.version ?? "") : check.git.message}
        </Check>
        <Check status={shellFailed ? "needs_approval" : "finished"} name={m.shell}>
          {shellFailed ? m.shellFallback : m.shellOk}
        </Check>
        <Check status={check.sandbox.available ? "finished" : "needs_approval"} name={m.sandbox}>
          {check.sandbox.available ? m.sandboxOk : m.sandboxNo}
        </Check>
      </ul>
      {(!check.git.ok || shellFailed) && again}
    </>
  );
}

// ---- 2. Your agents ----

function AgentsStep() {
  const ready = useWorkStore((s) => launchableAgents(s.agents).some((a) => a.detection?.installed));
  return (
    <>
      <DetectionList />
      {!ready && <Banner tone="warning">{t.agentsNone}</Banner>}
      <div>
        <CheckAgain />
      </div>
    </>
  );
}

// ---- 3. A first project ----

/** The folder to add, kept while you go back and forth. */
function useFirstProject(onAdded: (project: Project) => void) {
  const [path, setPath] = useState("");
  const [init, setInit] = useState(INIT_DEFAULTS);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const { state, recheck } = useFolder(path);
  const folder = state.status === "found" ? state.folder : null;
  const preview = folder?.init;
  const pathError = state.status === "failed" ? state.error : null;

  const add = async () => {
    setBusy(true);
    setError(null);
    try {
      const { project } = await engine.call("project.add", {
        path: path.trim(),
        ...(preview ? { init: initParams(init) } : {}),
      });
      storeProject(project);
      onAdded(project);
    } catch (e) {
      const existing = (e as { data?: { project?: Project } }).data?.project;
      if (existing) {
        onAdded(existing);
        return;
      }
      setError(errorText(e));
      recheck();
    } finally {
      setBusy(false);
    }
  };

  return {
    add,
    canAdd: !busy && (state.status === "found" || (state.status === "failed" && !pathError)),
    label: addLabel(preview),
    fields: (
      <>
        <FolderField
          path={path}
          state={state}
          onChange={(p) => {
            setPath(p);
            setError(null);
          }}
        />
        {folder && preview && <InitFields path={folder.path} preview={preview} choice={init} onChange={setInit} />}
        {error && <Banner tone="danger">{error}</Banner>}
      </>
    ),
  };
}

// ---- 4. A first task ----

/** The task to start, kept while you go back and forth. */
function useFirstTask(
  projectId: string | undefined,
  promptRef: RefObject<HTMLTextAreaElement | null>,
  onStarted: (workspaceId: string) => void,
) {
  const agents = useWorkStore((s) => s.agents);
  const runnable = launchableAgents(agents).filter((a) => a.detection?.installed !== false);
  const [picked, setPicked] = useState<string | null>(null);
  const [model, setModel] = useState("");
  const [prompt, setPrompt] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // One that is signed in needs nothing more to start.
  const agentId = picked ?? (runnable.find((a) => a.detection?.signed_in !== "no") ?? runnable[0])?.id ?? "";

  const start = async () => {
    if (!projectId) return;
    setBusy(true);
    setError(null);
    try {
      const r = await engine.call("task.create", {
        project_id: projectId,
        prompt,
        agents: [{ agent_id: agentId, options: model.trim() ? { model: model.trim() } : {} }],
      });
      for (const w of r.workspaces) putWorkspace(w);
      if (r.workspaces[0]) onStarted(r.workspaces[0].id);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return {
    start,
    canStart: !busy && projectId !== undefined && agentId !== "" && prompt.trim() !== "" && isModelName(model),
    fields: (
      <>
        <TextArea
          ref={promptRef}
          label={strings.work.task.prompt}
          rows={5}
          placeholder={t.taskPlaceholder}
          value={prompt}
          onChange={(e) => {
            setPrompt(e.target.value);
          }}
        />
        {runnable.length === 0 && <Banner tone="warning">{t.agentsNone}</Banner>}
        {agentId && (
          <div className="sy-welcome-agent">
            <Select
              label={strings.work.task.agent}
              value={agentId}
              options={runnable.map((a) => ({ value: a.id, label: a.display_name }))}
              onChange={(e) => {
                setPicked(e.target.value);
                // One agent's model means nothing to another.
                setModel("");
              }}
            />
            <ModelPicker
              key={agentId}
              agentId={agentId}
              agentName={agentName(agents, agentId)}
              projectId={projectId ?? ""}
              label={strings.work.task.model}
              value={model}
              onChange={setModel}
            />
          </div>
        )}
        {error && <Banner tone="danger">{error}</Banner>}
      </>
    ),
  };
}

// ---- The dialog ----

function Steps({ step }: { step: number }) {
  return (
    <ol className="sy-steps" aria-label={t.progress}>
      {t.steps.map((name, i) => (
        <li
          key={name}
          data-state={i < step ? "done" : i === step ? "current" : "ahead"}
          {...(i === step ? { "aria-current": "step" as const } : {})}
        >
          {name}
        </li>
      ))}
    </ol>
  );
}

function WelcomeDialog({
  step,
  onStep,
  onFinish,
}: {
  step: number;
  onStep: (step: number) => void;
  onFinish: () => void;
}) {
  const navigate = useNavigate();
  const projects = useWorkStore((s) => s.projects);
  const first = useWorkStore((s) => s.projectOrder[0]);
  const [addedId, setAddedId] = useState<string | null>(null);
  const added = addedId ? projects[addedId] : undefined;
  const nextRef = useRef<HTMLButtonElement>(null);
  const bodyRef = useRef<HTMLFormElement>(null);
  const promptRef = useRef<HTMLTextAreaElement>(null);

  const project = useFirstProject((p) => {
    setAddedId(p.id);
    onStep(TASK);
  });
  const task = useFirstTask(addedId ?? first, promptRef, (workspaceId) => {
    onFinish();
    void navigate({ to: "/workspace/$workspaceId", params: { workspaceId } });
  });

  // Return goes on, or works on what the step asks for.
  useEffect(() => {
    if (step === TASK) promptRef.current?.focus();
    else if (step === PROJECT && !addedId) bodyRef.current?.querySelector<HTMLElement>("[data-start], input")?.focus();
    else nextRef.current?.focus();
  }, [step, addedId]);

  const { title, intro } = t.pages[step] ?? t.pages[MACHINE];
  const goOn = step === MACHINE || step === AGENTS || (step === PROJECT && added !== undefined);
  return (
    <Dialog
      className="sy-welcome"
      top={
        <>
          <div className="sy-welcome-logo">
            <Logo size={18} />
          </div>
          <Steps step={step} />
        </>
      }
      title={title}
      description={intro}
      onClose={onFinish}
      footer={
        <>
          <Button variant="ghost" onClick={onFinish}>
            {step === TASK ? t.finish : t.skip}
          </Button>
          <span className="sy-spacer" />
          {step > MACHINE && (
            <Button
              onClick={() => {
                onStep(step - 1);
              }}
            >
              {t.back}
            </Button>
          )}
          {goOn ? (
            <Button
              ref={nextRef}
              variant="primary"
              onClick={() => {
                onStep(step + 1);
              }}
            >
              {t.next}
            </Button>
          ) : (
            <Button
              type="submit"
              form={FORM}
              variant="primary"
              disabled={step === PROJECT ? !project.canAdd : !task.canStart}
            >
              {step === PROJECT ? project.label : t.start}
            </Button>
          )}
        </>
      }
    >
      <p className="sy-visually-hidden" role="status">
        {t.step(step + 1, t.steps.length, title)}
      </p>
      <form
        id={FORM}
        ref={bodyRef}
        className="sy-stack"
        onSubmit={(e) => {
          e.preventDefault();
          if (step === PROJECT && project.canAdd) void project.add();
          if (step === TASK && task.canStart) void task.start();
        }}
      >
        {step === MACHINE && <MachineStep />}
        {step === AGENTS && <AgentsStep />}
        {step === PROJECT &&
          (added ? (
            <ul className="sy-group-rows sy-welcome-checks">
              <Check status="finished" name={added.name}>
                {added.repo_path}
              </Check>
            </ul>
          ) : (
            project.fields
          ))}
        {step === TASK && task.fields}
      </form>
    </Dialog>
  );
}

/** Shown on first run until finished or skipped. */
export function Welcome() {
  const connected = useEngineStore((s) => s.connection?.state === "connected");
  const done = useSetting(ONBOARDING_SETTING, isBoolean);
  const hasProject = useWorkStore((s) => s.projectOrder.length > 0);
  const loaded = useWorkStore((s) => s.loaded);
  const [step, setStep] = useState<number>(MACHINE);
  const [closed, setClosed] = useState(false);

  // Only after the setting loaded (undefined) and it's not done, and only for
  // a fresh install with no project yet.
  if (!connected || done === undefined || done === true || closed || !loaded) return null;
  if (hasProject && step === MACHINE) return null;
  return (
    <WelcomeDialog
      step={step}
      onStep={setStep}
      onFinish={() => {
        setClosed(true);
        saveSetting(ONBOARDING_SETTING, true).catch((e: unknown) => {
          toastError(t.skip, e);
        });
      }}
    />
  );
}
