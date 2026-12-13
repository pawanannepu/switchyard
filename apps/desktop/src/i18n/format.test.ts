import { describe, expect, it } from "vitest";
import { formatAge, formatBytes, formatDay, formatDuration, plural } from "./format.ts";

const at = (text: string) => new Date(text).getTime();

describe("format", () => {
  it("should name the days you are near to, and the year when it is another one", () => {
    const now = at("2026-12-13T00:30:00");
    expect(formatDay(at("2026-12-13T23:59:00"), now)).toBe("Today");
    expect(formatDay(at("2026-12-12T23:59:00"), now)).toBe("Yesterday");
    expect(formatDay(at("2026-12-11T00:01:00"), now)).toBe("Friday, December 11");
    expect(formatDay(at("2025-12-13T12:00:00"), now)).toBe("Saturday, December 13, 2025");
  });

  it("should keep ages and durations short", () => {
    expect([2_000, 40_000, 12 * 60_000, 3 * 3_600_000, 50 * 3_600_000].map(formatAge)).toEqual([
      "now",
      "40s",
      "12m",
      "3h",
      "2d",
    ]);
    expect([8_400, 192_000, 3_840_000].map(formatDuration)).toEqual(["8s", "3m 12s", "1h 4m"]);
  });

  it("should use the unit that fits, and the right plural", () => {
    expect([900, 4_300, 9_001_220].map(formatBytes)).toEqual(["900 B", "4.2 KB", "8.6 MB"]);
    expect([0, 1, 1200].map((n) => plural(n, { one: "# file", other: "# files" }))).toEqual([
      "0 files",
      "1 file",
      "1,200 files",
    ]);
  });
});
