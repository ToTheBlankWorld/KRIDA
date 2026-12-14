import { z } from "zod";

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

export const alertsSchema = z.object({ alerts: z.array(alertSchema) });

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
  default_severity: severitySchema.nullable(),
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

export const pcsSchema = z.object({ pcs: z.array(pcSummarySchema) });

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

export const auditSchema = z.object({ entries: z.array(auditEntrySchema) });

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
]);

export type LiveMessage = z.infer<typeof liveMessageSchema>;

export const apiErrorSchema = z.object({
  code: z.string(),
  message: z.string(),
});

export type ApiErrorBody = z.infer<typeof apiErrorSchema>;
