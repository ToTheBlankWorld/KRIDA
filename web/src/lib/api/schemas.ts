import { z } from "zod";

// The dashboard is served under `script-src 'self'` with no `unsafe-eval`.
// Zod's default JIT mode probes `new Function` at first parse; the probe is
// caught and falls back, but the browser still reports a CSP violation for it.
// Disabling JIT up front keeps the console and CSP reports clean.
z.config({ jitless: true });

/**
 * The wire contract.
 *
 * Every response is parsed through one of these schemas before the UI sees it.
 * The schema is the single source of truth for both the runtime check and the
 * TypeScript type (`z.infer`), so a field cannot be added to a type without
 * also being accepted at runtime, and an unexpected shape fails loudly at the
 * boundary instead of rendering `undefined` three components deep.
 */

export const permissionSchema = z.enum([
  "view_fleet",
  "manage_devices",
  "acknowledge_alerts",
  "manage_users",
  "manage_settings",
  "view_audit",
  "export_data",
  "manage_sessions",
]);

export type Permission = z.infer<typeof permissionSchema>;

export const roleSchema = z.enum(["owner", "manager", "technician", "viewer"]);
export type Role = z.infer<typeof roleSchema>;

export const userSchema = z.object({
  id: z.uuid(),
  email: z.string(),
  display_name: z.string(),
  role: roleSchema,
});

export type User = z.infer<typeof userSchema>;

export const sessionSchema = z.object({
  user: userSchema,
  permissions: z.array(permissionSchema),
});

export type Session = z.infer<typeof sessionSchema>;

export const healthSchema = z.object({
  product: z.string(),
  version: z.string(),
  protocol_version: z.number(),
  status: z.string(),
});

export type Health = z.infer<typeof healthSchema>;

export const overviewSchema = z.object({
  online: z.number(),
  offline: z.number(),
  devices_present: z.number(),
  open_alerts: z.number(),
  critical_alerts: z.number(),
  events_24h: z.number(),
});

export type Overview = z.infer<typeof overviewSchema>;

export const severitySchema = z.enum(["info", "warning", "critical"]);
export const alertStateSchema = z.enum(["open", "acknowledged", "resolved"]);

export type Severity = z.infer<typeof severitySchema>;
export type AlertState = z.infer<typeof alertStateSchema>;

export const alertSchema = z.object({
  id: z.uuid(),
  pc_id: z.uuid(),
  pc_name: z.string(),
  device_id: z.uuid().nullable(),
  kind: z.string(),
  title: z.string().nullable(),
  severity: severitySchema,
  state: alertStateSchema,
  detail: z.string(),
  event_id: z.uuid().nullable(),
  created_at: z.string(),
  updated_at: z.string(),
});

export type Alert = z.infer<typeof alertSchema>;

export const alertsSchema = z.object({
  alerts: z.array(alertSchema),
  total: z.number(),
  limit: z.number(),
  offset: z.number(),
});

export const transitionSchema = z.object({
  from: alertStateSchema,
  to: alertStateSchema,
  actor_kind: z.string(),
  actor_name: z.string().nullable(),
  reason: z.string(),
  created_at: z.string(),
});

export type Transition = z.infer<typeof transitionSchema>;

export const evidenceSchema = z.object({
  id: z.uuid(),
  kind: z.string(),
  occurred_at: z.string(),
  payload: z.unknown(),
});

export const alertDetailSchema = z.object({
  alert: alertSchema,
  transitions: z.array(transitionSchema),
  evidence: evidenceSchema.nullable(),
});

export type AlertDetail = z.infer<typeof alertDetailSchema>;

export const transitionResultSchema = z.object({
  status: z.string(),
  state: alertStateSchema,
  from: alertStateSchema,
});

export const alertRuleSchema = z.object({
  kind: z.string(),
  title: z.string().nullable(),
  severity: severitySchema,
  session_severity: severitySchema,
  default_severity: severitySchema.nullable(),
  default_session_severity: severitySchema.nullable(),
  verification_secs: z.number(),
  cooldown_secs: z.number(),
  enabled: z.boolean(),
  updated_at: z.string(),
});

export type AlertRule = z.infer<typeof alertRuleSchema>;

export const alertRulesSchema = z.object({ rules: z.array(alertRuleSchema) });

export const eventSchema = z.object({
  id: z.uuid(),
  pc_id: z.uuid(),
  pc_name: z.string(),
  device_id: z.uuid().nullable(),
  kind: z.string(),
  occurred_at: z.string(),
  received_at: z.string(),
  payload: z.unknown(),
});

export type EventRecord = z.infer<typeof eventSchema>;

export const eventsSchema = z.object({
  events: z.array(eventSchema),
  next_cursor: z.string().nullable(),
  // Retention travels with the page so an empty table is never read as "nothing
  // happened": it may simply be older than the window. `days: null` would mean
  // the history is kept forever, which is not a state this server has.
  retention: z.object({
    days: z.number(),
    oldest_occurred_at: z.string().nullable(),
    newest_occurred_at: z.string().nullable(),
  }),
  // The row cap an export enforces. The screen warns with the server's own
  // number so the two cannot drift apart.
  export_limit: z.number(),
});

export type EventPage = z.infer<typeof eventsSchema>;

export const pcSummarySchema = z.object({
  id: z.uuid(),
  name: z.string(),
  os_version: z.string().nullable(),
  agent_version: z.string().nullable(),
  location: z.string().nullable(),
  status: z.enum(["online", "offline"]),
  last_seen_at: z.string().nullable(),
  enrolled_at: z.string(),
  revoked_at: z.string().nullable(),
  devices_present: z.number(),
  open_alerts: z.number(),
});

export type PcSummary = z.infer<typeof pcSummarySchema>;

export const pcsSchema = z.object({
  pcs: z.array(pcSummarySchema),
  total: z.number(),
  limit: z.number(),
  offset: z.number(),
});

export const DEVICE_CATEGORIES = [
  "mouse",
  "keyboard",
  "headset",
  "controller",
  "webcam",
  "storage",
  "printer",
  "network_adapter",
  "audio",
  "hub",
  "receiver",
  "other",
] as const;

export const deviceCategorySchema = z.enum(DEVICE_CATEGORIES);

export type DeviceCategory = z.infer<typeof deviceCategorySchema>;

export const assetStateSchema = z.enum(["in_stock", "assigned", "retired"]);
export type AssetState = z.infer<typeof assetStateSchema>;

/**
 * How the register and the fleet currently disagree, derived by the server.
 *
 * The codes are a contract: an unknown one is a contract violation, not a badge
 * to guess a colour for.
 */
export const assetObservationSchema = z.enum([
  "in_stock",
  "in_place",
  "missing",
  "moved",
  "plugged_in",
  "retired",
  "unobservable",
]);
export type AssetObservation = z.infer<typeof assetObservationSchema>;

export const assetSchema = z.object({
  id: z.uuid(),
  label: z.string(),
  category: deviceCategorySchema,
  serial: z.string().nullable(),
  notes: z.string().nullable(),
  state: assetStateSchema,
  state_label: z.string().nullable(),
  observation: assetObservationSchema,
  needs_attention: z.boolean(),
  pc_id: z.uuid().nullable(),
  pc_name: z.string().nullable(),
  assigned_at: z.string().nullable(),
  seen_pc_id: z.uuid().nullable(),
  seen_pc_name: z.string().nullable(),
  seen_pc_count: z.number(),
  created_at: z.string(),
  updated_at: z.string(),
  retired_at: z.string().nullable(),
});

export type Asset = z.infer<typeof assetSchema>;

export const assetsSchema = z.object({
  assets: z.array(assetSchema),
  total: z.number(),
  limit: z.number(),
  offset: z.number(),
  // The row cap an export enforces. The screen warns with the server's own
  // number so the two cannot drift apart.
  export_limit: z.number(),
});

/** What one bulk import wrote. */
export const assetImportResultSchema = z.object({
  imported: z.number(),
  assigned: z.number(),
  with_serial: z.number(),
});

export type AssetImportResult = z.infer<typeof assetImportResultSchema>;

export const deviceSchema = z.object({
  id: z.uuid(),
  stable_key: z.string(),
  tier: z.string(),
  category: z.string(),
  name: z.string(),
  vendor_id: z.number().nullable(),
  product_id: z.number().nullable(),
  port: z.string().nullable(),
  present: z.boolean(),
  first_seen: z.string(),
  last_seen: z.string(),
});

export const pcEventSchema = z.object({
  id: z.uuid(),
  kind: z.string(),
  device_name: z.string().nullable(),
  occurred_at: z.string(),
});

/** The register as it applies to one PC. */
export const pcAssetSchema = z.object({
  id: z.uuid(),
  label: z.string(),
  category: deviceCategorySchema,
  serial: z.string().nullable(),
  state: assetStateSchema,
  observation: assetObservationSchema,
  assigned_at: z.string().nullable(),
});

export type PcAsset = z.infer<typeof pcAssetSchema>;

export const pcDetailSchema = z.object({
  pc: z.object({
    id: z.uuid(),
    name: z.string(),
    os_version: z.string().nullable(),
    agent_version: z.string().nullable(),
    location: z.string().nullable(),
    status: z.enum(["online", "offline"]),
    last_seen_at: z.string().nullable(),
    enrolled_at: z.string(),
    revoked_at: z.string().nullable(),
  }),
  devices: z.array(deviceSchema),
  assets: z.array(pcAssetSchema),
  events: z.array(pcEventSchema),
});

export type PcDetail = z.infer<typeof pcDetailSchema>;

export const wsTicketSchema = z.object({
  ticket: z.string(),
  expires_in_secs: z.number(),
});

export const auditEntrySchema = z.object({
  id: z.uuid(),
  actor_kind: z.enum(["user", "agent", "system"]),
  actor_email: z.string().nullable(),
  action: z.string(),
  target_type: z.string().nullable(),
  target_id: z.string().nullable(),
  metadata: z.unknown(),
  created_at: z.string(),
});

export type AuditEntry = z.infer<typeof auditEntrySchema>;

export const auditSchema = z.object({
  entries: z.array(auditEntrySchema),
  total: z.number(),
  limit: z.number(),
  offset: z.number(),
  // The audit trail is evidence; the server does not purge it. A numeric value
  // here would mean that promise was broken.
  retention: z.object({
    days: z.number().nullable(),
    oldest_created_at: z.string().nullable(),
    newest_created_at: z.string().nullable(),
  }),
  export_limit: z.number(),
});

/** Ranges the host-health chart offers. The server decides the bucket size. */
export const HEALTH_RANGES = ["15m", "1h", "6h", "24h", "7d", "30d", "90d"] as const;

export const healthRangeSchema = z.enum(HEALTH_RANGES);

export type HealthRange = z.infer<typeof healthRangeSchema>;

/**
 * One bucket of a host's health series.
 *
 * `samples: 0` with null measurements is an outage, not a reading of zero. The
 * chart must draw a gap there; a line through it would invent data.
 */
export const healthPointSchema = z.object({
  at: z.string(),
  samples: z.number(),
  cpu_percent: z.number().nullable(),
  memory_used_percent: z.number().nullable(),
  disk_free_percent: z.number().nullable(),
});

export type HealthPoint = z.infer<typeof healthPointSchema>;

export const healthSeriesSchema = z.object({
  range: healthRangeSchema,
  from: z.string(),
  to: z.string(),
  bucket_secs: z.number(),
  retention_days: z.number(),
  oldest_sample_at: z.string().nullable(),
  latest_sample_at: z.string().nullable(),
  points: z.array(healthPointSchema),
});

export type HealthSeries = z.infer<typeof healthSeriesSchema>;

/**
 * Live messages.
 *
 * `type` is additive: an older tab that does not know a newer type ignores it
 * (`liveMessageSchema` is parsed by hand so an unknown type is not an error).
 *
 * A pushed alert is an `AlertNotice`, not a full alert row: it exists so the
 * client knows what to refetch, and the client only reads `id` from it. The two
 * shapes are kept separate on purpose — see `AlertNotice` in
 * `crates/krida-server/src/live.rs`. Parsing a notice with `alertSchema` is what
 * silently dropped every live alert before this was split, so the fixture in
 * `live.test.ts` pins the exact fields the server sends.
 */
export const alertNoticeSchema = z.object({
  id: z.uuid(),
  pc_id: z.uuid(),
  pc_name: z.string(),
  device_id: z.uuid().nullable(),
  kind: z.string(),
  title: z.string().nullable(),
  severity: severitySchema,
  state: alertStateSchema,
  detail: z.string(),
  created_at: z.string(),
  updated_at: z.string(),
});

export type AlertNotice = z.infer<typeof alertNoticeSchema>;

export const liveMessageSchema = z.discriminatedUnion("type", [
  z.object({
    type: z.literal("hello"),
    user_id: z.uuid(),
    server_time: z.string(),
    protocol_version: z.number(),
  }),
  z.object({
    type: z.literal("alert.created"),
    alert: alertNoticeSchema,
  }),
  z.object({
    type: z.literal("alert.updated"),
    alert: alertNoticeSchema,
  }),
  z.object({
    type: z.literal("resync"),
    reason: z.string(),
  }),
  z.object({
    type: z.literal("fleet.changed"),
    scope: z.string(),
  }),
]);

export type LiveMessage = z.infer<typeof liveMessageSchema>;

export const apiErrorSchema = z.object({
  code: z.string(),
  message: z.string(),
});

export type ApiErrorBody = z.infer<typeof apiErrorSchema>;

// --- Customer sessions (stage 10) -----------------------------------------

/** What the register and the fleet agreed about one item at a boundary. */
export const sessionEquipmentStateSchema = z.enum(["verified", "missing", "unverified"]);

export type SessionEquipmentState = z.infer<typeof sessionEquipmentStateSchema>;

export const sessionEquipmentSchema = z.object({
  asset_id: z.uuid(),
  label: z.string(),
  state: sessionEquipmentStateSchema,
  state_label: z.string().nullable(),
  checked_at: z.string(),
});

export type SessionEquipment = z.infer<typeof sessionEquipmentSchema>;

/** An alert as the session drawer lists it: the queue has the full record. */
export const sessionAlertSchema = z.object({
  id: z.uuid(),
  kind: z.string(),
  severity: severitySchema,
  state: alertStateSchema,
  detail: z.string(),
  created_at: z.string(),
});

export type SessionAlert = z.infer<typeof sessionAlertSchema>;

export const customerSessionSchema = z.object({
  id: z.uuid(),
  pc_id: z.uuid(),
  pc_name: z.string(),
  customer: z.string(),
  started_at: z.string(),
  planned_end_at: z.string().nullable(),
  ended_at: z.string().nullable(),
  end_reason: z.string().nullable(),
  end_reason_label: z.string().nullable(),
  end_note: z.string().nullable(),
  warned_at: z.string().nullable(),
  escalated_at: z.string().nullable(),
  active: z.boolean(),
  overdue: z.boolean(),
  duration_secs: z.number(),
});

export type CustomerSession = z.infer<typeof customerSessionSchema>;

export const sessionDetailSchema = customerSessionSchema.extend({
  equipment: z.array(sessionEquipmentSchema),
  alerts: z.array(sessionAlertSchema),
});

export type SessionDetail = z.infer<typeof sessionDetailSchema>;

export const sessionsSchema = z.object({
  sessions: z.array(customerSessionSchema),
  total: z.number(),
  active: z.number(),
  average_secs: z.number(),
  limit: z.number(),
  offset: z.number(),
});

/** The venue's disconnection policy. */
export const policySchema = z.object({
  enabled: z.boolean(),
  warning_after_secs: z.number(),
  grace_secs: z.number(),
  escalate_after_secs: z.number(),
  warning_after_minutes: z.number(),
  grace_minutes: z.number(),
  updated_at: z.string().nullable(),
});

export type VenuePolicy = z.infer<typeof policySchema>;

// --- Administration -------------------------------------------------------

/** A dashboard operator as the administration screen lists it. */
export const userSummarySchema = z.object({
  id: z.uuid(),
  email: z.string(),
  display_name: z.string(),
  role: roleSchema,
  is_active: z.boolean(),
  created_at: z.string(),
  last_login_at: z.string().nullable(),
});

export type UserSummary = z.infer<typeof userSummarySchema>;

export const usersSchema = z.object({
  users: z.array(userSummarySchema),
});

export type Users = z.infer<typeof usersSchema>;

export const createUserResultSchema = z.object({
  id: z.uuid(),
  email: z.string(),
  role: roleSchema,
});

export type CreateUserResult = z.infer<typeof createUserResultSchema>;

export const enrollmentTokenStateSchema = z.enum(["pending", "used", "expired"]);
export type EnrollmentTokenState = z.infer<typeof enrollmentTokenStateSchema>;

export const enrollmentTokenSchema = z.object({
  id: z.uuid(),
  label: z.string(),
  expires_at: z.string(),
  used_at: z.string().nullable(),
  created_at: z.string(),
  state: enrollmentTokenStateSchema,
});

export type EnrollmentToken = z.infer<typeof enrollmentTokenSchema>;

export const enrollmentTokensSchema = z.object({
  tokens: z.array(enrollmentTokenSchema),
});

export type EnrollmentTokens = z.infer<typeof enrollmentTokensSchema>;

/** A freshly minted token. The plaintext `token` appears once and is never listed. */
export const createdEnrollmentTokenSchema = z.object({
  id: z.uuid(),
  label: z.string(),
  token: z.string(),
  expires_at: z.string(),
});

export type CreatedEnrollmentToken = z.infer<typeof createdEnrollmentTokenSchema>;

export const statusResultSchema = z.object({
  status: z.string(),
});
