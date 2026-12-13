// Pending approvals across every agent (spec 0011).

import { create } from "zustand";
import type { Approval } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { useEngineStore } from "../../engine/store.ts";
import { log } from "../../log.ts";

interface ApprovalState {
  pending: Record<string, Approval>;
}

export const useApprovals = create<ApprovalState>(() => ({ pending: {} }));

function without(pending: Record<string, Approval>, id: string): Record<string, Approval> {
  return Object.fromEntries(Object.entries(pending).filter(([key]) => key !== id));
}

export async function loadApprovals(): Promise<void> {
  const all: Approval[] = [];
  let after: { requested_at: number; id: string } | undefined;
  for (let page = 0; page < 20; page += 1) {
    const r = await engine.call("approval.list", { status: "pending", limit: 100, ...(after ? { after } : {}) });
    all.push(...r.approvals);
    if (!r.has_more || !r.next) break;
    after = r.next;
  }
  useApprovals.setState({ pending: Object.fromEntries(all.map((a) => [a.id, a])) });
}

engine.on("approval.requested", ({ approval }) => {
  useApprovals.setState((s) => ({ pending: { ...s.pending, [approval.id]: approval } }));
});
engine.on("approval.decided", ({ approval }) => {
  useApprovals.setState((s) => ({ pending: without(s.pending, approval.id) }));
});

let wasConnected = false;
useEngineStore.subscribe((state) => {
  const connected = state.connection?.state === "connected";
  if (connected && !wasConnected) {
    loadApprovals().catch((e: unknown) => {
      log.warn("loading approvals failed", e);
    });
  }
  wasConnected = connected;
});

/** Pending approvals, oldest first. */
export function sortedPending(pending: Record<string, Approval>): Approval[] {
  return Object.values(pending).sort((a, b) => a.requested_at - b.requested_at || a.id.localeCompare(b.id));
}

/** Your answer to a request. */
export interface Answer {
  approve: boolean;
  /** Also allow what the request says "always" covers. */
  always?: boolean;
  /** One list per question. */
  answers?: string[][];
  message?: string;
}

/** Answer one approval. */
export async function respond(id: string, { approve, always, answers, message }: Answer): Promise<void> {
  await engine.call("approval.respond", {
    approval_id: id,
    decision: approve ? "approve" : "deny",
    ...(always ? { always } : {}),
    ...(answers ? { answers } : {}),
    ...(message?.trim() ? { message: message.trim() } : {}),
  });
  useApprovals.setState((s) => ({ pending: without(s.pending, id) }));
}
