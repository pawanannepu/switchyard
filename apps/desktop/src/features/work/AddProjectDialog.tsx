// Add a project (spec 0007, AC-1, AC-13), making the first commit in a
// folder that has none (AC-14).

import { useNavigate } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import type { Project } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { strings } from "../../strings.ts";
import { Banner, Button, Dialog, TextField, toast } from "../../ui/index.ts";
import { closeAddProject } from "./dialogs.ts";
import { errorText } from "./errors.ts";
import {
  FolderField,
  INIT_DEFAULTS,
  InitFields,
  addLabel,
  initParams,
  storeProject,
  useFolder,
} from "./folderSetup.tsx";

const t = strings.work.projects;

export function AddProjectDialog() {
  const navigate = useNavigate();
  const [path, setPath] = useState("");
  const [name, setName] = useState("");
  const [base, setBase] = useState("");
  const [init, setInit] = useState(INIT_DEFAULTS);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const { state, recheck } = useFolder(path);
  const folder = state.status === "found" ? state.folder : null;
  const preview = folder?.init;
  const pathError = state.status === "failed" ? state.error : null;
  const canSubmit = !busy && (state.status === "found" || (state.status === "failed" && !pathError));

  const formRef = useRef<HTMLFormElement>(null);
  useEffect(() => {
    formRef.current?.querySelector<HTMLElement>("[data-start]")?.focus();
  }, []);

  const submit = async () => {
    setBusy(true);
    setError(null);
    try {
      const { project } = await engine.call("project.add", {
        path,
        ...(name.trim() ? { name: name.trim() } : {}),
        ...(base.trim() ? { base_branch: base.trim() } : {}),
        ...(preview ? { init: initParams(init) } : {}),
      });
      storeProject(project);
      const added = !preview ? t.added : preview.existing_repo ? t.init.addedEmptyRepo : t.init.added;
      toast(added(project.name), "success");
      closeAddProject();
      void navigate({ to: "/project/$projectId", params: { projectId: project.id } });
    } catch (e) {
      const data = (e as { data?: { project?: Project } }).data;
      setError(data?.project ? t.exists(data.project.name) : errorText(e));
      // The folder may be a repository now, or have changed since it was read.
      recheck();
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      title={t.addTitle}
      description={t.addIntro}
      onClose={closeAddProject}
      footer={
        <>
          <Button onClick={closeAddProject}>{strings.ui.common.cancel}</Button>
          <Button variant="primary" disabled={!canSubmit} onClick={() => void submit()}>
            {addLabel(preview)}
          </Button>
        </>
      }
    >
      <form
        ref={formRef}
        className="sy-stack"
        onSubmit={(e) => {
          e.preventDefault();
          if (canSubmit) void submit();
        }}
      >
        <FolderField
          path={path}
          state={state}
          onChange={(p) => {
            setPath(p);
            setError(null);
          }}
        />
        {folder && preview && <InitFields path={folder.path} preview={preview} choice={init} onChange={setInit} />}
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
          hint={!preview ? t.baseBranchHint : preview.existing_repo ? t.init.branchHintEmptyRepo : t.init.branchHint}
          value={base}
          spellCheck={false}
          placeholder={folder?.base_branch}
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
