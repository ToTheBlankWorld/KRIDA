import { afterEach, describe, expect, it, vi } from "vitest";

import { api, ApiRequestError, onUnauthorized } from "./client";

function respond(status: number, body: unknown, headers: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json", ...headers },
  });
}

function stubFetch(handler: () => Response | Promise<Response>): ReturnType<typeof vi.fn> {
  const fetchMock = vi.fn(handler);
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

const SESSION = {
  user: {
    id: "018f0000-0000-7000-8000-000000000001",
    email: "owner@venue.local",
    display_name: "Owner",
    role: "owner",
  },
  permissions: ["view_fleet", "acknowledge_alerts"],
};

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("api client", () => {
  it("returns the parsed session when the contract matches", async () => {
    stubFetch(() => respond(200, SESSION));
    const session = await api.me();
    expect(session.user.role).toBe("owner");
    expect(session.permissions).toContain("view_fleet");
  });

  it("refuses a response that does not match the contract", async () => {
    // A server from a newer or older build must not half-render.
    stubFetch(() => respond(200, { user: { id: "not-a-uuid" }, permissions: [] }));
    await expect(api.me()).rejects.toMatchObject({
      name: "ApiRequestError",
      code: "invalid_response",
    });
  });

  it("reports a lost session once and keeps the server's message", async () => {
    stubFetch(() => respond(401, { code: "unauthorized", message: "Sign in." }));
    const listener = vi.fn();
    const unsubscribe = onUnauthorized(listener);

    const error = await api.overview().catch((caught: unknown) => caught);
    expect(error).toBeInstanceOf(ApiRequestError);
    expect((error as ApiRequestError).status).toBe(401);
    expect((error as ApiRequestError).message).toBe("Sign in.");
    expect(listener).toHaveBeenCalledTimes(1);

    unsubscribe();
    await api.overview().catch(() => undefined);
    expect(listener).toHaveBeenCalledTimes(1);
  });

  it("does not signal a lost session for the login request itself", async () => {
    stubFetch(() => respond(401, { code: "invalid_credentials", message: "Invalid." }));
    const listener = vi.fn();
    const unsubscribe = onUnauthorized(listener);

    await expect(api.login("a@b.c", "wrong")).rejects.toBeInstanceOf(ApiRequestError);
    expect(listener).not.toHaveBeenCalled();
    unsubscribe();
  });

  it("surfaces the retry delay on a throttled login", async () => {
    stubFetch(() =>
      respond(
        429,
        { code: "too_many_attempts", message: "Too many attempts." },
        { "Retry-After": "42" },
      ),
    );
    const error = await api.login("a@b.c", "wrong").catch((caught: unknown) => caught);
    expect((error as ApiRequestError).retryAfterSeconds).toBe(42);
  });

  it("turns an unreachable server into a network error, not a crash", async () => {
    stubFetch(() => {
      throw new TypeError("fetch failed");
    });
    await expect(api.health()).rejects.toMatchObject({
      status: 0,
      code: "network_error",
    });
  });

  it("sends the session cookie with same-origin credentials", async () => {
    const fetchMock = stubFetch(() => respond(200, SESSION));
    await api.me();
    const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(init.credentials).toBe("same-origin");
  });
});
