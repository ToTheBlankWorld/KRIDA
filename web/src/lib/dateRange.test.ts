import { describe, expect, it } from "vitest";

import type { DayBounds } from "./dateRange";
import { dayBounds } from "./dateRange";

/**
 * Day bounds.
 *
 * The claim being pinned is that a picked calendar day becomes the instants of
 * *that* day in the browser's timezone, and that an impossible date is refused
 * rather than rolled over into its neighbour.
 */

/** Parses a day the test believes is valid, failing loudly if it is not. */
function boundsOf(day: string): DayBounds {
  const bounds = dayBounds(day);
  if (bounds === null) throw new Error(`expected "${day}" to parse`);
  return bounds;
}

describe("dayBounds", () => {
  it("brackets the picked local day, not a fixed offset", () => {
    const bounds = boundsOf("2026-12-15");
    const start = new Date(bounds.since);
    const end = new Date(bounds.until);

    // Local midnight to local midnight: the same calendar day at the start, the
    // next one at the end, and one day apart (23 or 25 h across a DST change).
    expect(start.getHours()).toBe(0);
    expect(start.getMinutes()).toBe(0);
    expect(start.getDate()).toBe(15);
    expect(end.getDate()).toBe(16);
    expect(end.getTime() - start.getTime()).toBeGreaterThanOrEqual(23 * 3600_000);
    expect(end.getTime() - start.getTime()).toBeLessThanOrEqual(25 * 3600_000);
  });

  it("uses the venue's own midnight rather than UTC midnight", () => {
    const start = new Date(boundsOf("2026-07-01").since);
    expect(start.getHours()).toBe(0);
    expect(start.getDate()).toBe(1);
  });

  it("refuses a day that does not exist instead of rolling into the next month", () => {
    expect(dayBounds("2026-02-31")).toBeNull();
    expect(dayBounds("2026-13-01")).toBeNull();
  });

  it("refuses a value that is not a calendar day", () => {
    expect(dayBounds("")).toBeNull();
    expect(dayBounds("yesterday")).toBeNull();
    expect(dayBounds("15/12/2026")).toBeNull();
  });
});
