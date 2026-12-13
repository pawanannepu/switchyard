// The last things an agent did before it asked, so a request makes sense
// without opening its terminal (spec 0033).

import { useEffect, useState } from "react";
import { engine } from "../../engine/client.ts";
import { log } from "../../log.ts";
import { strings } from "../../strings.ts";
import { Timeline } from "../workspace/TimelineList.tsx";
import { timeline, type TimelineItem } from "../workspace/timeline.ts";

const SHOWN = 5;

/** What was said and done before a request, or lately when there is none. */
export function before(items: readonly TimelineItem[], approvalId: string | null): TimelineItem[] {
  const at = items.findIndex((i) => i.kind === "request" && i.approvalId === approvalId);
  return items
    .slice(0, at < 0 ? items.length : at)
    .filter((i) => i.kind !== "created" && i.kind !== "started")
    .slice(-SHOWN);
}

export function LedUp({
  workspaceId,
  approvalId,
  agent,
}: {
  workspaceId: string;
  approvalId: string | null;
  agent: { id: string; name: string };
}) {
  const [items, setItems] = useState<TimelineItem[]>([]);
  useEffect(() => {
    let current = true;
    engine
      .call("event.since", {
        cursor: 0,
        before: Number.MAX_SAFE_INTEGER,
        workspace_id: workspaceId,
        limit: 100,
      })
      .then((r) => {
        if (current) setItems(before(timeline(r.events), approvalId));
      })
      .catch((e: unknown) => {
        log.warn("could not read what led up to a request", e);
      });
    return () => {
      current = false;
    };
  }, [workspaceId, approvalId]);
  if (items.length === 0) return null;
  return (
    <section className="sy-led-up" aria-labelledby="led-up">
      <h3 id="led-up" className="sy-section-title">
        {strings.approvals.before}
      </h3>
      <Timeline items={items} agent={agent} />
    </section>
  );
}
