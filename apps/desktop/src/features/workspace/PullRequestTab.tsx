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
  EmptyState,
  Icon,
  IconButton,
  Spinner,
  StatusBadge,
  StatusMark,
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

  if (!status || !ws) return <EmptyState icon={<Spinner />} title={strings.ui.common.loading} />;
  const pr = status.pull_request;
  const remote = status.remotes.find((r) => r.name === "origin")?.name ?? status.remotes[0]?.name ?? "origin";
  const open = ws.state === "ready";
  const push = async () => {
    const ok = await confirm({ title: t.pushTitle, body: t.pushBody(ws.branch, remote), confirmLabel: t.push });
    if (!ok) return;
    await engine.call("pr.push", { workspace_id: workspaceId, remote, confirm: true });
    toast(t.pushed, "success");
    load();
  };

  return (
    <div className="sy-screen-body">
      <div className="sy-page">
        {!status.gh_installed && <Banner tone="info">{t.ghMissing}</Banner>}
        {status.gh_installed && !status.gh_signed_in && <Banner tone="warning">{t.ghSignedOut}</Banner>}

        {pr && (
          <section className="sy-group" aria-labelledby="pr-title">
            <div className="sy-row">
              <h2 id="pr-title" className="sy-spacer sy-wrap sy-selectable">
                {pr.title} <span className="sy-faint">#{pr.number}</span>
              </h2>
              <StatusBadge
                status={pr.state === "merged" ? "merged" : pr.state === "closed" ? "stopped" : "idle"}
                label={(t.state as Record<string, string>)[pr.state] ?? pr.state}
              />
              <IconButton
                label={t.refresh}
                icon={<Icon.Restart />}
                disabled={busy !== null}
                onClick={() =>
                  void run(t.refresh, async () => {
                    setStatus(await engine.call("pr.refresh", { workspace_id: workspaceId }));
                  })
                }
              />
              <Button
                icon={<Icon.External />}
                onClick={() => {
                  openExternal(pr.url);
                }}
              >
                {t.view}
              </Button>
            </div>
            <div className="sy-group-rows">
              {pr.checks.length === 0 && <p className="sy-faint">{t.noChecks}</p>}
              {pr.checks.map((c) => (
                <div key={c.name} className="sy-item">
                  <StatusMark
                    status={checkStatus(c.status)}
                    label={(t.check as Record<string, string>)[c.status] ?? c.status}
                  />
                  <span className="sy-item-main sy-wrap">{c.name}</span>
                  {c.url && (
                    <Button
                      size="sm"
                      variant="ghost"
                      icon={<Icon.External size={14} />}
                      onClick={() => {
                        if (c.url) openExternal(c.url);
                      }}
                    >
                      {t.log}
                    </Button>
                  )}
                  {c.status === "fail" && open && (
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
                </div>
              ))}
            </div>
          </section>
        )}

        {open && status.dirty && (
          <section className="sy-group" aria-labelledby="pr-commit">
            <h2 id="pr-commit">{t.commit}</h2>
            <p className="sy-muted">{t.uncommitted}</p>
            <div className="sy-row sy-group-field">
              <input
                className="sy-input"
                aria-label={t.commitMessage}
                placeholder={t.commitMessage}
                autoComplete="off"
                value={message}
                onChange={(e) => {
                  setMessage(e.target.value);
                }}
              />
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
          </section>
        )}

        {open && pr && (
          <div className="sy-row">
            <span className="sy-muted sy-spacer">{t.ahead(status.commits_ahead)}</span>
            <Button disabled={busy !== null || status.remotes.length === 0} onClick={() => void run(t.push, push)}>
              {t.push}
            </Button>
          </div>
        )}

        {open && !pr && (
          <section className="sy-group" aria-labelledby="pr-new">
            <div className="sy-row">
              <h2 id="pr-new" className="sy-spacer">
                {t.create}
              </h2>
              <Button
                size="sm"
                icon={<Icon.Agent size={14} />}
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
            <p className="sy-muted">{status.remotes.length === 0 ? t.noRemote : t.ahead(status.commits_ahead)}</p>
            <div className="sy-stack sy-group-field">
              <TextField
                label={t.title}
                value={title}
                onChange={(e) => {
                  setTitle(e.target.value);
                }}
              />
              <TextArea
                label={t.body}
                rows={8}
                value={body}
                onChange={(e) => {
                  setBody(e.target.value);
                }}
              />
              <div className="sy-row">
                <Checkbox
                  label={t.asDraft}
                  checked={draft}
                  onChange={(e) => {
                    setDraft(e.target.checked);
                  }}
                />
                <span className="sy-spacer" />
                <Button disabled={busy !== null || status.remotes.length === 0} onClick={() => void run(t.push, push)}>
                  {t.push}
                </Button>
                {status.gh_installed && status.gh_signed_in ? (
                  <Button
                    variant="primary"
                    disabled={busy !== null || !title.trim() || status.remotes.length === 0}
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
            </div>
          </section>
        )}
      </div>
    </div>
  );
}
