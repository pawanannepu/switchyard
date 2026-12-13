// What's at a chosen folder, and setting it up when it has no commits yet: it
// isn't a git repository, or is an empty one (spec 0007, AC-14). Shared by Add project and first run setup.

import { useEffect, useState } from "react";
import type { Project, ProjectAddParams, ProjectInitPreview, ProjectInspectResult } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { inTauri, pickFolder } from "../../engine/host.ts";
import { strings } from "../../strings.ts";
import { Banner, Button, Checkbox, Icon, TextField } from "../../ui/index.ts";
import { errorText, hasCode } from "./errors.ts";
import { useWorkStore } from "./store.ts";

const t = strings.work.projects.init;
/** Wait for a pause in typing before looking at the folder. */
const SETTLE_MS = 300;

export type FolderState =
  | { status: "empty" | "checking" }
  | { status: "found"; folder: ProjectInspectResult }
  /** `error` is null when the engine couldn't look; adding still says why it fails. */
  | { status: "failed"; error: string | null };

/** Look at a folder through the engine, again whenever `path` changes or `recheck` runs. */
export function useFolder(path: string): { state: FolderState; recheck: () => void } {
  const wanted = path.trim();
  const [round, setRound] = useState(0);
  const key = `${String(round)}:${wanted}`;
  const [result, setResult] = useState<{ key: string; state: FolderState } | null>(null);

  useEffect(() => {
    if (!wanted) return;
    let current = true;
    const settle = (state: FolderState) => {
      if (current) setResult({ key, state });
    };
    const timer = setTimeout(() => {
      engine.call("project.inspect", { path: wanted }).then(
        (folder) => {
          settle({ status: "found", folder });
        },
        (e: unknown) => {
          const aboutFolder = hasCode(e, "NotAGitRepo") || hasCode(e, "GitFailed") || hasCode(e, "InvalidParams");
          settle({ status: "failed", error: aboutFolder ? errorText(e) : null });
        },
      );
    }, SETTLE_MS);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [key, wanted]);

  const state: FolderState = !wanted
    ? { status: "empty" }
    : result?.key === key
      ? result.state
      : { status: "checking" };
  return {
    state,
    recheck: () => {
      setRound((r) => r + 1);
    },
  };
}

/** Choose a folder, or type its path. `data-start` marks where focus belongs. */
export function FolderField({
  path,
  state,
  onChange,
}: {
  path: string;
  state: FolderState;
  onChange: (path: string) => void;
}) {
  const p = strings.work.projects;
  return (
    <div className="sy-folder">
      <TextField
        label={p.path}
        hint={state.status === "checking" ? p.checking : p.pathHint}
        error={state.status === "failed" ? state.error : null}
        value={path}
        placeholder={p.pathExample}
        spellCheck={false}
        autoComplete="off"
        {...(inTauri ? {} : { "data-start": true })}
        onChange={(e) => {
          onChange(e.target.value);
        }}
      />
      {inTauri && (
        <Button
          data-start
          icon={<Icon.Folder />}
          onClick={() => {
            void pickFolder(p.addTitle).then((chosen) => {
              if (chosen) onChange(chosen);
            });
          }}
        >
          {p.choose}
        </Button>
      )}
    </div>
  );
}

export interface InitChoice {
  message: string;
  ignoreSuggested: boolean;
}

/** The choices to start from; the user can change both. */
export const INIT_DEFAULTS: InitChoice = { message: t.messageDefault, ignoreSuggested: true };

/** `project.add`'s `init` for these choices. */
export function initParams(choice: InitChoice): NonNullable<ProjectAddParams["init"]> {
  const message = choice.message.trim();
  return { ...(message ? { message } : {}), ignore_suggested: choice.ignoreSuggested };
}

/** The add button's label for what adding this folder does. */
export function addLabel(preview: ProjectInitPreview | null | undefined): string {
  if (!preview) return strings.work.projects.add;
  return preview.existing_repo ? t.addEmptyRepo : t.add;
}

/** The setup a folder with no commits needs. Show it only for a folder with a preview. */
export function InitFields({
  path,
  preview,
  choice,
  onChange,
}: {
  /** The folder that gets the commit: the repository's top level when it is one. */
  path: string;
  preview: ProjectInitPreview;
  choice: InitChoice;
  onChange: (choice: InitChoice) => void;
}) {
  const ignored = preview.ignores.reduce((sum, i) => sum + i.files, 0);
  const committed = preview.files - (choice.ignoreSuggested ? ignored : 0);
  return (
    <>
      <Banner>{preview.existing_repo ? t.explainEmptyRepo(path, committed) : t.explain(committed)}</Banner>
      {preview.nested_repos.length > 0 && <Banner tone="warning">{t.nested(preview.nested_repos)}</Banner>}
      {ignored > 0 && (
        <Checkbox
          label={t.ignore(
            preview.ignores.map((i) => i.pattern),
            ignored,
          )}
          checked={choice.ignoreSuggested}
          onChange={(e) => {
            onChange({ ...choice, ignoreSuggested: e.target.checked });
          }}
        />
      )}
      <TextField
        label={t.message}
        value={choice.message}
        onChange={(e) => {
          onChange({ ...choice, message: e.target.value });
        }}
      />
    </>
  );
}

/** Put a project the engine just added in the store. */
export function storeProject(project: Project): void {
  useWorkStore.setState((s) => ({
    projects: { ...s.projects, [project.id]: project },
    projectOrder: s.projectOrder.includes(project.id) ? s.projectOrder : [...s.projectOrder, project.id],
  }));
}
