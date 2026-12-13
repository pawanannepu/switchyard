// Adding up usage (spec 0023): what an agent didn't report stays unknown,
// and a sum that misses something says it is the least it can be.

import type { UsageRowInfo } from "@switchyard/protocol";

type Figures = Pick<
  UsageRowInfo,
  | "runs"
  | "reported_runs"
  | "duration_ms"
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
    duration_ms: rows.reduce((n, r) => n + r.duration_ms, 0),
    input_tokens: sum("input_tokens"),
    output_tokens: sum("output_tokens"),
    cache_read_tokens: sum("cache_read_tokens"),
    cache_write_tokens: sum("cache_write_tokens"),
    cost_micros: currencies.size > 1 ? null : sum("cost_micros"),
    currency: currencies.size === 1 ? ([...currencies][0] ?? null) : null,
  };
}

/** Some runs reported nothing, so a sum is the least it can be. */
export function isPartial(row: Pick<UsageRowInfo, "runs" | "reported_runs">): boolean {
  return row.reported_runs > 0 && row.reported_runs < row.runs;
}
