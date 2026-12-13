import { describe, expect, it } from "vitest";
import type { UsageRowInfo } from "@switchyard/protocol";
import { isPartial, total } from "./totals.ts";

const row = (more: Partial<UsageRowInfo>): UsageRowInfo => ({
  key: "k",
  label: "l",
  runs: 1,
  reported_runs: 1,
  duration_ms: 1000,
  ...more,
});

describe("usage totals", () => {
  it("should add what is known, and call the sum partial when a run said nothing", () => {
    const sum = total([
      row({ runs: 2, input_tokens: 100, cost_micros: 500 }),
      row({ reported_runs: 0, duration_ms: 4000 }),
      row({ input_tokens: 20, output_tokens: 5, cost_micros: 100 }),
    ]);
    expect(sum).toMatchObject({
      runs: 4,
      reported_runs: 2,
      duration_ms: 6000,
      input_tokens: 120,
      output_tokens: 5,
      cache_read_tokens: null,
      cost_micros: 600,
      currency: "USD",
    });
    expect(isPartial(sum)).toBe(true);
    expect(isPartial(row({}))).toBe(false);
    expect(isPartial(row({ reported_runs: 0 }))).toBe(false);
  });

  it("should not add up different currencies", () => {
    const sum = total([row({ cost_micros: 5, currency: "USD" }), row({ cost_micros: 5, currency: "EUR" })]);
    expect([sum.cost_micros, sum.currency]).toEqual([null, null]);
  });
});
