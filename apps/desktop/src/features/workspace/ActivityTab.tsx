// Everything that happened in a workspace, the newest at the end (spec 0025,
// AC-4; spec 0033): what you and the agent said, what it ran and changed,
// what it asked and what you answered.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { Event } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { useEngineStore } from "../../engine/store.ts";
import { strings } from "../../strings.ts";
import { Button, EmptyState, Icon, Segmented, Spinner } from "../../ui/index.ts";
import { errorText } from "../work/errors.ts";
import { agentName, useWorkStore } from "../work/store.ts";
import { Timeline } from "./TimelineList.tsx";
import { matches, timeline, type TimelineFilter } from "./timeline.ts";

const t = strings.work.activity;
const PAGE = 300;
/** News comes in bursts; one look covers them. */
const SETTLE_MS = 150;
/** This near its end (px), the list stays at its end. */
const NEAR = 60;

const FILTERS: TimelineFilter[] = ["all", "talk", "commands", "files", "requests"];

export function ActivityTab({ workspaceId }: { workspaceId: string }) {
  const agentId = useWorkStore((s) => s.workspaces[workspaceId]?.agent_id ?? "");
  const name = useWorkStore((s) => agentName(s.agents, agentId));
  const connections = useEngineStore((s) => s.connections);
  const [events, setEvents] = useState<Event[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [earlier, setEarlier] = useState(false);
  const [filter, setFilter] = useState<TimelineFilter>("all");
  const [atEnd, setAtEnd] = useState(true);
  const list = useRef<HTMLDivElement>(null);
  /** The list's height before older items went in above what you read. */
  const keep = useRef<number | null>(null);
  const last = events?.at(-1)?.id ?? 0;

  const newest = useCallback(
    () =>
      engine
        .call("event.since", {
          cursor: 0,
          before: Number.MAX_SAFE_INTEGER,
          workspace_id: workspaceId,
          limit: PAGE,
        })
        .then((r) => {
          setEvents(r.events);
          setEarlier(r.has_more);
          setError(null);
        }),
    [workspaceId],
  );
  useEffect(() => {
    newest().catch((e: unknown) => {
      setError(errorText(e));
    });
  }, [newest, connections]);

  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const look = () => {
      clearTimeout(timer);
      timer = setTimeout(() => {
        engine
          .call("event.since", { cursor: last, workspace_id: workspaceId, limit: 500 })
          .then((r) => {
            if (r.events.length === 0) return;
            setEvents((known) => [...(known ?? []).filter((e) => e.id < (r.events[0]?.id ?? 0)), ...r.events]);
          })
          .catch(() => {});
      }, SETTLE_MS);
    };
    const offs = [
      engine.on("workspace.changed", ({ workspace }) => {
        if (workspace.id === workspaceId) look();
      }),
      engine.on("run.status", ({ workspace_id }) => {
        if (workspace_id === workspaceId) look();
      }),
    ];
    return () => {
      clearTimeout(timer);
      for (const off of offs) off();
    };
  }, [workspaceId, last]);

  const showEarlier = async () => {
    const first = events?.[0];
    if (!first) return;
    try {
      const r = await engine.call("event.since", {
        cursor: 0,
        before: first.id,
        workspace_id: workspaceId,
        limit: PAGE,
      });
      keep.current = list.current ? list.current.scrollHeight - list.current.scrollTop : null;
      setEvents((known) => [...r.events, ...(known ?? [])]);
      setEarlier(r.has_more);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const items = useMemo(() => timeline(events ?? []).filter((i) => matches(i, filter)), [events, filter]);

  // Stay at the end while you are there; keep your place when older ones arrive.
  useLayoutEffect(() => {
    const el = list.current;
    if (!el) return;
    if (keep.current !== null) {
      el.scrollTop = el.scrollHeight - keep.current;
      keep.current = null;
    } else if (atEnd) {
      el.scrollTop = el.scrollHeight;
    }
    // Only when the items change: scrolling is yours.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [items]);

  if (events === null) {
    return error ? (
      <EmptyState icon={<Icon.Alert size={28} />} title={t.failed} body={error} />
    ) : (
      <EmptyState icon={<Spinner />} title={strings.ui.common.loading} />
    );
  }
  return (
    <div className="sy-activity">
      <div className="sy-activity-bar">
        <Segmented
          label={t.show}
          selected={filter}
          onSelect={setFilter}
          segments={FILTERS.map((id) => ({ id, label: t.kinds[id] }))}
        />
      </div>
      <div
        ref={list}
        className="sy-activity-scroll"
        // Scrolls with the arrow keys, like any page.
        // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
        tabIndex={0}
        role="region"
        aria-label={t.list}
        onScroll={(e) => {
          const el = e.currentTarget;
          setAtEnd(el.scrollHeight - el.scrollTop - el.clientHeight < NEAR);
        }}
      >
        {earlier && (
          <div className="sy-timeline-day">
            <Button size="sm" onClick={() => void showEarlier()}>
              {t.earlier}
            </Button>
          </div>
        )}
        {items.length === 0 ? (
          <EmptyState
            icon={<Icon.Clock size={28} />}
            title={filter === "all" ? t.empty : t.nothingLike}
            body={filter === "all" ? t.emptyBody : undefined}
          />
        ) : (
          <Timeline items={items} agent={{ id: agentId, name }} />
        )}
      </div>
    </div>
  );
}
