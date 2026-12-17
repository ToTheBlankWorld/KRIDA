import { describe, expect, it } from "vitest";

import { segments } from "../healthChart";
import {
  alertRuleSchema,
  assetImportResultSchema,
  assetsSchema,
  auditSchema,
  customerSessionSchema,
  enrollmentTokensSchema,
  eventsSchema,
  healthSeriesSchema,
  policySchema,
  sessionDetailSchema,
  sessionsSchema,
  usersSchema,
} from "./schemas";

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
      export_limit: 20000,
    });

    expect(parsed.events).toHaveLength(0);
    expect(parsed.retention.days).toBe(365);
  });

  it("carries the export cap, so the screen can warn about a partial file", () => {
    const parsed = eventsSchema.parse({
      events: [],
      next_cursor: null,
      retention: { days: 365, oldest_occurred_at: null, newest_occurred_at: null },
      export_limit: 20000,
    });

    expect(parsed.export_limit).toBe(20000);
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
      export_limit: 20000,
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

/**
 * The stage-10 contracts.
 *
 * A session's shape carries two claims the UI acts on: whether it is still
 * running, and what the desk check concluded about each unit. Both are pinned
 * here so a field renamed on the server fails at the boundary rather than
 * silently reading as "not active" or "nothing was checked".
 */

const SESSION = {
  id: "0192f0c1-0000-7000-8000-000000000001",
  pc_id: "0192f0c1-0000-7000-8000-000000000002",
  pc_name: "PC-01",
  customer: "Table 7 — Alex",
  started_at: "2026-12-15T10:00:00Z",
  planned_end_at: "2026-12-15T11:00:00Z",
  ended_at: null,
  end_reason: null,
  end_reason_label: null,
  end_note: null,
  warned_at: null,
  escalated_at: null,
  active: true,
  overdue: false,
  duration_secs: 600,
};

describe("session contract", () => {
  it("parses a running session and its summary counts", () => {
    const parsed = sessionsSchema.parse({
      sessions: [SESSION],
      total: 1,
      active: 1,
      average_secs: 600,
      limit: 25,
      offset: 0,
    });

    expect(parsed.sessions[0]?.active).toBe(true);
    expect(parsed.sessions[0]?.planned_end_at).toBe("2026-12-15T11:00:00Z");
    expect(parsed.active).toBe(1);
  });

  it("keeps an open-ended session open-ended rather than inventing an end", () => {
    const parsed = customerSessionSchema.parse({ ...SESSION, planned_end_at: null });
    expect(parsed.planned_end_at).toBeNull();
  });

  it("refuses a session whose state is unreadable", () => {
    expect(() => customerSessionSchema.parse({ ...SESSION, active: "yes" })).toThrow();
  });

  it("parses a desk check with a third result that is neither verified nor missing", () => {
    const parsed = sessionDetailSchema.parse({
      ...SESSION,
      equipment: [
        { asset_id: SESSION.pc_id, label: "KB-01", state: "verified", state_label: "Verified", checked_at: SESSION.started_at },
        { asset_id: SESSION.pc_id, label: "KB-02", state: "missing", state_label: "Missing", checked_at: SESSION.started_at },
        { asset_id: SESSION.pc_id, label: "KB-03", state: "unverified", state_label: null, checked_at: SESSION.started_at },
      ],
      alerts: [],
    });

    expect(parsed.equipment.map((item) => item.state)).toEqual([
      "verified",
      "missing",
      "unverified",
    ]);
  });

  it("refuses a desk result that the UI could not render honestly", () => {
    expect(() =>
      sessionDetailSchema.parse({
        ...SESSION,
        equipment: [{ asset_id: SESSION.pc_id, label: "KB-01", state: "probably_fine" }],
        alerts: [],
      }),
    ).toThrow();
  });

  it("parses the policy with its derived escalation threshold", () => {
    const parsed = policySchema.parse({
      enabled: false,
      warning_after_secs: 120,
      grace_secs: 300,
      escalate_after_secs: 420,
      warning_after_minutes: 2,
      grace_minutes: 5,
      updated_at: null,
    });

    expect(parsed.enabled).toBe(false);
    expect(parsed.escalate_after_secs).toBe(420);
  });

  it("requires both session contexts on an alert rule", () => {
    const rule = {
      kind: "peripheral_removed",
      title: "Peripheral removed",
      severity: "warning",
      session_severity: "critical",
      default_severity: "warning",
      default_session_severity: "critical",
      verification_secs: 20,
      cooldown_secs: 300,
      enabled: true,
      updated_at: "2026-12-16T10:00:00Z",
    };
    const parsed = alertRuleSchema.parse(rule);
    expect(parsed.severity).toBe("warning");
    expect(parsed.session_severity).toBe("critical");
    const withoutSession: Partial<typeof rule> = { ...rule };
    delete withoutSession.session_severity;
    expect(() => alertRuleSchema.parse(withoutSession)).toThrow();
  });
});

describe("inventory contract", () => {
  it("parses the export cap and what an import wrote", () => {
    const list = assetsSchema.parse({
      assets: [],
      total: 0,
      limit: 25,
      offset: 0,
      export_limit: 20000,
    });
    expect(list.export_limit).toBe(20000);
    expect(assetImportResultSchema.parse({ imported: 3, assigned: 2, with_serial: 1 })).toEqual({
      imported: 3,
      assigned: 2,
      with_serial: 1,
    });
  });

  it("refuses a list envelope that does not say where exports stop", () => {
    expect(
      assetsSchema.safeParse({ assets: [], total: 0, limit: 25, offset: 0 }).success,
    ).toBe(false);
  });
});

describe("administration contracts", () => {
  it("parses a listed operator with no sign-in yet", () => {
    const parsed = usersSchema.parse({
      users: [
        {
          id: "018f0000-0000-7000-8000-000000000001",
          email: "desk@venue.local",
          display_name: "Desk Tech",
          role: "technician",
          is_active: true,
          created_at: "2026-02-01T10:00:00Z",
          last_login_at: null,
        },
      ],
    });

    expect(parsed.users[0]?.last_login_at).toBeNull();
    expect(parsed.users[0]?.is_active).toBe(true);
  });

  it("refuses an operator whose role is unknown", () => {
    expect(() =>
      usersSchema.parse({
        users: [
          {
            id: "018f0000-0000-7000-8000-000000000001",
            email: "x@venue.local",
            display_name: "X",
            role: "superuser",
            is_active: true,
            created_at: "2026-02-01T10:00:00Z",
            last_login_at: null,
          },
        ],
      }),
    ).toThrow();
  });

  it("parses every token state the server can report", () => {
    const base = {
      id: "018f0000-0000-7000-8000-000000000003",
      label: "Floor 2 – PC-12",
      expires_at: "2026-12-17T10:00:00Z",
      used_at: null,
      created_at: "2026-12-16T10:00:00Z",
    };
    const parsed = enrollmentTokensSchema.parse({
      tokens: [
        { ...base, state: "pending" },
        { ...base, state: "used", used_at: "2026-12-16T11:00:00Z" },
        { ...base, state: "expired" },
      ],
    });

    expect(parsed.tokens.map((token) => token.state)).toEqual(["pending", "used", "expired"]);
  });

  it("refuses a token state the UI could not render honestly", () => {
    expect(() =>
      enrollmentTokensSchema.parse({
        tokens: [
          {
            id: "018f0000-0000-7000-8000-000000000003",
            label: "Floor 2 – PC-12",
            expires_at: "2026-12-17T10:00:00Z",
            used_at: null,
            created_at: "2026-12-16T10:00:00Z",
            state: "revoked",
          },
        ],
      }),
    ).toThrow();
  });
});
