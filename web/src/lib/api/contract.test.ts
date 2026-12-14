import { describe, expect, it, vi } from "vitest";

import { api } from "./client";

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
  method: "GET" | "POST";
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
    name: "wsTicket",
    run: () => api.wsTicket(),
    method: "POST",
    path: "/api/v1/auth/ws-ticket",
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
  { name: "events", run: () => api.events(), method: "GET", path: "/api/v1/events" },
  { name: "audit", run: () => api.audit(25), method: "GET", path: "/api/v1/audit" },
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

    await api.audit(25).catch(() => undefined);
    const [input] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
    expect(new URL(input, "http://venue.local").search).toBe("?limit=25");

    vi.unstubAllGlobals();
  });
});
