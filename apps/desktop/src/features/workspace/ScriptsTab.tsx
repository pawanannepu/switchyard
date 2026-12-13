// A workspace's run scripts (spec 0012, AC-4; spec 0033): start and stop
// them, and read what one printed, also after it ended.

import { useCallback, useEffect, useMemo, useState } from "react";
import type { RunSummary, ScriptInfo } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { strings } from "../../strings.ts";
import { EmptyState, Icon, IconButton, Spinner, SplitPane, StatusMark, toastError, useRoving } from "../../ui/index.ts";
import { Age } from "../../ui/time.tsx";
import { useWorkStore } from "../work/store.ts";
import { TerminalPane } from "./TerminalPane.tsx";

const t = strings.work.scripts;

/** A script and its newest run here, live or ended. */
interface Script extends ScriptInfo {
  last: RunSummary | undefined;
}

export function ScriptsTab({ workspaceId }: { workspaceId: string }) {
  const stamp = useWorkStore((s) => s.workspaces[workspaceId]?.live_run_id ?? "");
  const [scripts, setScripts] = useState<Script[] | null>(null);
  const [tick, setTick] = useState(0);
  const { active, setActive, onKeyDown } = useRoving(scripts?.length ?? 0, {
    labels: (i) => scripts?.[i]?.name ?? "",
  });

  const reload = useCallback(() => {
    setTick((n) => n + 1);
  }, []);

  useEffect(() => {
    let alive = true;
    const params = { workspace_id: workspaceId };
    Promise.all([engine.call("workspace.scripts", params), engine.call("workspace.get", params)])
      .then(([{ run }, { runs }]) => {
        if (!alive) return;
        const ran = runs.filter((r) => r.kind === "run_script").sort((a, b) => b.queued_at - a.queued_at);
        setScripts(run.map((s) => ({ ...s, last: ran.find((r) => r.script_id === s.name) })));
      })
      .catch((e: unknown) => {
        toastError(t.title, e);
      });
    return () => {
      alive = false;
    };
  }, [workspaceId, stamp, tick]);

  useEffect(
    () =>
      engine.on("run.status", (p) => {
        if (p.workspace_id === workspaceId) reload();
      }),
    [workspaceId, reload],
  );

  const current = useMemo(() => scripts?.[active], [scripts, active]);
  if (!scripts) return <EmptyState icon={<Spinner />} title={strings.ui.common.loading} />;
  if (!current) return <EmptyState icon={<Icon.Play size={28} />} title={t.none} body={t.noneBody} />;

  const start = async (name: string) => {
    try {
      await engine.call("workspace.run_script", { workspace_id: workspaceId, name });
      reload();
    } catch (e) {
      toastError(t.start, e);
    }
  };
  const stop = async (runId: string) => {
    try {
      await engine.call("run.stop", { run_id: runId });
      reload();
    } catch (e) {
      toastError(t.stop, e);
    }
  };
  const shown = current.run_id ?? current.last?.id;

  return (
    <div className="sy-scripts">
      <SplitPane
        name="scripts"
        label={t.listWidth}
        initial={260}
        min={180}
        max={460}
        stacks
        start={
          <ul className="sy-listbox sy-scroll">
            {scripts.map((s, i) => {
              const running = s.run_id != null;
              return (
                <li key={s.name} className="sy-option sy-script" data-active={i === active}>
                  <button
                    type="button"
                    className="sy-script-name"
                    aria-current={i === active}
                    title={s.command}
                    onClick={() => {
                      setActive(i);
                    }}
                    onKeyDown={onKeyDown}
                  >
                    <StatusMark status={running ? "running" : (s.last?.status ?? "idle")} />
                    <span className="sy-truncate">{s.name}</span>
                    <span className="sy-spacer" />
                    {!running && s.last && (
                      <span className="sy-faint sy-small">
                        <Age at={s.last.ended_at ?? s.last.queued_at} />
                      </span>
                    )}
                  </button>
                  {running ? (
                    <IconButton
                      size="sm"
                      label={`${t.stop} ${s.name}`}
                      icon={<Icon.Stop size={14} />}
                      onClick={() => void stop(s.run_id ?? "")}
                    />
                  ) : (
                    <IconButton
                      size="sm"
                      label={`${t.start} ${s.name}`}
                      icon={<Icon.Play size={14} />}
                      onClick={() => {
                        setActive(i);
                        void start(s.name);
                      }}
                    />
                  )}
                </li>
              );
            })}
          </ul>
        }
        end={
          shown ? (
            <TerminalPane
              key={`${shown}-${String(current.run_id != null)}`}
              runId={shown}
              live={current.run_id != null}
              label={`${t.title}: ${current.name}`}
            />
          ) : (
            <EmptyState icon={<Icon.Terminal size={28} />} title={t.neverRan(current.name)} body={current.command} />
          )
        }
      />
    </div>
  );
}
