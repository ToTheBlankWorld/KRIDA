import { describe, expect, it } from "vitest";

import { segments } from "../healthChart";
import { auditSchema, eventsSchema, healthSeriesSchema } from "./schemas";

/**
 * The stage-09 contracts.
 *
 * These shapes carry a claim the UI depends on, so each test pins the claim
 * rather than the field list: an outage must survive parsing as an outage, and
 * a response that forgot to say how much history exists must be refused instead
 * of being rendered as "nothing ever happened".
 */

const SAMPLE_BUCKET = (overrides: Record<string, unknown> = {}) => ({
  at: "2026-12-15T08:00:00Z",
  samples: 1,
  cpu_percent: 41,
  memory_used_percent: 52,
  disk_free_percent: 25,
  ...overrides,
});

describe("health series contract", () => {
  it("parses an outage bucket as null measurements, not as zeroes", () => {
    const parsed = healthSeriesSchema.parse({
      range: "24h",
      from: "2026-12-14T08:00:00Z",
      to: "2026-12-15T08:00:00Z",
      bucket_secs: 900,
      retention_days: 90,
      oldest_sample_at: null,
      latest_sample_at: null,
      points: [
        SAMPLE_BUCKET(),
        SAMPLE_BUCKET({
          samples: 0,
          cpu_percent: null,
          memory_used_percent: null,
          disk_free_percent: null,
        }),
      ],
    });

    expect(parsed.points[1]?.samples).toBe(0);
    expect(parsed.points[1]?.cpu_percent).toBeNull();
  });

  it("refuses a range the server does not offer", () => {
    const attempt = healthSeriesSchema.safeParse({
      range: "1y",
      from: "2026-12-14T08:00:00Z",
      to: "2026-12-15T08:00:00Z",
      bucket_secs: 900,
      retention_days: 90,
      oldest_sample_at: null,
      latest_sample_at: null,
      points: [],
    });

    expect(attempt.success).toBe(false);
  });
});

describe("events contract", () => {
  it("requires the retention envelope so an empty page is explained", () => {
    const attempt = eventsSchema.safeParse({ events: [], next_cursor: null });

    expect(attempt.success).toBe(false);
  });

  it("accepts an empty page with retention and no oldest event", () => {
    const parsed = eventsSchema.parse({
      events: [],
      next_cursor: null,
      retention: { days: 365, oldest_occurred_at: null, newest_occurred_at: null },
    });

    expect(parsed.events).toHaveLength(0);
    expect(parsed.retention.days).toBe(365);
  });
});

describe("audit contract", () => {
  it("carries the page and the unpurged retention marker", () => {
    const parsed = auditSchema.parse({
      entries: [],
      total: 0,
      limit: 50,
      offset: 0,
      retention: { days: null, oldest_created_at: null, newest_created_at: null },
    });

    expect(parsed.retention.days).toBeNull();
  });

  it("refuses an entry without a timestamp", () => {
    const attempt = auditSchema.safeParse({
      entries: [
        {
          id: "x",
          actor_kind: "user",
          actor_email: null,
          action: "auth.login",
          target_type: null,
          target_id: null,
          metadata: {},
        },
      ],
      total: 1,
      limit: 50,
      offset: 0,
      retention: { days: null, oldest_created_at: null, newest_created_at: null },
    });

    expect(attempt.success).toBe(false);
  });
});

describe("health chart gaps", () => {
  const series = [
    { at: "a", samples: 1, cpu_percent: 10, memory_used_percent: 10, disk_free_percent: 10 },
    { at: "b", samples: 1, cpu_percent: 20, memory_used_percent: 20, disk_free_percent: 20 },
    { at: "c", samples: 0, cpu_percent: null, memory_used_percent: null, disk_free_percent: null },
    { at: "d", samples: 1, cpu_percent: 30, memory_used_percent: 30, disk_free_percent: 30 },
  ];

  it("splits the line at a bucket with no reading instead of interpolating", () => {
    const paths = segments(series, "cpu_percent");

    expect(paths).toHaveLength(2);
    expect(paths[0]?.startsWith("M")).toBe(true);
    expect(paths[0]?.split("L")).toHaveLength(2);
    expect(paths[1]?.startsWith("M")).toBe(true);
  });

  it("draws nothing when every bucket is an outage", () => {
    expect(
      segments(
        series.map((point) => ({ ...point, samples: 0, cpu_percent: null })),
        "cpu_percent",
      ),
    ).toHaveLength(0);
  });

  it("places a single reading in the middle so one bucket is visible", () => {
    expect(
      segments(
        [{ at: "a", samples: 1, cpu_percent: 10, memory_used_percent: 10, disk_free_percent: 10 }],
        "cpu_percent",
      ),
    ).toEqual(["M 50.00 27.20"]);
  });
});
