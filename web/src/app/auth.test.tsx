import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router";
import type { ReactElement, ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { api } from "../lib/api/client";
import { AuthProvider, useAuth } from "./auth";
import { ProtectedLayout } from "./ProtectedLayout";
import { createQueryClient } from "./query";
import { LoginPage } from "../routes/LoginPage";

vi.mock("../components/layout/AppShell", () => ({
  AppShell: ({ children }: { children: ReactNode }) => <div>{children}</div>,
}));

const SESSION = {
  user: {
    id: "018f0000-0000-7000-8000-000000000001",
    email: "owner@venue.local",
    display_name: "Venue Owner",
    role: "owner" as const,
  },
  permissions: ["view_fleet", "acknowledge_alerts", "view_audit"] as const,
};

function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

interface FakeServer {
  calls: Array<{ path: string; method: string; body: string | null }>;
}

/**
 * A tiny router for the API paths these tests touch.
 *
 * `handlers` is keyed by path, which keeps each test's intent visible: the
 * session endpoint answers this, the login endpoint answers that.
 */
function fakeServer(handlers: Record<string, () => Response>): FakeServer {
  const calls: FakeServer["calls"] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
      const raw =
        typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      const path = new URL(raw, "http://localhost").pathname;
      calls.push({ path, method: init?.method ?? "GET", body: init?.body as string | null });
      const handler = handlers[path];
      return handler === undefined
        ? json(404, { code: "not_found", message: "No such endpoint." })
        : handler();
    }),
  );
  return { calls };
}

function Shell(): ReactElement {
  return (
    <Routes>
      <Route path="/login" element={<LoginPage />} />
      <Route element={<ProtectedLayout />}>
        <Route path="/" element={<h1>Venue overview</h1>} />
        <Route path="/alerts" element={<ExpiryProbe />} />
        <Route path="/leave" element={<LogoutProbe />} />
      </Route>
    </Routes>
  );
}

function ExpiryProbe() {
  return (
    <button
      type="button"
      onClick={() => {
        void api.overview().catch(() => undefined);
      }}
    >
      Force a request
    </button>
  );
}

function LogoutProbe() {
  const { logout } = useAuth();
  return (
    <button
      type="button"
      onClick={() => {
        void logout();
      }}
    >
      Sign out now
    </button>
  );
}

function renderAt(path: string) {
  const client = createQueryClient();
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[path]}>
        <AuthProvider>
          <Shell />
        </AuthProvider>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("session handling", () => {
  it("restores an existing session and shows the protected screen", async () => {
    fakeServer({ "/api/v1/auth/me": () => json(200, SESSION) });
    renderAt("/");
    expect(await screen.findByRole("heading", { name: "Venue overview" })).toBeInTheDocument();
  });

  it("sends the operator to the login screen when there is no session", async () => {
    fakeServer({
      "/api/v1/auth/me": () => json(401, { code: "unauthorized", message: "Sign in." }),
    });
    renderAt("/");
    expect(
      await screen.findByRole("heading", { name: "Operator sign-in" }),
    ).toBeInTheDocument();
    // The split sign-in page is one main landmark, so axe's landmark-one-main
    // and region rules pass without a wrapper element.
    expect(screen.getByRole("main")).toContainElement(
      screen.getByRole("heading", { name: "Operator sign-in" }),
    );
  });

  it("logs in, replaces the session and reaches the requested screen", async () => {
    let signedIn = false;
    const server = fakeServer({
      "/api/v1/auth/me": () =>
        signedIn
          ? json(200, SESSION)
          : json(401, { code: "unauthorized", message: "Sign in." }),
      "/api/v1/auth/login": () => {
        signedIn = true;
        return json(200, SESSION);
      },
    });

    renderAt("/");
    await screen.findByRole("heading", { name: "Operator sign-in" });

    const user = userEvent.setup();
    await user.type(screen.getByLabelText("Email"), "owner@venue.local");
    await user.type(screen.getByLabelText("Password"), "correct horse battery staple");
    await user.click(screen.getByRole("button", { name: "Sign in" }));

    expect(await screen.findByRole("heading", { name: "Venue overview" })).toBeInTheDocument();
    const login = server.calls.find((call) => call.path === "/api/v1/auth/login");
    expect(login?.method).toBe("POST");
    expect(JSON.parse(login?.body ?? "{}")).toEqual({
      email: "owner@venue.local",
      password: "correct horse battery staple",
    });
  });

  it("shows the server's refusal without leaving the login screen", async () => {
    fakeServer({
      "/api/v1/auth/me": () => json(401, { code: "unauthorized", message: "Sign in." }),
      "/api/v1/auth/login": () =>
        json(401, { code: "invalid_credentials", message: "Invalid credentials." }),
    });

    renderAt("/");
    await screen.findByRole("heading", { name: "Operator sign-in" });

    const user = userEvent.setup();
    await user.type(screen.getByLabelText("Email"), "owner@venue.local");
    await user.type(screen.getByLabelText("Password"), "wrong");
    await user.click(screen.getByRole("button", { name: "Sign in" }));

    expect(await screen.findByText("Invalid credentials.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Operator sign-in" })).toBeInTheDocument();
  });

  it("returns to the login screen when a request reports an expired session", async () => {
    let expired = false;
    fakeServer({
      "/api/v1/auth/me": () => json(200, SESSION),
      "/api/v1/overview": () => {
        expired = true;
        return json(401, { code: "unauthorized", message: "Your session expired." });
      },
    });

    renderAt("/alerts");
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Force a request" }));

    await waitFor(() => {
      expect(expired).toBe(true);
    });
    expect(
      await screen.findByRole("heading", { name: "Operator sign-in" }),
    ).toBeInTheDocument();
  });

  it("clears the session on sign-out", async () => {
    fakeServer({
      "/api/v1/auth/me": () => json(200, SESSION),
      "/api/v1/auth/logout": () => json(200, { status: "signed_out" }),
    });

    renderAt("/leave");
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Sign out now" }));

    expect(
      await screen.findByRole("heading", { name: "Operator sign-in" }),
    ).toBeInTheDocument();
  });
});

