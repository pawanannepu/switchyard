// Add a project (spec 0007, AC-1, AC-13).

import { useNavigate } from "@tanstack/react-router";
import { useRef, useState } from "react";
import type { Project } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { inTauri, pickFolder } from "../../engine/host.ts";
import { strings } from "../../strings.ts";
import { Banner, Button, Dialog, TextField, toast } from "../../ui/index.ts";
import { closeAddProject } from "./dialogs.ts";
import { errorText } from "./errors.ts";
import { useWorkStore } from "./store.ts";

const t = strings.work.projects;

export function AddProjectDialog() {
  const navigate = useNavigate();
  const [path, setPath] = useState("");
  const [name, setName] = useState("");
  const [base, setBase] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const pathRef = useRef<HTMLInputElement>(null);
  const chooseRef = useRef<HTMLButtonElement>(null);

  const choose = async () => {
    const chosen = await pickFolder(t.addTitle);
    if (chosen) setPath(chosen);
  };

  const submit = async () => {
    setBusy(true);
    setError(null);
    try {
      const { project } = await engine.call("project.add", {
        path,
        ...(name.trim() ? { name: name.trim() } : {}),
        ...(base.trim() ? { base_branch: base.trim() } : {}),
      });
      useWorkStore.setState((s) => ({
        projects: { ...s.projects, [project.id]: project },
        projectOrder: s.projectOrder.includes(project.id) ? s.projectOrder : [...s.projectOrder, project.id],
      }));
      toast(t.added(project.name), "success");
      closeAddProject();
      void navigate({ to: "/project/$projectId", params: { projectId: project.id } });
    } catch (e) {
      const data = (e as { data?: { project?: Project } }).data;
      setError(data?.project ? t.exists(data.project.name) : errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      title={t.addTitle}
      description={t.addIntro}
      onClose={closeAddProject}
      initialFocus={inTauri ? chooseRef : pathRef}
      footer={
        <>
          <Button onClick={closeAddProject}>{strings.ui.common.cancel}</Button>
          <Button variant="primary" disabled={!path.trim() || busy} onClick={() => void submit()}>
            {t.add}
          </Button>
        </>
      }
    >
      <form
        className="sy-stack"
        onSubmit={(e) => {
          e.preventDefault();
          if (path.trim() && !busy) void submit();
        }}
      >
        <div className="sy-row" style={{ alignItems: "flex-end" }}>
          <div style={{ flex: 1 }}>
            <TextField
              ref={pathRef}
              label={t.path}
              hint={t.pathHint}
              value={path}
              placeholder="/Users/you/code/my-repo"
              spellCheck={false}
              autoComplete="off"
              onChange={(e) => {
                setPath(e.target.value);
              }}
            />
          </div>
          {inTauri && (
            <Button ref={chooseRef} onClick={() => void choose()} style={{ marginBottom: 22 }}>
              {t.choose}
            </Button>
          )}
        </div>
        <TextField
          label={t.name}
          hint={t.nameHint}
          value={name}
          onChange={(e) => {
            setName(e.target.value);
          }}
        />
        <TextField
          label={t.baseBranch}
          hint={t.baseBranchHint}
          value={base}
          spellCheck={false}
          placeholder="main"
          onChange={(e) => {
            setBase(e.target.value);
          }}
        />
        {error && <Banner tone="danger">{error}</Banner>}
        <button type="submit" hidden />
      </form>
    </Dialog>
  );
}
