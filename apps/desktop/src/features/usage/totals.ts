// Adding up usage (spec 0023): what an agent didn't report stays unknown,
// and a sum that misses something says it is the least it can be.

import type { UsageRowInfo } from "@switchyard/protocol";

type Figures = Pick<
  UsageRowInfo,
  | "runs"
  | "reported_runs"
  | "cost_runs"
  | "duration_ms"
  | "working_ms"
  | "input_tokens"
  | "output_tokens"
  | "cache_read_tokens"
  | "cache_write_tokens"
  | "cost_micros"
  | "currency"
>;

type Known = "input_tokens" | "output_tokens" | "cache_read_tokens" | "cache_write_tokens" | "cost_micros";

/** All rows as one. Costs in different currencies don't add up, so they stay unknown. */
export function total(rows: readonly UsageRowInfo[]): Figures {
  const sum = (key: Known): number | null => {
    const known = rows.map((r) => r[key]).filter((n): n is number => typeof n === "number");
    return known.length === 0 ? null : known.reduce((a, b) => a + b, 0);
  };
  const currencies = new Set(rows.filter((r) => r.cost_micros != null).map((r) => r.currency ?? "USD"));
  return {
    runs: rows.reduce((n, r) => n + r.runs, 0),
    reported_runs: rows.reduce((n, r) => n + r.reported_runs, 0),
    cost_runs: rows.reduce((n, r) => n + r.cost_runs, 0),
    duration_ms: rows.reduce((n, r) => n + r.duration_ms, 0),
    working_ms: rows.reduce((n, r) => n + r.working_ms, 0),
    input_tokens: sum("input_tokens"),
    output_tokens: sum("output_tokens"),
    cache_read_tokens: sum("cache_read_tokens"),
    cache_write_tokens: sum("cache_write_tokens"),
    cost_micros: currencies.size > 1 ? null : sum("cost_micros"),
    currency: currencies.size === 1 ? ([...currencies][0] ?? null) : null,
  };
}

/** An engine from before protocol 1.6 counted wrong, and says no working time. */
export function isOutdated(rows: readonly Partial<UsageRowInfo>[]): boolean {
  return rows.some((r) => r.working_ms === undefined);
}

/** Only some runs reported a figure, so its sum is the least it can be. */
export function isPartial(reported: number, runs: number): boolean {
  return reported > 0 && reported < runs;
}

/** All the input the models read: new, and what came from or went to a cache. */
export function allInput(
  row: Pick<UsageRowInfo, "input_tokens" | "cache_read_tokens" | "cache_write_tokens">,
): number | null {
  if (row.input_tokens == null) return null;
  return row.input_tokens + (row.cache_read_tokens ?? 0) + (row.cache_write_tokens ?? 0);
}
