// History (spec 0025): search every task and its conversation, reopen,
// archive, restore, delete.

import { useNavigate } from "@tanstack/react-router";
import { useEffect, useState, type ReactNode } from "react";
import type { TaskHitInfo } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { formatRelative } from "../../i18n/format.ts";
import { strings } from "../../strings.ts";
import { Button, EmptyState, Icon, Spinner, Switch, TextField, confirm, toast, toastError } from "../../ui/index.ts";
import { loadWorkspaces, useWorkStore } from "../work/store.ts";

const t = strings.work.history;

/** A snippet with its `[match]` marks as <mark>, all as text. */
function Snippet({ text }: { text: string }) {
  const parts: ReactNode[] = [];
  const re = /\[([^\]]*)\]/g;
  let last = 0;
  let m: RegExpExecArray | null;
  let i = 0;
  while ((m = re.exec(text)) !== null) {
    parts.push(text.slice(last, m.index));
    parts.push(<mark key={i++}>{m[1]}</mark>);
    last = m.index + m[0].length;
  }
  parts.push(text.slice(last));
  return (
    <p className="sy-muted" style={{ whiteSpace: "pre-wrap" }}>
      {parts}
    </p>
  );
}

export function HistoryScreen() {
  const navigate = useNavigate();
  const [query, setQuery] = useState("");
  const [archived, setArchived] = useState(false);
  const [hits, setHits] = useState<TaskHitInfo[] | null>(null);
  const [tick, setTick] = useState(0);

  useEffect(() => {
    let alive = true;
    const timer = setTimeout(() => {
      engine
        .call("history.search", { ...(query.trim() ? { query } : {}), include_archived: archived, limit: 100 })
        .then((r) => {
          if (alive) setHits(r.hits);
        })
        .catch((e: unknown) => {
          toastError(t.title, e);
        });
    }, 180);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, [query, archived, tick]);

  const open = async (hit: TaskHitInfo) => {
    if (hit.workspaces > 1) {
      void navigate({ to: "/task/$taskId", params: { taskId: hit.task.id } });
      return;
    }
    if (!useWorkStore.getState().showClosed) {
      useWorkStore.setState({ showClosed: true });
      await loadWorkspaces();
    }
    const ws = Object.values(useWorkStore.getState().workspaces).find((w) => w.task_id === hit.task.id);
    if (ws) void navigate({ to: "/workspace/$workspaceId", params: { workspaceId: ws.id } });
    else void navigate({ to: "/task/$taskId", params: { taskId: hit.task.id } });
  };

  const act = async (label: string, f: () => Promise<unknown>, done: string) => {
    try {
      await f();
      toast(done, "success");
      setTick((n) => n + 1);
    } catch (e) {
      toastError(label, e);
    }
  };

  return (
    <div className="sy-screen">
      <header className="sy-screen-header">
        <h1>{t.title}</h1>
        <span className="sy-spacer" />
        <Switch label={t.showArchived} checked={archived} onChange={setArchived} />
      </header>
      <div className="sy-screen-body">
        <div className="sy-content sy-stack">
          <TextField
            label={t.search}
            hideLabel
            type="search"
            placeholder={t.placeholder}
            value={query}
            // eslint-disable-next-line jsx-a11y/no-autofocus
            autoFocus
            onChange={(e) => {
              setQuery(e.target.value);
            }}
          />
          {hits === null ? (
            <Spinner />
          ) : hits.length === 0 ? (
            <EmptyState icon={<Icon.History size={28} />} title={t.none} body={t.noneBody} />
          ) : (
            <ul className="sy-stack" style={{ listStyle: "none", padding: 0, margin: 0 }}>
              {hits.map((h) => (
                <li
                  key={h.task.id}
                  className="sy-card sy-stack"
                  style={{ padding: "var(--sy-space-3) var(--sy-space-4)", gap: "var(--sy-space-2)" }}
                >
                  <div className="sy-row">
                    <strong style={{ flex: 1 }}>{h.task.title}</strong>
                    {h.task.archived_at != null && <span className="sy-status">{t.archivedBadge}</span>}
                    <span className="sy-faint">
                      {h.project_name} · {formatRelative(h.task.created_at)}
                    </span>
                  </div>
                  {h.snippet && <Snippet text={h.snippet} />}
                  <div className="sy-row">
                    <span className="sy-faint sy-spacer">{t.workspaces(h.open_workspaces, h.workspaces)}</span>
                    <Button size="sm" icon={<Icon.External />} onClick={() => void open(h)}>
                      {t.open}
                    </Button>
                    {h.task.archived_at != null ? (
                      <Button
                        size="sm"
                        onClick={() =>
                          void act(t.restore, () => engine.call("task.unarchive", { task_id: h.task.id }), t.restored)
                        }
                      >
                        {t.restore}
                      </Button>
                    ) : (
                      <Button
                        size="sm"
                        onClick={() =>
                          void act(t.archive, () => engine.call("task.archive", { task_id: h.task.id }), t.archived)
                        }
                      >
                        {t.archive}
                      </Button>
                    )}
                    <Button
                      size="sm"
                      variant="danger"
                      icon={<Icon.Trash />}
                      onClick={() =>
                        void (async () => {
                          const ok = await confirm({
                            title: t.deleteTitle(h.task.title),
                            body: t.deleteBody,
                            confirmLabel: t.delete,
                            danger: true,
                            typeToConfirm: "delete",
                          });
                          if (ok)
                            await act(
                              t.delete,
                              () => engine.call("task.delete", { task_id: h.task.id, confirm: true }),
                              t.deleted,
                            );
                        })()
                      }
                    >
                      {t.delete}
                    </Button>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </div>
  );
}
