// Prompt templates mirrored from the engine (spec 0026), plus the variable
// syntax shared with the engine: {{name}} and {{name:default}}.

import { create } from "zustand";
import type { PromptTemplate } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { useEngineStore } from "../../engine/store.ts";

export const useTemplates = create<{ all: PromptTemplate[]; filling: PromptTemplate | null }>(() => ({
  all: [],
  filling: null,
}));

export async function loadTemplates(): Promise<void> {
  const r = await engine.call("template.list", {});
  useTemplates.setState({ all: r.templates });
}

useEngineStore.subscribe((s) => {
  if (s.connection?.state === "connected") void loadTemplates().catch(() => {});
});

const TOKEN = /\{\{([^{}]*)\}\}/g;

function parse(inner: string): { name: string; fallback: string | null } | null {
  const i = inner.indexOf(":");
  const name = (i >= 0 ? inner.slice(0, i) : inner).trim();
  if (!name || name.length > 40 || !/^[\p{L}\p{N}_-]+$/u.test(name)) return null;
  return { name, fallback: i >= 0 ? inner.slice(i + 1) : null };
}

/** Variables with their defaults, in order of first use. */
export function templateVariables(body: string): { name: string; fallback: string | null }[] {
  const out: { name: string; fallback: string | null }[] = [];
  for (const m of body.matchAll(TOKEN)) {
    const v = parse(m[1] ?? "");
    if (v && !out.some((o) => o.name === v.name)) out.push(v);
  }
  return out;
}

/** The body filled in; `missing` names the first variable with no value. */
export function fillTemplate(body: string, values: Record<string, string>): { text: string; missing: string | null } {
  let missing: string | null = null;
  const text = body.replace(TOKEN, (whole, inner: string) => {
    const v = parse(inner);
    if (!v) return whole;
    const value = values[v.name]?.trim() ? values[v.name] : v.fallback;
    if (value === null || value === undefined || value === "") {
      missing ??= v.name;
      return whole;
    }
    return value;
  });
  return { text, missing };
}
