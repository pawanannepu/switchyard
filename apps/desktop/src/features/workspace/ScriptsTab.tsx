// The workspace's run scripts (spec 0012, AC-4, AC-6): start, stop, watch.

import { useCallback, useEffect, useState } from "react";
import type { ScriptsResult } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { strings } from "../../strings.ts";
import { Button, EmptyState, Icon, Spinner, toast, toastError } from "../../ui/index.ts";
import { useWorkStore } from "../work/store.ts";
import { TerminalPane } from "./TerminalPane.tsx";

const t = strings.work.scripts;

export function ScriptsTab({ workspaceId }: { workspaceId: string }) {
  const stamp = useWorkStore((s) => s.workspaces[workspaceId]?.live_run_id ?? "");
  const [scripts, setScripts] = useState<ScriptsResult | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [tick, setTick] = useState(0);

  const reload = useCallback(() => {
    setTick((n) => n + 1);
  }, []);

  useEffect(() => {
    let alive = true;
    engine
      .call("workspace.scripts", { workspace_id: workspaceId })
      .then((r) => {
        if (alive) setScripts(r);
      })
      .catch(() => {});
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

  if (!scripts) return <Spinner />;
  if (scripts.run.length === 0)
    return <EmptyState icon={<Icon.Terminal size={28} />} title={t.none} body={t.noneBody} />;

  const current = scripts.run.find((s) => s.name === selected) ?? scripts.run.find((s) => s.run_id) ?? null;

  const start = async (name: string) => {
    try {
      await engine.call("workspace.run_script", { workspace_id: workspaceId, name });
      toast(t.started(name));
      setSelected(name);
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

  return (
    <div className="sy-row" style={{ flex: 1, minHeight: 0, alignItems: "stretch", gap: 0 }}>
      <ul
        className="sy-listbox"
        style={{
          width: 260,
          borderRight: "1px solid var(--sy-border)",
          overflow: "auto",
          background: "var(--sy-surface)",
        }}
        aria-label={t.run}
      >
        {scripts.run.map((s) => (
          <li
            key={s.name}
            className="sy-option"
            aria-current={current?.name === s.name}
            style={{ alignItems: "flex-start", flexDirection: "column", gap: 4 }}
          >
            <button
              type="button"
              className="sy-button"
              data-variant="ghost"
              style={{ justifyContent: "flex-start", width: "100%", padding: 0, height: "auto" }}
              onClick={() => {
                setSelected(s.name);
              }}
            >
              <strong>{s.name}</strong>
              {s.run_id && (
                <span className="sy-status" data-tone="running">
                  {t.running}
                </span>
              )}
            </button>
            <code className="sy-faint sy-truncate" style={{ maxWidth: "100%" }}>
              {s.command}
            </code>
            {s.run_id ? (
              <Button size="sm" icon={<Icon.Stop />} onClick={() => void stop(s.run_id ?? "")}>
                {t.stop}
              </Button>
            ) : (
              <Button size="sm" icon={<Icon.Play />} onClick={() => void start(s.name)}>
                {t.start}
              </Button>
            )}
          </li>
        ))}
      </ul>
      <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column" }}>
        {current?.run_id ? (
          <TerminalPane
            key={current.run_id}
            runId={current.run_id}
            live
            logBytes={0}
            label={`${t.title}: ${current.name}`}
          />
        ) : (
          <EmptyState title={t.pick} />
        )}
      </div>
    </div>
  );
}
