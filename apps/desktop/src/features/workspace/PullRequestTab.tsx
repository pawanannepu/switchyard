// Commit, push and open a pull request; CI checks (spec 0024).

import { useCallback, useEffect, useState } from "react";
import type { PrStatus } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { openExternal } from "../../engine/host.ts";
import { strings } from "../../strings.ts";
import {
  Banner,
  Button,
  Checkbox,
  Icon,
  Spinner,
  StatusBadge,
  TextArea,
  TextField,
  confirm,
  toast,
  toastError,
} from "../../ui/index.ts";
import { useWorkStore } from "../work/store.ts";

const t = strings.work.pr;

function checkStatus(status: string): "finished" | "failed" | "running" | "stopped" {
  if (status === "pass") return "finished";
  if (status === "fail") return "failed";
  if (status === "pending") return "running";
  return "stopped";
}

export function PullRequestTab({ workspaceId }: { workspaceId: string }) {
  const ws = useWorkStore((s) => s.workspaces[workspaceId]);
  const [status, setStatus] = useState<PrStatus | null>(null);
  const [message, setMessage] = useState(ws?.title ?? "");
  const [title, setTitle] = useState("");
  const [body, setBody] = useState("");
  const [draft, setDraft] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);

  const load = useCallback(() => {
    engine
      .call("pr.get", { workspace_id: workspaceId })
      .then(setStatus)
      .catch((e: unknown) => {
        toastError(t.tab, e);
      });
  }, [workspaceId]);
  useEffect(load, [load]);
  useEffect(
    () =>
      engine.on("pr.changed", ({ pull_request }) => {
        if (pull_request.workspace_id === workspaceId) load();
      }),
    [workspaceId, load],
  );

  const run = async (label: string, f: () => Promise<void>) => {
    setBusy(label);
    try {
      await f();
    } catch (e) {
      toastError(label, e);
    } finally {
      setBusy(null);
    }
  };

  if (!status || !ws) return <Spinner />;
  const pr = status.pull_request;
  const remote = status.remotes.find((r) => r.name === "origin")?.name ?? status.remotes[0]?.name ?? "origin";

  return (
    <div className="sy-screen-body">
      <div className="sy-content sy-stack" style={{ gap: "var(--sy-space-5)" }}>
        {!status.gh_installed && <Banner tone="info">{t.ghMissing}</Banner>}
        {status.gh_installed && !status.gh_signed_in && <Banner tone="warning">{t.ghSignedOut}</Banner>}

        {pr ? (
          <section className="sy-stack" aria-label={t.tab}>
            <div className="sy-row">
              <h2 style={{ flex: 1 }}>
                #{pr.number} {pr.title}
              </h2>
              <StatusBadge
                status={pr.state === "merged" ? "merged" : pr.state === "closed" ? "stopped" : "running"}
                label={(t.state as Record<string, string>)[pr.state] ?? pr.state}
              />
              <Button
                size="sm"
                icon={<Icon.External />}
                onClick={() => {
                  openExternal(pr.url);
                }}
              >
                {t.view}
              </Button>
              <Button
                size="sm"
                icon={<Icon.Restart />}
                disabled={busy !== null}
                onClick={() =>
                  void run(t.refresh, async () => {
                    setStatus(await engine.call("pr.refresh", { workspace_id: workspaceId }));
                  })
                }
              >
                {t.refresh}
              </Button>
            </div>
            <h3>{t.checks}</h3>
            {pr.checks.length === 0 ? (
              <p className="sy-faint">{t.noChecks}</p>
            ) : (
              <table className="sy-table">
                <tbody>
                  {pr.checks.map((c) => (
                    <tr key={c.name}>
                      <td>
                        <StatusBadge status={checkStatus(c.status)} label={c.status} />
                      </td>
                      <td style={{ width: "100%" }}>{c.name}</td>
                      <td className="sy-num">
                        <span className="sy-row" style={{ justifyContent: "flex-end" }}>
                          {c.url && (
                            <Button
                              size="sm"
                              variant="ghost"
                              icon={<Icon.External />}
                              onClick={() => {
                                if (c.url) openExternal(c.url);
                              }}
                            >
                              {t.log}
                            </Button>
                          )}
                          {c.status === "fail" && ws.state === "ready" && (
                            <Button
                              size="sm"
                              variant="primary"
                              disabled={busy !== null}
                              onClick={() =>
                                void run(t.fix, async () => {
                                  await engine.call("pr.fix_check", { workspace_id: workspaceId, check: c.name });
                                  toast(t.fixSent, "success");
                                })
                              }
                            >
                              {t.fix}
                            </Button>
                          )}
                        </span>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </section>
        ) : null}

        {ws.state === "ready" && (
          <section className="sy-stack" aria-label={t.commit}>
            <p className="sy-muted">
              {status.dirty ? t.uncommitted : ""} {t.ahead(status.commits_ahead)}
            </p>
            {status.dirty && (
              <div className="sy-row" style={{ alignItems: "flex-end" }}>
                <div style={{ flex: 1 }}>
                  <TextField
                    label={t.commitMessage}
                    value={message}
                    onChange={(e) => {
                      setMessage(e.target.value);
                    }}
                  />
                </div>
                <Button
                  disabled={!message.trim() || busy !== null}
                  onClick={() =>
                    void run(t.commit, async () => {
                      const r = await engine.call("workspace.commit", { workspace_id: workspaceId, message });
                      toast(r.committed ? t.committed : t.nothing, "success");
                      load();
                    })
                  }
                >
                  {t.commit}
                </Button>
              </div>
            )}
          </section>
        )}

        {ws.state === "ready" && !pr && (
          <section className="sy-stack" aria-label={t.create}>
            <div className="sy-row">
              <Button
                icon={<Icon.Agent />}
                disabled={busy !== null}
                onClick={() =>
                  void run(t.draft, async () => {
                    const d = await engine.call("pr.draft", { workspace_id: workspaceId });
                    setTitle(d.title);
                    setBody(d.body);
                    toast(t.drafted(d.source));
                  })
                }
              >
                {busy === t.draft ? t.drafting : t.draft}
              </Button>
            </div>
            <TextField
              label={t.title}
              value={title}
              onChange={(e) => {
                setTitle(e.target.value);
              }}
            />
            <TextArea
              label={t.body}
              rows={10}
              value={body}
              onChange={(e) => {
                setBody(e.target.value);
              }}
            />
            <Checkbox
              label={t.asDraft}
              checked={draft}
              onChange={(e) => {
                setDraft(e.target.checked);
              }}
            />
            <div className="sy-row">
              <Button
                disabled={busy !== null || status.remotes.length === 0}
                onClick={() =>
                  void run(t.push, async () => {
                    const ok = await confirm({
                      title: t.pushTitle,
                      body: t.pushBody(ws.branch, remote),
                      confirmLabel: t.push,
                    });
                    if (!ok) return;
                    await engine.call("pr.push", { workspace_id: workspaceId, remote, confirm: true });
                    toast(t.pushed, "success");
                    load();
                  })
                }
              >
                {t.push}
              </Button>
              {status.gh_installed && status.gh_signed_in ? (
                <Button
                  variant="primary"
                  disabled={busy !== null || !title.trim()}
                  onClick={() =>
                    void run(t.create, async () => {
                      setStatus(
                        await engine.call("pr.create", { workspace_id: workspaceId, title, body, draft, remote }),
                      );
                      toast(t.created, "success");
                    })
                  }
                >
                  {t.create}
                </Button>
              ) : (
                status.compare_url && (
                  <Button
                    variant="primary"
                    icon={<Icon.External />}
                    onClick={() => {
                      if (status.compare_url) openExternal(status.compare_url);
                    }}
                  >
                    {t.openOnWeb}
                  </Button>
                )
              )}
            </div>
          </section>
        )}
      </div>
    </div>
  );
}
