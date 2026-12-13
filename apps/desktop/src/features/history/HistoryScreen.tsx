// History (spec 0025): search every task and its conversation, reopen,
// archive, restore, delete.

import { useNavigate } from "@tanstack/react-router";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { TaskHitInfo } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { formatDateTime, formatDay, formatTime } from "../../i18n/format.ts";
import { Toolbar } from "../../shell/Toolbar.tsx";
import { strings } from "../../strings.ts";
import {
  EmptyState,
  Icon,
  MenuButton,
  SelectControl,
  Spinner,
  StatusMark,
  Switch,
  confirm,
  contextMenu,
  toast,
  toastError,
  type MenuItem,
} from "../../ui/index.ts";
import { loadWorkspaces, useWorkStore } from "../work/store.ts";
import { Marked } from "./Marked.tsx";
import { describeOutcomes, outcomes } from "./outcome.ts";
import "./history.css";

const t = strings.work.history;

/** Titles are searched too, and one found there is above already. */
function repeatsTitle(snippet: string, title: string): boolean {
  return snippet
    .replace(/[[\]…]/g, "")
    .trim()
    .startsWith(title.slice(0, 40));
}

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
  return <span className="sy-history-snippet">{parts}</span>;
}

export function HistoryScreen() {
  const navigate = useNavigate();
  const [query, setQuery] = useState("");
  const [archived, setArchived] = useState(false);
  const [projectId, setProjectId] = useState("");
  const projects = useWorkStore((s) => s.projects);
  const projectOrder = useWorkStore((s) => s.projectOrder);
  const workspaces = useWorkStore((s) => s.workspaces);
  const [hits, setHits] = useState<TaskHitInfo[] | null>(null);
  const [tick, setTick] = useState(0);
  const search = useRef<HTMLInputElement>(null);
  useEffect(() => {
    search.current?.focus();
  }, []);

  useEffect(() => {
    let alive = true;
    const timer = setTimeout(() => {
      engine
        .call("history.search", {
          ...(query.trim() ? { query } : {}),
          ...(projectId ? { project_id: projectId } : {}),
          include_archived: archived,
          limit: 100,
        })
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
  }, [query, projectId, archived, tick]);

  // A task merged or discarded meanwhile says so.
  useEffect(
    () =>
      engine.on("workspace.changed", ({ workspace }) => {
        if (workspace.state === "merged" || workspace.state === "discarded") setTick((n) => n + 1);
      }),
    [],
  );
  const became = useMemo(() => {
    const known = Object.values(workspaces);
    return new Map((hits ?? []).map((h) => [h.task.id, outcomes(h, known)]));
  }, [hits, workspaces]);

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

  const remove = async (hit: TaskHitInfo) => {
    const ok = await confirm({
      title: t.deleteTitle(hit.task.title),
      body: t.deleteBody,
      confirmLabel: t.delete,
      danger: true,
      typeToConfirm: "delete",
    });
    if (!ok) return;
    await act(t.delete, () => engine.call("task.delete", { task_id: hit.task.id, confirm: true }), t.deleted);
  };
  const menu = (hit: TaskHitInfo): MenuItem[] => {
    const params = { task_id: hit.task.id };
    return [
      { id: "open", label: t.open, icon: <Icon.ArrowRight />, onSelect: () => void open(hit) },
      hit.task.archived_at != null
        ? {
            id: "restore",
            label: t.restore,
            icon: <Icon.Restart />,
            onSelect: () => void act(t.restore, () => engine.call("task.unarchive", params), t.restored),
          }
        : {
            id: "archive",
            label: t.archive,
            icon: <Icon.Inbox />,
            onSelect: () => void act(t.archive, () => engine.call("task.archive", params), t.archived),
          },
      {
        id: "delete",
        label: `${t.delete}…`,
        icon: <Icon.Trash />,
        danger: true,
        apart: true,
        onSelect: () => void remove(hit),
      },
    ];
  };

  return (
    <div className="sy-screen">
      <Toolbar title={t.title}>
        {projectOrder.length > 1 && (
          <SelectControl
            aria-label={strings.work.board.filterProject}
            className="sy-history-project"
            value={projectId}
            options={[
              { value: "", label: strings.work.board.allProjects },
              ...projectOrder.map((id) => ({ value: id, label: projects[id]?.name ?? id })),
            ]}
            onChange={(e) => {
              setProjectId(e.target.value);
            }}
          />
        )}
        <Switch label={t.showArchived} checked={archived} onChange={setArchived} />
      </Toolbar>
      <div className="sy-screen-body">
        <div className="sy-history">
          <div className="sy-search">
            <Icon.Search />
            <input
              ref={search}
              type="search"
              aria-label={t.search}
              placeholder={t.placeholder}
              autoComplete="off"
              spellCheck={false}
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
              }}
            />
          </div>
          {hits === null ? (
            <EmptyState icon={<Spinner />} title={strings.ui.common.loading} />
          ) : hits.length === 0 ? (
            <EmptyState icon={<Icon.History size={28} />} title={t.none} body={query ? undefined : t.noneBody} />
          ) : (
            <ul>
              {hits.map((h, i) => {
                const day = formatDay(h.task.created_at);
                const before = hits[i - 1];
                // Found by words, the best match comes first, whatever its day.
                const opens = !query.trim() && (!before || formatDay(before.task.created_at) !== day);
                const statuses = became.get(h.task.id) ?? [];
                return (
                  // The button in the row has the same menu.
                  // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions
                  <li key={h.task.id} onContextMenu={contextMenu(t.menu(h.task.title), () => menu(h))}>
                    {opens && <h2 className="sy-section-title">{day}</h2>}
                    <div className="sy-history-row">
                      <button type="button" className="sy-history-open" onClick={() => void open(h)}>
                        <StatusMark status={statuses[0] ?? "idle"} size={16} />
                        <span className="sy-history-text">
                          <span className="sy-history-title">
                            <span className="sy-truncate">
                              <Marked text={h.task.title} query={query} />
                            </span>
                            {h.task.archived_at != null && <span className="sy-badge">{t.archivedBadge}</span>}
                          </span>
                          {h.snippet && !repeatsTitle(h.snippet, h.task.title) && <Snippet text={h.snippet} />}
                          <span className="sy-faint sy-small">
                            {[
                              describeOutcomes(statuses),
                              h.project_name,
                              // Under its day already, unless it was found by words.
                              query.trim() ? formatDateTime(h.task.created_at) : formatTime(h.task.created_at),
                            ]
                              .filter(Boolean)
                              .join(" · ")}
                          </span>
                        </span>
                      </button>
                      <MenuButton size="sm" label={t.menu(h.task.title)} items={menu(h)} />
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
        </div>
      </div>
    </div>
  );
}
