
import { stubGlobal, unstubAllGlobals } from "../../test/globals";
import { api, ApiRequestError, onUnauthorized } from "./client";

function respond(status: number, body: unknown, headers: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json", ...headers },
  });
}

function stubFetch(handler: () => Response | Promise<Response>): ReturnType<typeof jest.fn> {
  const fetchMock = jest.fn(handler);
  stubGlobal("fetch", fetchMock);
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
  unstubAllGlobals();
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
    const listener = jest.fn();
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
    const listener = jest.fn();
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

  it("sends the password change with both passwords", async () => {
    const fetchMock = stubFetch(() => respond(200, { status: "ok" }));
    await api.changePassword("current-one-123", "next-password-456");
    const [input, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(input).toBe("/api/v1/auth/password");
    expect(init.method).toBe("POST");
    expect(JSON.parse(init.body as string)).toEqual({
      current_password: "current-one-123",
      new_password: "next-password-456",
    });
  });

  it("sends the snake_case operator fields the server expects", async () => {
    const fetchMock = stubFetch(() =>
      respond(200, {
        id: "018f0000-0000-7000-8000-000000000004",
        email: "new@venue.local",
        role: "manager",
      }),
    );
    await api.createUser({
      email: "new@venue.local",
      displayName: "New Person",
      password: "a-long-initial-password",
      role: "manager",
    });
    const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(JSON.parse(init.body as string)).toEqual({
      email: "new@venue.local",
      display_name: "New Person",
      password: "a-long-initial-password",
      role: "manager",
    });
  });

  it("sends the enrolment token label and lifetime", async () => {
    const fetchMock = stubFetch(() =>
      respond(200, {
        id: "018f0000-0000-7000-8000-000000000005",
        label: "Floor 2 – PC-12",
        token: "secret",
        expires_at: "2026-12-17T10:00:00Z",
      }),
    );
    await api.createEnrollmentToken({ label: "Floor 2 – PC-12", hours: 48 });
    const [input, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(input).toBe("/api/v1/enrollment-tokens");
    expect(JSON.parse(init.body as string)).toEqual({ label: "Floor 2 – PC-12", hours: 48 });
  });

  it("sends both session contexts when updating an alert rule", async () => {
    const fetchMock = stubFetch(() =>
      respond(200, {
        kind: "peripheral_removed",
        title: "Peripheral removed",
        severity: "info",
        session_severity: "warning",
        default_severity: "warning",
        default_session_severity: "critical",
        verification_secs: 5,
        cooldown_secs: 60,
        enabled: true,
        updated_at: "2026-12-16T10:00:00Z",
      }),
    );
    await api.updateAlertRule("peripheral_removed", {
      severity: "info",
      sessionSeverity: "warning",
      verificationSecs: 5,
      cooldownSecs: 60,
      enabled: true,
    });
    const [input, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(input).toBe("/api/v1/alert-rules/peripheral_removed");
    expect(init.method).toBe("PATCH");
    expect(JSON.parse(init.body as string)).toEqual({
      severity: "info",
      session_severity: "warning",
      verification_secs: 5,
      cooldown_secs: 60,
      enabled: true,
    });
  });

  it("reports a taken email as the server's refusal", async () => {
    stubFetch(() =>
      respond(409, { code: "email_taken", message: "An account with that email already exists." }),
    );
    await expect(
      api.createUser({
        email: "owner@venue.local",
        displayName: "Duplicate",
        password: "a-long-initial-password",
        role: "viewer",
      }),
    ).rejects.toMatchObject({ status: 409, code: "email_taken" });
  });

  it("sends a CSV import as text/csv and returns the validated summary", async () => {
    const fetchMock = stubFetch(() =>
      respond(200, { imported: 3, assigned: 2, with_serial: 2 }),
    );
    const result = await api.importInventory("label,category\nKB-01,keyboard\n");
    expect(result).toEqual({ imported: 3, assigned: 2, with_serial: 2 });
    const [input, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(input).toBe("/api/v1/inventory/import");
    expect(init.method).toBe("POST");
    expect(init.body).toBe("label,category\nKB-01,keyboard\n");
    const headers = new Headers(init.headers);
    expect(headers.get("Content-Type")).toBe("text/csv; charset=utf-8");
  });

  it("passes an import row error back to the dialog", async () => {
    stubFetch(() =>
      respond(400, {
        code: "invalid_import",
        message: "The import could not be saved: row 2: Unknown peripheral category.",
      }),
    );
    await expect(api.importInventory("label,category\nKB,teapot\n")).rejects.toMatchObject({
      status: 400,
      code: "invalid_import",
      message: "The import could not be saved: row 2: Unknown peripheral category.",
    });
  });
});
