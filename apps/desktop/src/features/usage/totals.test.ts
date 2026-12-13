import { describe, expect, it } from "vitest";
import type { UsageRowInfo } from "@switchyard/protocol";
import { allInput, isOutdated, isPartial, total } from "./totals.ts";

const row = (more: Partial<UsageRowInfo>): UsageRowInfo => ({
  key: "k",
  label: "l",
  runs: 1,
  reported_runs: 1,
  cost_runs: 1,
  duration_ms: 1000,
  working_ms: 400,
  ...more,
});

describe("usage totals", () => {
  it("should add what is known, and call the sum partial when a run said nothing", () => {
    const sum = total([
      row({ runs: 2, input_tokens: 100, cost_micros: 500 }),
      row({ reported_runs: 0, cost_runs: 0, duration_ms: 4000, working_ms: 0 }),
      row({ input_tokens: 20, output_tokens: 5, cost_runs: 0 }),
    ]);
    expect(sum).toMatchObject({
      runs: 4,
      reported_runs: 2,
      cost_runs: 1,
      duration_ms: 6000,
      working_ms: 800,
      input_tokens: 120,
      output_tokens: 5,
      cache_read_tokens: null,
      cost_micros: 500,
      currency: "USD",
    });
    expect([isPartial(2, 4), isPartial(1, 1), isPartial(0, 1)]).toEqual([true, false, false]);
  });

  it("should count cached input as input, and leave unknown input unknown", () => {
    expect(allInput(row({ input_tokens: 5, cache_read_tokens: 90, cache_write_tokens: 10 }))).toBe(105);
    expect(allInput(row({ input_tokens: 5 }))).toBe(5);
    expect(allInput(row({}))).toBeNull();
  });

  it("should tell an engine that still counts the old way", () => {
    expect([
      isOutdated([{ runs: 1, duration_ms: 1000 }]),
      isOutdated([row({ working_ms: 0 })]),
      isOutdated([]),
    ]).toEqual([true, false, false]);
  });

  it("should not add up different currencies", () => {
    const sum = total([row({ cost_micros: 5, currency: "USD" }), row({ cost_micros: 5, currency: "EUR" })]);
    expect([sum.cost_micros, sum.currency]).toEqual([null, null]);
  });
});
