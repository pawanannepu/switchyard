// Safe auto update (spec 0029): check, install, restart, through the app host.

import { invoke } from "@tauri-apps/api/core";
import { useEffect } from "react";
import { create } from "zustand";
import { inTauri } from "../../engine/host.ts";
import { isBoolean } from "../../engine/guards.ts";
import { saveSetting, useSetting } from "../../engine/settings.ts";
import { strings } from "../../strings.ts";
import { Banner, Button, Switch, confirm, toastError } from "../../ui/index.ts";

const t = strings.work.updates;
const SETTING = "updates.check";
const EVERY_MS = 6 * 60 * 60 * 1000;

interface Available {
  version: string;
  notes?: string | null;
}

interface UpdateState {
  phase: "idle" | "checking" | "current" | "available" | "installing" | "installed";
  update: Available | null;
}

const useUpdates = create<UpdateState>(() => ({ phase: "idle", update: null }));

export async function checkForUpdate(): Promise<void> {
  if (!inTauri) return;
  useUpdates.setState({ phase: "checking" });
  try {
    const update = await invoke<Available | null>("update_check");
    useUpdates.setState(update ? { phase: "available", update } : { phase: "current", update: null });
  } catch (e) {
    useUpdates.setState({ phase: "idle" });
    throw e;
  }
}

async function install(): Promise<void> {
  useUpdates.setState({ phase: "installing" });
  try {
    await invoke("update_install");
    useUpdates.setState({ phase: "installed" });
  } catch (e) {
    useUpdates.setState({ phase: "available" });
    toastError(t.install, e);
  }
}

async function restart(): Promise<void> {
  try {
    await invoke("update_restart", { force: false });
  } catch (e) {
    const match = /agents_running:(\d+)/.exec(String(e));
    if (!match) {
      toastError(t.restart, e);
      return;
    }
    const ok = await confirm({
      title: t.restartTitle,
      body: t.restartBody(Number(match[1])),
      confirmLabel: t.restartAnyway,
    });
    if (ok)
      await invoke("update_restart", { force: true }).catch((err: unknown) => {
        toastError(t.restart, err);
      });
  }
}

/** Checks on start and every six hours while enabled (AC-4). */
export function UpdateBanner() {
  const enabled = useSetting(SETTING, isBoolean);
  const phase = useUpdates((s) => s.phase);
  const update = useUpdates((s) => s.update);
  useEffect(() => {
    if (!inTauri || enabled === false || enabled === undefined) return;
    void checkForUpdate().catch(() => {});
    const id = setInterval(() => void checkForUpdate().catch(() => {}), EVERY_MS);
    return () => {
      clearInterval(id);
    };
  }, [enabled]);
  if (!update || (phase !== "available" && phase !== "installing" && phase !== "installed")) return null;
  return (
    <div style={{ padding: "var(--sy-space-2) var(--sy-space-4) 0" }}>
      <Banner
        tone="info"
        action={
          phase === "installed" ? (
            <Button size="sm" variant="primary" onClick={() => void restart()}>
              {t.restart}
            </Button>
          ) : (
            <Button size="sm" variant="primary" disabled={phase === "installing"} onClick={() => void install()}>
              {phase === "installing" ? t.installing : t.install}
            </Button>
          )
        }
      >
        {phase === "installed" ? t.installed(update.version) : t.available(update.version)}
      </Banner>
    </div>
  );
}

export function UpdateSettings() {
  const enabled = useSetting(SETTING, isBoolean);
  const phase = useUpdates((s) => s.phase);
  return (
    <section className="sy-stack" aria-labelledby="settings-updates">
      <h2 id="settings-updates">{t.heading}</h2>
      {!inTauri ? (
        <p className="sy-muted">{t.unavailable}</p>
      ) : (
        <>
          <p className="sy-muted">{t.verified}</p>
          <Switch
            label={t.auto}
            checked={enabled !== false}
            onChange={(v) => {
              saveSetting(SETTING, v).catch((e: unknown) => {
                toastError(t.auto, e);
              });
            }}
          />
          <div className="sy-row">
            <Button
              disabled={phase === "checking"}
              onClick={() =>
                void checkForUpdate().catch((e: unknown) => {
                  toastError(t.check, e);
                })
              }
            >
              {phase === "checking" ? t.checking : t.check}
            </Button>
            {phase === "current" && <span className="sy-muted">{t.current}</span>}
          </div>
        </>
      )}
    </section>
  );
}
