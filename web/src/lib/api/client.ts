import { z } from "zod";

import {
  alertDetailSchema,
  alertRulesSchema,
  alertsSchema,
  auditSchema,
  eventsSchema,
  healthSchema,
  overviewSchema,
  pcDetailSchema,
  pcsSchema,
  sessionSchema,
  transitionResultSchema,
  wsTicketSchema,
  apiErrorSchema,
} from "./schemas";
import type { AlertState, Session } from "./schemas";

const API_BASE = "/api/v1";

/** Filters accepted by the event-history endpoint. */
export interface EventFilters {
  pcId?: string;
  kind?: string;
  since?: string;
  until?: string;
  cursor?: string;
  limit?: number;
}

/** A request failed in a way the caller can explain to the operator. */
export class ApiRequestError extends Error {
  readonly status: number;
  readonly code: string;
  readonly retryAfterSeconds: number | null;

  constructor(
    status: number,
    code: string,
    message: string,
    retryAfterSeconds: number | null = null,
  ) {
    super(message);
    this.name = "ApiRequestError";
    this.status = status;
    this.code = code;
    this.retryAfterSeconds = retryAfterSeconds;
  }
}

/** True when the error means "no usable session", not "the request failed". */
export function isUnauthorized(error: unknown): boolean {
  return error instanceof ApiRequestError && error.status === 401;
}

type UnauthorizedListener = () => void;
const unauthorizedListeners = new Set<UnauthorizedListener>();

/**
 * Registers a listener for a session that has become unusable.
 *
 * The API client does not navigate or import the router: it reports the fact,
 * and the authenticated layout decides what to do. That keeps the client usable
 * from tests and from a future worker without a router in scope.
 */
export function onUnauthorized(listener: UnauthorizedListener): () => void {
  unauthorizedListeners.add(listener);
  return () => unauthorizedListeners.delete(listener);
}

function notifyUnauthorized(): void {
  for (const listener of unauthorizedListeners) {
    listener();
  }
}

interface RequestOptions extends RequestInit {
  /** Suppresses the session-lost signal, for requests made before a session exists. */
  skipUnauthorizedSignal?: boolean;
}

async function parseBody(response: Response): Promise<unknown> {
  const text = await response.text();
  if (text.length === 0) return null;
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return null;
  }
}

async function request<T>(
  path: string,
  schema: z.ZodType<T>,
  options: RequestOptions = {},
  base: string = API_BASE,
): Promise<T> {
  const { skipUnauthorizedSignal = false, ...init } = options;
  let response: Response;
  try {
    response = await fetch(`${base}${path}`, {
      ...init,
      // Same-origin is production and development: the session cookie is never
      // sent to another host, and CORS is not part of the deployment.
      credentials: "same-origin",
      headers: {
        Accept: "application/json",
        ...(init.body === undefined ? {} : { "Content-Type": "application/json" }),
        ...init.headers,
      },
    });
  } catch {
    throw new ApiRequestError(0, "network_error", "The server could not be reached.");
  }

  const body = await parseBody(response);

  if (!response.ok) {
    if (response.status === 401 && !skipUnauthorizedSignal) {
      notifyUnauthorized();
    }
    const parsedError = apiErrorSchema.safeParse(body);
    const retryAfter = Number.parseInt(response.headers.get("Retry-After") ?? "", 10);
    throw new ApiRequestError(
      response.status,
      parsedError.success ? parsedError.data.code : "request_failed",
      parsedError.success
        ? parsedError.data.message
        : `The server answered ${response.status}.`,
      Number.isFinite(retryAfter) ? retryAfter : null,
    );
  }

  const parsed = schema.safeParse(body);
  if (!parsed.success) {
    // A response that does not match the contract is not rendered with missing
    // fields; it is refused, because guessing is how a wrong number reaches an
    // operator who is about to make a decision with it.
    throw new ApiRequestError(
      0,
      "invalid_response",
      "The server sent a response this dashboard does not understand. It may be out of date.",
    );
  }
  return parsed.data;
}

function alertPath(id: string, action?: "acknowledge" | "resolve"): string {
  const suffix = action === undefined ? "" : `/${action}`;
  return `/alerts/${encodeURIComponent(id)}${suffix}`;
}

function eventQuery(filters: EventFilters): string {
  const query = new URLSearchParams();
  if (filters.pcId !== undefined) query.set("pc_id", filters.pcId);
  if (filters.kind !== undefined) query.set("kind", filters.kind);
  if (filters.since !== undefined) query.set("since", filters.since);
  if (filters.until !== undefined) query.set("until", filters.until);
  if (filters.cursor !== undefined) query.set("cursor", filters.cursor);
  if (filters.limit !== undefined) query.set("limit", String(filters.limit));
  const encoded = query.toString();
  return encoded.length === 0 ? "" : `?${encoded}`;
}

export const api = {
  health: (): Promise<z.infer<typeof healthSchema>> =>
    request("/healthz", healthSchema, {}, ""),

  me: (): Promise<Session> =>
    request("/auth/me", sessionSchema, { skipUnauthorizedSignal: true }),

  login: (email: string, password: string): Promise<Session> =>
    request(
      "/auth/login",
      sessionSchema,
      {
        method: "POST",
        body: JSON.stringify({ email, password }),
        skipUnauthorizedSignal: true,
      },
    ),

  logout: (): Promise<{ status: string }> =>
    request("/auth/logout", z.object({ status: z.string() }), { method: "POST" }),

  wsTicket: (): Promise<z.infer<typeof wsTicketSchema>> =>
    request("/auth/ws-ticket", wsTicketSchema, { method: "POST" }),

  overview: (): Promise<z.infer<typeof overviewSchema>> =>
    request("/overview", overviewSchema),

  alerts: (state?: AlertState): Promise<z.infer<typeof alertsSchema>> =>
    request(
      state === undefined ? "/alerts" : `/alerts?state=${encodeURIComponent(state)}`,
      alertsSchema,
    ),

  alert: (id: string): Promise<z.infer<typeof alertDetailSchema>> =>
    request(alertPath(id), alertDetailSchema),

  acknowledge: (id: string, reason: string): Promise<z.infer<typeof transitionResultSchema>> =>
    request(alertPath(id, "acknowledge"), transitionResultSchema, {
      method: "POST",
      body: JSON.stringify({ reason }),
    }),

  resolve: (id: string, reason: string): Promise<z.infer<typeof transitionResultSchema>> =>
    request(alertPath(id, "resolve"), transitionResultSchema, {
      method: "POST",
      body: JSON.stringify({ reason }),
    }),

  alertRules: (): Promise<z.infer<typeof alertRulesSchema>> =>
    request("/alert-rules", alertRulesSchema),

  pcs: (): Promise<z.infer<typeof pcsSchema>> => request("/pcs", pcsSchema),

  pc: (id: string): Promise<z.infer<typeof pcDetailSchema>> =>
    request(`/pcs/${encodeURIComponent(id)}`, pcDetailSchema),

  events: (filters: EventFilters = {}): Promise<z.infer<typeof eventsSchema>> =>
    request(`/events${eventQuery(filters)}`, eventsSchema),

  audit: (limit = 100): Promise<z.infer<typeof auditSchema>> =>
    request(`/audit?limit=${String(limit)}`, auditSchema),
};

export type { LiveMessage } from "./schemas";
