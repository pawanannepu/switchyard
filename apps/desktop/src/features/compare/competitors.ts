// What to call the agents that work on one task (spec 0019).

import type { AgentInfo, Workspace } from "@switchyard/protocol";
import { agentName } from "../work/store.ts";

/** What to call each: its agent and model, and a number when others are the same. */
export function competitors(
  workspaces: readonly Workspace[],
  agents: readonly AgentInfo[],
): { id: string; name: string; model: string | null }[] {
  const named = workspaces.map((ws) => {
    const { model } = ws.agent_options as { model?: unknown };
    return { id: ws.id, name: agentName(agents, ws.agent_id), model: typeof model === "string" ? model : null };
  });
  return named.map((n, i) => {
    const same = (o: typeof n) => o.name === n.name && o.model === n.model;
    if (named.filter(same).length === 1) return n;
    return { ...n, name: `${n.name} ${String(named.slice(0, i + 1).filter(same).length)}` };
  });
}
