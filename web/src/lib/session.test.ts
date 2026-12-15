import { describe, expect, it } from "vitest";

import type { CustomerSession } from "./api/schemas";
import { sessionTiming } from "./session";

/** A running session with a booked end, the shape the server sends. */
function running(overrides: Partial<CustomerSession> = {}): CustomerSession {
  return {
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
    ...overrides,
  };
}

describe("session timing", () => {
  it("counts down against the booked end", () => {
    const timing = sessionTiming(running(), new Date("2026-12-15T10:15:00Z"));
    expect(timing.elapsed).toBe("10 min");
    expect(timing.remaining).toBe("45 min left");
    expect(timing.overdue).toBe(false);
  });

  it("says so when the booked end has passed", () => {
    const timing = sessionTiming(running(), new Date("2026-12-15T11:05:00Z"));
    expect(timing.remaining).toBe("Overdue");
    expect(timing.overdue).toBe(true);
  });

  it("calls an open-ended session open-ended rather than blank", () => {
    const timing = sessionTiming(
      running({ planned_end_at: null }),
      new Date("2026-12-15T23:00:00Z"),
    );
    expect(timing.remaining).toBe("Open-ended");
    expect(timing.overdue).toBe(false);
  });

  it("stops counting down once the rental has ended", () => {
    const timing = sessionTiming(
      running({
        active: false,
        ended_at: "2026-12-15T10:20:00Z",
        end_reason: "customer_left",
        end_reason_label: "Customer left",
        duration_secs: 1_200,
      }),
      new Date("2026-12-15T12:00:00Z"),
    );
    expect(timing.elapsed).toBe("20 min");
    expect(timing.remaining).toBeNull();
    expect(timing.overdue).toBe(false);
  });

  it("does not invent a countdown for an unreadable timestamp", () => {
    const timing = sessionTiming(running({ planned_end_at: "not a date" }));
    expect(timing.remaining).toBeNull();
    expect(timing.overdue).toBe(false);
  });
});
