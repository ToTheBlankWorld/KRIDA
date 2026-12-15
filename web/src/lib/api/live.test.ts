import { describe, expect, it } from "vitest";

import { liveMessageSchema } from "./schemas";

/**
 * Live message parsing, pinned to a real server payload.
 *
 * The fixture below was captured verbatim from a running server over a real
 * socket. It is the reason the live channel works at all: an `AlertNotice` is
 * not an alert row, and validating it as one dropped every pushed alert while
 * the socket kept reporting itself healthy.
 */

const HELLO = {
  protocol_version: 1,
  server_time: "2026-12-14T18:39:52.818946500Z",
  type: "hello",
  user_id: "01a275cf-1e43-74eb-b859-4dc9fd822d2d",
};

const ALERT_CREATED = {
  type: "alert.created",
  alert: {
    id: "01a275da-a40e-7191-a34f-caeb4a765302",
    pc_id: "01a275d2-fcb4-7262-b58b-bcd4f14251c3",
    pc_name: "PC-SEED-01",
    device_id: "01a275da-a3fc-73fb-81e7-491d1cf294fe",
    kind: "unknown_device",
    title: "Unknown device attached",
    severity: "warning",
    state: "open",
    detail: "Unrecognised Keyboard was attached: Wired Keyboard 600",
    created_at: "2026-12-14T18:39:52.848416Z",
    updated_at: "2026-12-14T18:39:52.848416Z",
  },
};

describe("live message contract", () => {
  it("accepts the hello the server sends", () => {
    const parsed = liveMessageSchema.parse(HELLO);
    expect(parsed.type).toBe("hello");
  });

  it("accepts the alert notice the server sends", () => {
    const parsed = liveMessageSchema.parse(ALERT_CREATED);
    expect(parsed.type).toBe("alert.created");
    if (parsed.type === "alert.created") {
      expect(parsed.alert.id).toBe(ALERT_CREATED.alert.id);
      expect(parsed.alert.state).toBe("open");
    }
  });

  it("accepts an alert notice with no device", () => {
    const parsed = liveMessageSchema.parse({
      ...ALERT_CREATED,
      alert: { ...ALERT_CREATED.alert, device_id: null },
    });
    expect(parsed.type).toBe("alert.created");
  });

  it("accepts a resync with a reason", () => {
    expect(liveMessageSchema.parse({ type: "resync", reason: "lagged" }).type).toBe("resync");
  });

  it("accepts a fleet change with its scope", () => {
    // The scope is a hint for the cache, not a row: the dashboard reloads the
    // queries it owns and never renders this message itself.
    const parsed = liveMessageSchema.parse({ type: "fleet.changed", scope: "assets" });
    expect(parsed.type).toBe("fleet.changed");
    if (parsed.type === "fleet.changed") expect(parsed.scope).toBe("assets");
  });

  it("refuses a fleet change with no scope", () => {
    expect(() => liveMessageSchema.parse({ type: "fleet.changed" })).toThrowError();
  });

  it("refuses a notice that lost its identifier", () => {
    const withoutId: Record<string, unknown> = { ...ALERT_CREATED.alert };
    delete withoutId["id"];
    expect(() =>
      liveMessageSchema.parse({ type: "alert.created", alert: withoutId }),
    ).toThrowError();
  });

  it("refuses a state the dashboard does not know how to render", () => {
    // An unrecognised state would otherwise render as a blank badge.
    expect(() =>
      liveMessageSchema.parse({
        type: "alert.updated",
        alert: { ...ALERT_CREATED.alert, state: "escalated" },
      }),
    ).toThrowError();
  });
});
