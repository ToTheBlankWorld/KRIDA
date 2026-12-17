import type { z } from "zod";

import {
  alertDetailSchema,
  alertRulesSchema,
  alertsSchema,
  assetImportResultSchema,
  assetSchema,
  assetsSchema,
  auditSchema,
  eventsSchema,
  healthSchema,
  healthSeriesSchema,
  overviewSchema,
  pcDetailSchema,
  pcsSchema,
  policySchema,
  sessionDetailSchema,
  sessionSchema,
  sessionsSchema,
  transitionResultSchema,
  wsTicketSchema,
  apiErrorSchema,
  alertRuleSchema,
  createdEnrollmentTokenSchema,
  createUserResultSchema,
  customerSessionSchema,
  enrollmentTokensSchema,
  statusResultSchema,
  usersSchema,
} from "./schemas";
import type {
  AlertState,
  AssetImportResult,
  AssetState,
  DeviceCategory,
  HealthRange,
  Role,
  Session,
  Severity,
} from "./schemas";

const API_BASE = "/api/v1";

/** Filters accepted by the event-history endpoint. */
export interface EventFilters {
  pcId?: string;
  kind?: string;
  /** Free text matched against the PC name, the kind and the stored payload. */
  q?: string;
  since?: string;
  until?: string;
  cursor?: string;
  limit?: number;
}

/** Filters accepted by the audit trail. */
export interface AuditFilters {
  /** Exact action code, for example `auth.login`. */
  action?: string;
  /** Substring matched against the acting operator's email. */
  actor?: string;
  /** Target identifier or target type. */
  target?: string;
  /** Free text matched against the action and the structured detail. */
  q?: string;
  since?: string;
  until?: string;
  limit?: number;
  offset?: number;
}

/** Columns the fleet list can be ordered by. */
export type FleetSort = "name" | "status" | "last_seen" | "devices" | "alerts" | "enrolled";

/** Columns the inventory list can be ordered by. */
export type AssetSort = "label" | "category" | "state" | "assigned" | "registered";

/** Filters accepted by the fleet list. */
export interface FleetFilters {
  /** Substring matched against name and location. */
  q?: string;
  status?: "online" | "offline" | "revoked" | "all";
  sort?: FleetSort;
  dir?: "asc" | "desc";
  limit?: number;
  offset?: number;
}

/** Filters accepted by the alert queue. */
export interface AlertFilters {
  state?: AlertState | "all";
  severity?: Severity | "all";
  kind?: string;
  pcId?: string;
  limit?: number;
  offset?: number;
}

/** Filters accepted by the inventory list. */
export interface InventoryFilters {
  q?: string;
  category?: DeviceCategory | "all";
  state?: AssetState | "all";
  pcId?: string;
  /** Only the rows the register and the fleet disagree about. */
  attention?: boolean;
  sort?: AssetSort;
  dir?: "asc" | "desc";
  limit?: number;
  offset?: number;
}

/** What registering a peripheral sends. */
export interface RegisterAssetInput {
  label?: string;
  category?: DeviceCategory;
  serial?: string;
  notes?: string;
  pcId?: string;
  /** Registers a peripheral the fleet already reports, adopting its serial. */
  deviceId?: string;
}

/** What editing a peripheral sends. An empty string clears a serial or note. */
export interface UpdateAssetInput {
  label?: string;
  category?: DeviceCategory;
  serial?: string;
  notes?: string;
}

/** Filters accepted by the session list. */
export interface SessionFilters {
  state?: "active" | "ended" | "all";
  pcId?: string;
  /** Substring matched against the customer label. */
  q?: string;
  limit?: number;
  offset?: number;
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

/**
 * Builds a query string, dropping absent and blank values.
 *
 * `all` is translated by the callers, not here: the server rejects an unknown
 * code rather than treating it as "no filter", so sending `state=all` would be a
 * 400 that looks like the UI is broken.
 */
function queryString(params: Record<string, string | number | undefined>): string {
  const query = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value === undefined || value === "") continue;
    query.set(key, String(value));
  }
  const encoded = query.toString();
  return encoded.length === 0 ? "" : `?${encoded}`;
}

function eventQuery(filters: EventFilters): string {
  return queryString({
    pc_id: filters.pcId,
    kind: filters.kind,
    q: filters.q,
    since: filters.since,
    until: filters.until,
    cursor: filters.cursor,
    limit: filters.limit,
  });
}

function auditQuery(filters: AuditFilters): string {
  return queryString({
    action: filters.action,
    actor: filters.actor,
    target: filters.target,
    q: filters.q,
    since: filters.since,
    until: filters.until,
    limit: filters.limit,
    offset: filters.offset,
  });
}

function inventoryQuery(filters: InventoryFilters): string {
  return queryString({
    q: filters.q,
    category: filterValue(filters.category),
    state: filterValue(filters.state),
    pc_id: filters.pcId,
    attention: filters.attention === true ? "true" : undefined,
    sort: filters.sort,
    dir: filters.dir,
    limit: filters.limit,
    offset: filters.offset,
  });
}

/**
 * Where the browser downloads an export from.
 *
 * A plain same-origin link rather than a fetch: the response is a file, and
 * letting the browser handle it means the session cookie rides along and the
 * download survives the operator navigating away. The API base is included
 * because the dashboard may be mounted under a path prefix.
 */
export function eventsExportPath(filters: EventFilters = {}): string {
  return `${API_BASE}/events/export${eventQuery({
    ...filters,
    cursor: undefined,
    limit: undefined,
  })}`;
}

/** The audit export's address, for the same reason as [`eventsExportPath`]. */
export function auditExportPath(filters: AuditFilters = {}): string {
  return `${API_BASE}/audit/export${auditQuery({
    ...filters,
    limit: undefined,
    offset: undefined,
  })}`;
}

/** The inventory export's address, with the screen's filters but not its page. */
export function inventoryExportPath(filters: InventoryFilters = {}): string {
  return `${API_BASE}/inventory/export${inventoryQuery({
    ...filters,
    limit: undefined,
    offset: undefined,
  })}`;
}

/** The blank CSV template an operator downloads before an import. */
export function inventoryTemplatePath(): string {
  return `${API_BASE}/inventory/import-template`;
}

/** Drops an `all` sentinel so the parameter is simply absent. */
function filterValue<T extends string>(value: T | "all" | undefined): T | undefined {
  return value === undefined || value === "all" ? undefined : value;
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
    request("/auth/logout", statusResultSchema, { method: "POST" }),

  changePassword: (
    currentPassword: string,
    newPassword: string,
  ): Promise<z.infer<typeof statusResultSchema>> =>
    request("/auth/password", statusResultSchema, {
      method: "POST",
      body: JSON.stringify({
        current_password: currentPassword,
        new_password: newPassword,
      }),
    }),

  wsTicket: (): Promise<z.infer<typeof wsTicketSchema>> =>
    request("/auth/ws-ticket", wsTicketSchema, { method: "POST" }),

  users: (): Promise<z.infer<typeof usersSchema>> => request("/users", usersSchema),

  createUser: (input: {
    email: string;
    displayName: string;
    password: string;
    role: Role;
  }): Promise<z.infer<typeof createUserResultSchema>> =>
    request("/users", createUserResultSchema, {
      method: "POST",
      body: JSON.stringify({
        email: input.email,
        display_name: input.displayName,
        password: input.password,
        role: input.role,
      }),
    }),

  deactivateUser: (id: string): Promise<z.infer<typeof statusResultSchema>> =>
    request(`/users/${encodeURIComponent(id)}/deactivate`, statusResultSchema, {
      method: "POST",
    }),

  enrollmentTokens: (): Promise<z.infer<typeof enrollmentTokensSchema>> =>
    request("/enrollment-tokens", enrollmentTokensSchema),

  createEnrollmentToken: (input: {
    label: string;
    hours: number;
  }): Promise<z.infer<typeof createdEnrollmentTokenSchema>> =>
    request("/enrollment-tokens", createdEnrollmentTokenSchema, {
      method: "POST",
      body: JSON.stringify({ label: input.label, hours: input.hours }),
    }),

  overview: (): Promise<z.infer<typeof overviewSchema>> =>
    request("/overview", overviewSchema),

  alerts: (filters: AlertFilters = {}): Promise<z.infer<typeof alertsSchema>> =>
    request(
      `/alerts${queryString({
        state: filterValue(filters.state),
        severity: filterValue(filters.severity),
        kind: filters.kind,
        pc_id: filters.pcId,
        limit: filters.limit,
        offset: filters.offset,
      })}`,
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

  pcs: (filters: FleetFilters = {}): Promise<z.infer<typeof pcsSchema>> =>
    request(
      `/pcs${queryString({
        q: filters.q,
        status: filterValue(filters.status),
        sort: filters.sort,
        dir: filters.dir,
        limit: filters.limit,
        offset: filters.offset,
      })}`,
      pcsSchema,
    ),

  pc: (id: string): Promise<z.infer<typeof pcDetailSchema>> =>
    request(`/pcs/${encodeURIComponent(id)}`, pcDetailSchema),

  inventory: (filters: InventoryFilters = {}): Promise<z.infer<typeof assetsSchema>> =>
    request(`/inventory${inventoryQuery(filters)}`, assetsSchema),

  /**
   * Imports a CSV file as new peripherals.
   *
   * The body is sent as `text/csv` rather than JSON. The explicit header wins
   * over the client's default so the server's content-type check accepts it.
   */
  importInventory: (csv: string): Promise<AssetImportResult> =>
    request("/inventory/import", assetImportResultSchema, {
      method: "POST",
      body: csv,
      headers: { "Content-Type": "text/csv; charset=utf-8" },
    }),

  registerAsset: (input: RegisterAssetInput): Promise<z.infer<typeof assetSchema>> =>
    request("/inventory", assetSchema, {
      method: "POST",
      body: JSON.stringify({
        label: input.label,
        category: input.category,
        serial: input.serial,
        notes: input.notes,
        pc_id: input.pcId,
        device_id: input.deviceId,
      }),
    }),

  updateAsset: (id: string, input: UpdateAssetInput): Promise<z.infer<typeof assetSchema>> =>
    request(`/inventory/${encodeURIComponent(id)}`, assetSchema, {
      method: "PATCH",
      body: JSON.stringify(input),
    }),

  assignAsset: (id: string, pcId: string): Promise<z.infer<typeof assetSchema>> =>
    request(`/inventory/${encodeURIComponent(id)}/assign`, assetSchema, {
      method: "POST",
      body: JSON.stringify({ pc_id: pcId }),
    }),

  unassignAsset: (id: string): Promise<z.infer<typeof assetSchema>> =>
    request(`/inventory/${encodeURIComponent(id)}/unassign`, assetSchema, { method: "POST" }),

  retireAsset: (id: string): Promise<z.infer<typeof assetSchema>> =>
    request(`/inventory/${encodeURIComponent(id)}/retire`, assetSchema, { method: "POST" }),

  restoreAsset: (id: string): Promise<z.infer<typeof assetSchema>> =>
    request(`/inventory/${encodeURIComponent(id)}/restore`, assetSchema, { method: "POST" }),

  events: (filters: EventFilters = {}): Promise<z.infer<typeof eventsSchema>> =>
    request(`/events${eventQuery(filters)}`, eventsSchema),

  audit: (filters: AuditFilters = {}): Promise<z.infer<typeof auditSchema>> =>
    request(`/audit${auditQuery(filters)}`, auditSchema),

  /**
   * One PC's sampled health history.
   *
   * The server buckets the series, so the browser asks for a range code and
   * never for a bucket size of its own choosing.
   */
  hostHealth: (pcId: string, range: HealthRange): Promise<z.infer<typeof healthSeriesSchema>> =>
    request(
      `/pcs/${encodeURIComponent(pcId)}/health${queryString({ range })}`,
      healthSeriesSchema,
    ),

  // --- Customer sessions ------------------------------------------------

  sessions: (filters: SessionFilters = {}): Promise<z.infer<typeof sessionsSchema>> =>
    request(
      `/sessions${queryString({
        state: filterValue(filters.state),
        pc_id: filters.pcId,
        q: filters.q,
        limit: filters.limit,
        offset: filters.offset,
      })}`,
      sessionsSchema,
    ),

  session: (id: string): Promise<z.infer<typeof sessionDetailSchema>> =>
    request(`/sessions/${encodeURIComponent(id)}`, sessionDetailSchema),

  /** Opens a rental. `minutes` omitted means open-ended. */
  startSession: (input: {
    pcId: string;
    customer: string;
    minutes?: number;
  }): Promise<z.infer<typeof customerSessionSchema>> =>
    request("/sessions", customerSessionSchema, {
      method: "POST",
      body: JSON.stringify({
        pc_id: input.pcId,
        customer: input.customer,
        minutes: input.minutes,
      }),
    }),

  extendSession: (id: string, minutes: number): Promise<z.infer<typeof customerSessionSchema>> =>
    request(`/sessions/${encodeURIComponent(id)}/extend`, customerSessionSchema, {
      method: "POST",
      body: JSON.stringify({ minutes }),
    }),

  endSession: (
    id: string,
    reason: "customer_left" | "operator_ended",
    note?: string,
  ): Promise<z.infer<typeof customerSessionSchema>> =>
    request(`/sessions/${encodeURIComponent(id)}/end`, customerSessionSchema, {
      method: "POST",
      body: JSON.stringify({ reason, note }),
    }),

  policy: (): Promise<z.infer<typeof policySchema>> => request("/settings/policy", policySchema),

  updatePolicy: (input: {
    enabled: boolean;
    warningAfterSecs: number;
    graceSecs: number;
  }): Promise<z.infer<typeof policySchema>> =>
    request("/settings/policy", policySchema, {
      method: "PATCH",
      body: JSON.stringify({
        enabled: input.enabled,
        warning_after_secs: input.warningAfterSecs,
        grace_secs: input.graceSecs,
      }),
    }),

  updateAlertRule: (
    kind: string,
    input: {
      severity?: string;
      sessionSeverity?: string;
      verificationSecs?: number;
      cooldownSecs?: number;
      enabled?: boolean;
    },
  ): Promise<z.infer<typeof alertRuleSchema>> =>
    request(`/alert-rules/${encodeURIComponent(kind)}`, alertRuleSchema, {
      method: "PATCH",
      body: JSON.stringify({
        severity: input.severity,
        session_severity: input.sessionSeverity,
        verification_secs: input.verificationSecs,
        cooldown_secs: input.cooldownSecs,
        enabled: input.enabled,
      }),
    }),
};

export type { LiveMessage } from "./schemas";
