import { describe, expect, it, vi } from "vitest";

import {
  api,
  auditExportPath,
  eventsExportPath,
  inventoryExportPath,
  inventoryTemplatePath,
} from "./client";

/**
 * Wire-contract check.
 *
 * Every path the dashboard calls is pinned here. The server answers a route it
 * does not know with a 404 that looks exactly like a deleted record, so a typo
 * in a path degrades a screen into an error state instead of failing loudly.
 * The end-to-end smoke run against the real server is the authoritative check;
 * this test is the cheap one that runs on every commit.
 */

const ID = "018f0000-0000-7000-8000-000000000001";

interface Call {
  name: string;
  run: () => Promise<unknown>;
  method: "GET" | "POST" | "PATCH";
  path: string;
}

const CALLS: Call[] = [
  {
    name: "health",
    run: () => api.health(),
    method: "GET",
    // The liveness probe sits outside the versioned API on purpose.
    path: "/healthz",
  },
  { name: "me", run: () => api.me(), method: "GET", path: "/api/v1/auth/me" },
  {
    name: "login",
    run: () => api.login("operator@venue.local", "correct horse battery staple"),
    method: "POST",
    path: "/api/v1/auth/login",
  },
  { name: "logout", run: () => api.logout(), method: "POST", path: "/api/v1/auth/logout" },
  {
    name: "changePassword",
    run: () => api.changePassword("old password", "new password 123"),
    method: "POST",
    path: "/api/v1/auth/password",
  },
  {
    name: "wsTicket",
    run: () => api.wsTicket(),
    method: "POST",
    path: "/api/v1/auth/ws-ticket",
  },
  { name: "users", run: () => api.users(), method: "GET", path: "/api/v1/users" },
  {
    name: "createUser",
    run: () =>
      api.createUser({
        email: "oper@venue.local",
        displayName: "Operator",
        password: "correct horse battery",
        role: "viewer",
      }),
    method: "POST",
    path: "/api/v1/users",
  },
  {
    name: "deactivateUser",
    run: () => api.deactivateUser(ID),
    method: "POST",
    path: `/api/v1/users/${ID}/deactivate`,
  },
  {
    name: "enrollmentTokens",
    run: () => api.enrollmentTokens(),
    method: "GET",
    path: "/api/v1/enrollment-tokens",
  },
  {
    name: "createEnrollmentToken",
    run: () => api.createEnrollmentToken({ label: "Floor 2 – PC-12", hours: 24 }),
    method: "POST",
    path: "/api/v1/enrollment-tokens",
  },
  { name: "overview", run: () => api.overview(), method: "GET", path: "/api/v1/overview" },
  { name: "alerts", run: () => api.alerts(), method: "GET", path: "/api/v1/alerts" },
  { name: "alert", run: () => api.alert(ID), method: "GET", path: `/api/v1/alerts/${ID}` },
  {
    name: "acknowledge",
    run: () => api.acknowledge(ID, "handled"),
    method: "POST",
    path: `/api/v1/alerts/${ID}/acknowledge`,
  },
  {
    name: "resolve",
    run: () => api.resolve(ID, "handled"),
    method: "POST",
    path: `/api/v1/alerts/${ID}/resolve`,
  },
  {
    name: "alertRules",
    run: () => api.alertRules(),
    method: "GET",
    path: "/api/v1/alert-rules",
  },
  { name: "pcs", run: () => api.pcs(), method: "GET", path: "/api/v1/pcs" },
  { name: "pc", run: () => api.pc(ID), method: "GET", path: `/api/v1/pcs/${ID}` },
  {
    name: "inventory",
    run: () => api.inventory(),
    method: "GET",
    path: "/api/v1/inventory",
  },
  {
    name: "registerAsset",
    run: () => api.registerAsset({ label: "KB-01", category: "keyboard" }),
    method: "POST",
    path: "/api/v1/inventory",
  },
  {
    name: "updateAsset",
    run: () => api.updateAsset(ID, { label: "KB-02" }),
    method: "PATCH",
    path: `/api/v1/inventory/${ID}`,
  },
  {
    name: "assignAsset",
    run: () => api.assignAsset(ID, ID),
    method: "POST",
    path: `/api/v1/inventory/${ID}/assign`,
  },
  {
    name: "unassignAsset",
    run: () => api.unassignAsset(ID),
    method: "POST",
    path: `/api/v1/inventory/${ID}/unassign`,
  },
  {
    name: "retireAsset",
    run: () => api.retireAsset(ID),
    method: "POST",
    path: `/api/v1/inventory/${ID}/retire`,
  },
  {
    name: "restoreAsset",
    run: () => api.restoreAsset(ID),
    method: "POST",
    path: `/api/v1/inventory/${ID}/restore`,
  },
  {
    name: "importInventory",
    run: () => api.importInventory("label,category\nKB-01,keyboard\n"),
    method: "POST",
    path: "/api/v1/inventory/import",
  },
  { name: "events", run: () => api.events(), method: "GET", path: "/api/v1/events" },
  {
    name: "audit",
    run: () => api.audit({ limit: 25 }),
    method: "GET",
    path: "/api/v1/audit",
  },
  {
    name: "hostHealth",
    run: () => api.hostHealth(ID, "24h"),
    method: "GET",
    path: `/api/v1/pcs/${ID}/health`,
  },
];

describe("api wire contract", () => {
  for (const call of CALLS) {
    it(`${call.name} calls ${call.method} ${call.path}`, async () => {
      const fetchMock = vi.fn(() =>
        Promise.resolve(
          new Response(JSON.stringify({ code: "unauthorized", message: "Sign in." }), {
            status: 401,
            headers: { "Content-Type": "application/json" },
          }),
        ),
      );
      vi.stubGlobal("fetch", fetchMock);

      // The 401 is expected; this test is about the address, not the answer.
      await call.run().catch(() => undefined);

      const [input, init] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
      const url = new URL(input, "http://venue.local");
      expect(url.pathname).toBe(call.path);
      expect(init.method ?? "GET").toBe(call.method);

      vi.unstubAllGlobals();
    });
  }

  it("sends the audit limit as a query parameter", async () => {
    const fetchMock = vi.fn(() =>
      Promise.resolve(
        new Response(JSON.stringify({ code: "unauthorized", message: "Sign in." }), {
          status: 401,
          headers: { "Content-Type": "application/json" },
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    await api.audit({ limit: 25 }).catch(() => undefined);
    const [input] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
    expect(new URL(input, "http://venue.local").search).toBe("?limit=25");

    vi.unstubAllGlobals();
  });

  it("filters event history by free text and by range code", async () => {
    const fetchMock = vi.fn(() =>
      Promise.resolve(
        new Response(JSON.stringify({ code: "unauthorized", message: "Sign in." }), {
          status: 401,
          headers: { "Content-Type": "application/json" },
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    await api.events({ q: "keyboard", pcId: ID }).catch(() => undefined);
    await api.hostHealth(ID, "7d").catch(() => undefined);

    const urls = fetchMock.mock.calls.map((call) => {
      const [input] = call as unknown as [string, RequestInit];
      return new URL(input, "http://venue.local");
    });
    expect(urls[0]?.searchParams.get("q")).toBe("keyboard");
    expect(urls[0]?.searchParams.get("pc_id")).toBe(ID);
    expect(urls[1]?.searchParams.get("range")).toBe("7d");

    vi.unstubAllGlobals();
  });

  /**
   * Exports are plain links, not fetches, so the address they point at is the
   * contract: the same filters as the screen, and no paging parameters, because
   * an export is the whole filtered result rather than the page in view.
   */
  it("builds export links from the filters but not from the paging cursor", () => {
    const events = new URL(
      eventsExportPath({ q: "keyboard", kind: "device_connected", cursor: "x", limit: 50 }),
      "http://venue.local",
    );
    expect(events.pathname).toBe("/api/v1/events/export");
    expect(events.searchParams.get("q")).toBe("keyboard");
    expect(events.searchParams.get("kind")).toBe("device_connected");
    expect(events.searchParams.has("cursor")).toBe(false);
    expect(events.searchParams.has("limit")).toBe(false);

    const audit = new URL(
      auditExportPath({ action: "auth.login", offset: 50, limit: 10 }),
      "http://venue.local",
    );
    expect(audit.pathname).toBe("/api/v1/audit/export");
    expect(audit.searchParams.get("action")).toBe("auth.login");
    expect(audit.searchParams.has("offset")).toBe(false);
    expect(audit.searchParams.has("limit")).toBe(false);

    const inventory = new URL(
      inventoryExportPath({
        q: "KB",
        category: "keyboard",
        state: "assigned",
        pcId: ID,
        attention: true,
        sort: "label",
        dir: "desc",
        limit: 25,
        offset: 50,
      }),
      "http://venue.local",
    );
    expect(inventory.pathname).toBe("/api/v1/inventory/export");
    expect(inventory.searchParams.get("q")).toBe("KB");
    expect(inventory.searchParams.get("category")).toBe("keyboard");
    expect(inventory.searchParams.get("state")).toBe("assigned");
    expect(inventory.searchParams.get("pc_id")).toBe(ID);
    expect(inventory.searchParams.get("attention")).toBe("true");
    expect(inventory.searchParams.get("sort")).toBe("label");
    expect(inventory.searchParams.get("dir")).toBe("desc");
    expect(inventory.searchParams.has("limit")).toBe(false);
    expect(inventory.searchParams.has("offset")).toBe(false);

    expect(
      new URL(inventoryTemplatePath(), "http://venue.local").pathname,
    ).toBe("/api/v1/inventory/import-template");
  });

  /**
   * `all` is a UI sentinel, not a wire value.
   *
   * The server rejects an unknown `status` or `state` with `invalid_query`, so
   * sending `status=all` would turn "no filter" into an error page.
   */
  it("drops the all sentinel and keeps the real filters", async () => {
    const fetchMock = vi.fn(() =>
      Promise.resolve(
        new Response(JSON.stringify({ code: "unauthorized", message: "Sign in." }), {
          status: 401,
          headers: { "Content-Type": "application/json" },
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    await api
      .pcs({ q: " alpha ", status: "all", sort: "last_seen", dir: "desc", limit: 25, offset: 50 })
      .catch(() => undefined);
    const [input] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
    const url = new URL(input, "http://venue.local");
    expect(url.searchParams.get("q")).toBe(" alpha ");
    expect(url.searchParams.has("status")).toBe(false);
    expect(url.searchParams.get("sort")).toBe("last_seen");
    expect(url.searchParams.get("dir")).toBe("desc");
    expect(url.searchParams.get("limit")).toBe("25");
    expect(url.searchParams.get("offset")).toBe("50");

    vi.unstubAllGlobals();
  });

  it("sends the attention filter only when it is on", async () => {
    const fetchMock = vi.fn(() =>
      Promise.resolve(
        new Response(JSON.stringify({ code: "unauthorized", message: "Sign in." }), {
          status: 401,
          headers: { "Content-Type": "application/json" },
        }),
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    await api.inventory({ attention: true }).catch(() => undefined);
    await api.inventory({ attention: false }).catch(() => undefined);

    const urls = fetchMock.mock.calls.map((call) => {
      const [input] = call as unknown as [string, RequestInit];
      return new URL(input, "http://venue.local");
    });
    expect(urls[0]?.searchParams.get("attention")).toBe("true");
    expect(urls[1]?.searchParams.has("attention")).toBe(false);

    vi.unstubAllGlobals();
  });
});
