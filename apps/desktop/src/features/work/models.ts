// Which models each agent says it can use (spec 0014, AC-5). The engine asks
// the agent's own CLI every time; the last answer stays on screen meanwhile.

import { useEffect } from "react";
import { create } from "zustand";
import type { AgentModelsResult } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { errorText } from "./errors.ts";

export interface ModelsEntry {
  loading: boolean;
  /** The agent's last answer. */
  answer: AgentModelsResult | null;
  /** Why the engine couldn't ask. */
  error: string | null;
}

const ASKING: ModelsEntry = { loading: true, answer: null, error: null };

const useModelsStore = create<{ entries: Record<string, ModelsEntry> }>(() => ({ entries: {} }));

// A project's variables can change what an agent may use, so each has its own answer.
const keyOf = (agentId: string, projectId: string) => `${agentId} ${projectId}`;

/** Whether text can be a model's name: none has a space, so text with one is only a search. */
export function isModelName(text: string): boolean {
  return !/\s/.test(text.trim());
}

/** Ask the agent for its models, unless that is already under way. */
export async function loadModels(agentId: string, projectId: string): Promise<void> {
  const key = keyOf(agentId, projectId);
  const last = useModelsStore.getState().entries[key];
  if (last?.loading) return;
  const set = (entry: ModelsEntry) => {
    useModelsStore.setState((s) => ({ entries: { ...s.entries, [key]: entry } }));
  };
  set({ loading: true, answer: last?.answer ?? null, error: null });
  try {
    const answer = await engine.call("agent.models", {
      agent_id: agentId,
      ...(projectId ? { project_id: projectId } : {}),
    });
    set({ loading: false, answer, error: null });
  } catch (e) {
    set({ loading: false, answer: null, error: errorText(e) });
  }
}

/** The agent's models, asked for again whenever the agent or project changes. */
export function useModels(agentId: string, projectId: string): ModelsEntry {
  const entry = useModelsStore((s) => s.entries[keyOf(agentId, projectId)]);
  useEffect(() => {
    if (agentId) void loadModels(agentId, projectId);
  }, [agentId, projectId]);
  return entry ?? ASKING;
}
