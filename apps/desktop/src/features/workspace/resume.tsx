// Resume and restart interrupted agents (spec 0020).

import { engine } from "../../engine/client.ts";
import { strings } from "../../strings.ts";
import { Banner, Button, toast, toastError } from "../../ui/index.ts";
import { useWorkStore } from "../work/store.ts";

const t = strings.work.resume;

export async function resumeWorkspace(id: string): Promise<void> {
  try {
    await engine.call("workspace.resume", { workspace_id: id });
    toast(t.resumed, "success");
  } catch (e) {
    toastError(t.resume, e);
  }
}

export async function restartWorkspace(id: string): Promise<void> {
  try {
    await engine.call("workspace.restart", { workspace_id: id });
    toast(t.restarted, "success");
  } catch (e) {
    toastError(t.restart, e);
  }
}

/** The board banner when agents were interrupted (spec 0020, AC-4). */
export function InterruptedBanner() {
  const count = useWorkStore(
    (s) => Object.values(s.workspaces).filter((w) => w.state === "ready" && w.status === "lost").length,
  );
  if (count === 0) return null;
  return (
    <div style={{ marginBottom: "var(--sy-space-4)" }}>
      <Banner
        tone="warning"
        action={
          <Button
            size="sm"
            variant="primary"
            onClick={() => {
              engine
                .call("workspace.resume_all", {})
                .then((r) => {
                  toast(t.allDone(r.resumed, r.restarted), r.failed.length ? "danger" : "success");
                })
                .catch((e: unknown) => {
                  toastError(t.resumeAll, e);
                });
            }}
          >
            {t.resumeAll}
          </Button>
        }
      >
        {t.banner(count)}
      </Banner>
    </div>
  );
}
