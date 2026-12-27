#!/usr/bin/env node
/**
 * Local UI fixture for the KRIDA dashboard.
 *
 * Serves the production `web/dist` build and an in-memory implementation of the
 * dashboard's HTTP + WebSocket contract. It exists so the redesign can be
 * exercised end to end — every route, dialog, filter and mutation — on a
 * developer machine without a venue server, database or gaming PCs.
 *
 *   node scripts/ui-fixture.mjs [--port 4173] [--dist dist]
 *
 * The data is deterministic demo data. Nothing here is imported by the app
 * bundle; the Rust server remains the production authority.
 */
import { createServer } from "node:http";
import { createHash, randomUUID } from "node:crypto";
import { existsSync, readFileSync, statSync } from "node:fs";
import { extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const args = process.argv.slice(2);
function arg(name, fallback) {
  const index = args.indexOf(name);
  return index >= 0 && args[index + 1] !== undefined ? args[index + 1] : fallback;
}
const PORT = Number.parseInt(arg("--port", "4173"), 10);
const HOST = arg("--host", "127.0.0.1");
const DIST = resolve(arg("--dist", fileURLToPath(new URL("../dist", import.meta.url))));
const PASSWORD = "krida-demo-pass";
const COOKIE = "krida_session=owner-fixture-session";

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".svg": "image/svg+xml",
  ".woff2": "font/woff2",
  ".json": "application/json; charset=utf-8",
  ".ico": "image/x-icon",
};

const id = (n) => `018f0000-0000-7000-8000-${String(n).padStart(12, "0")}`;
const iso = (ms) => new Date(ms).toISOString();
const PERMISSIONS = [
  "view_fleet",
  "manage_devices",
  "acknowledge_alerts",
  "manage_users",
  "manage_settings",
  "view_audit",
  "export_data",
  "manage_sessions",
];

let db;
let clock;

function reset() {
  clock = Date.now();
  const ago = (minutes) => iso(clock - minutes * 60_000);
  const later = (minutes) => iso(clock + minutes * 60_000);

  const pcSeeds = [
    ["PC-01", "Row A", "online", 4, "3.4.1", "Windows 11 Pro 24H2"],
    ["PC-02", "Row A", "online", 4, "3.4.1", "Windows 11 Pro 24H2"],
    ["PC-03", "Row A", "online", 3, "3.4.1", "Windows 11 Pro 24H2"],
    ["PC-04", "Row A", "offline", 0, "3.3.8", "Windows 11 Pro 23H2"],
    ["PC-05", "Row B", "online", 4, "3.4.1", "Windows 11 Pro 24H2"],
    ["PC-06", "Row B", "online", 3, "3.4.0", "Windows 11 Pro 24H2"],
    ["PC-07", "Row B", "online", 4, "3.4.0", "Windows 11 Pro 24H2"],
    ["PC-08", "Row B", "offline", 0, "3.3.8", "Windows 11 Pro 23H2"],
    ["PC-09", "VIP Room", "online", 4, "3.4.1", "Windows 11 Pro 24H2"],
    ["PC-10", "VIP Room", "online", 3, "3.4.0", "Windows 11 Pro 24H2"],
    ["PC-11", "Console Bar", "online", 4, "3.4.1", "Windows 11 Pro 24H2"],
    ["PC-12", "Console Bar", "offline", 0, "3.3.6", "Windows 11 Pro 23H2"],
  ];
  const pcs = pcSeeds.map(([name, location, status, devices, agent, os], index) => ({
    id: id(0x101 + index),
    name,
    location,
    status,
    devices_present: devices,
    agent_version: agent,
    os_version: os,
    last_seen_at: status === "online" ? ago(0.2 + index * 0.08) : ago(18 + index * 7),
    enrolled_at: ago(60 * 24 * (28 + index)),
    revoked_at: null,
  }));

  const sessions = [
    { id: id(0x301), pc_id: pcs[2].id, customer: "Table 7 — Alex", started_at: ago(42), planned_end_at: later(48), ended_at: null, end_reason: null, end_reason_label: null, end_note: null, warned_at: null, escalated_at: null },
    { id: id(0x302), pc_id: pcs[5].id, customer: "Maya R.", started_at: ago(20), planned_end_at: later(40), ended_at: null, end_reason: null, end_reason_label: null, end_note: null, warned_at: null, escalated_at: null },
    { id: id(0x303), pc_id: pcs[8].id, customer: "Denzel — VIP", started_at: ago(75), planned_end_at: null, ended_at: null, end_reason: null, end_reason_label: null, end_note: null, warned_at: null, escalated_at: null },
    { id: id(0x304), pc_id: pcs[0].id, customer: "Table 2 — Priya", started_at: ago(210), planned_end_at: ago(90), ended_at: ago(92), end_reason: "customer_left", end_reason_label: "Customer left", end_note: "Left on time; headset returned.", warned_at: null, escalated_at: null },
    { id: id(0x305), pc_id: pcs[6].id, customer: "Table 5 — Sam", started_at: ago(380), planned_end_at: ago(260), ended_at: ago(255), end_reason: "operator_ended", end_reason_label: "Ended by staff", end_note: "Customer moved to Console Bar.", warned_at: null, escalated_at: null },
    { id: id(0x306), pc_id: pcs[9].id, customer: "Nadia K.", started_at: ago(620), planned_end_at: ago(500), ended_at: ago(503), end_reason: "customer_left", end_reason_label: "Customer left", end_note: null, warned_at: null, escalated_at: null },
    { id: id(0x307), pc_id: pcs[10].id, customer: "Walk-in — Omar", started_at: ago(840), planned_end_at: null, ended_at: ago(760), end_reason: "operator_ended", end_reason_label: "Ended by staff", end_note: "Closing shift.", warned_at: null, escalated_at: null },
  ];

  const deviceNames = {
    mouse: ["Logitech G Pro X Superlight", "Razer Viper V3 Pro"],
    keyboard: ["Keychron Q1 HE", "Wooting 60HE+"],
    headset: ["HyperX Cloud III", "SteelSeries Arctis Nova Pro"],
    controller: ["Xbox Wireless Controller"],
    webcam: ["Logitech Brio 4K"],
    storage: ["SanDisk Ultra USB Drive"],
    audio: ["Focusrite Scarlett Solo"],
  };
  const devices = [];
  let deviceSeq = 0x201;
  for (const [index, pc] of pcs.entries()) {
    const cats = ["mouse", "keyboard", "headset", index % 3 === 0 ? "controller" : index % 3 === 1 ? "webcam" : "audio"];
    cats.forEach((category, j) => {
      const names = deviceNames[category] ?? ["USB peripheral"];
      devices.push({
        id: id(deviceSeq++),
        pc_id: pc.id,
        stable_key: `usb:${pc.name.toLowerCase()}:${category}:${j}`,
        tier: "known",
        category,
        name: names[index % names.length],
        vendor_id: 0x046d + index,
        product_id: 0xc52b + j,
        port: `Port_#000${j + 1}.Hub_#0001`,
        present: pc.status === "online" ? true : j < 2,
        first_seen: ago(60 * 24 * 14),
        last_seen: pc.last_seen_at ?? ago(30),
      });
    });
  }

  const alertSeeds = [
    { n: 0x501, pc: 1, kind: "peripheral_removed", title: "Headset removed during a session", severity: "critical", state: "open", detail: "Registered headset “HyperX Cloud III” has been absent for more than 20 seconds outside a verified reseat.", created: 4, device: 1 },
    { n: 0x502, pc: 4, kind: "repeated_removals", title: "Mouse removed three times in ten minutes", severity: "warning", state: "open", detail: "“Logitech G Pro X Superlight” was unplugged and reconnected three times within ten minutes.", created: 11, device: 0 },
    { n: 0x503, pc: 7, kind: "pc_offline", title: "PC-08 stopped reporting", severity: "warning", state: "open", detail: "The agent stopped sending heartbeats 18 minutes ago. The PC is marked offline.", created: 18, device: null },
    { n: 0x504, pc: 10, kind: "unknown_device", title: "Unregistered USB storage connected", severity: "warning", state: "open", detail: "An unknown USB storage device was plugged into a front-panel port and is awaiting operator review.", created: 27, device: null },
    { n: 0x505, pc: 6, kind: "tamper_suspected", title: "Peripheral swap suspected on PC-07", severity: "critical", state: "acknowledged", detail: "A keyboard with an unregistered hardware identity was connected after the registered unit disappeared.", created: 48, device: null },
    { n: 0x506, pc: 8, kind: "peripheral_moved", title: "Controller seen on another PC", severity: "warning", state: "acknowledged", detail: "Controller CT-01 is assigned to PC-05 but was observed on PC-09 during a session.", created: 72, device: null },
    { n: 0x507, pc: 3, kind: "peripheral_removed", title: "Headset removed on PC-04", severity: "warning", state: "resolved", detail: "Registered headset was unplugged for 34 seconds before being reseated.", created: 130, device: null },
    { n: 0x508, pc: 11, kind: "unknown_device", title: "Unregistered receiver on PC-12", severity: "info", state: "resolved", detail: "An unregistered USB receiver was connected immediately before the machine went offline.", created: 190, device: null },
    { n: 0x509, pc: 1, kind: "peripheral_removed", title: "Mouse removed on PC-02", severity: "warning", state: "resolved", detail: "The mouse cable was reseated at the desk; the alert was resolved with a note.", created: 300, device: null },
  ];
  const alertStateOrder = ["open", "acknowledged", "resolved"];
  const alertNext = new Map();
  const alerts = alertSeeds.map((seed) => {
    const transitionList = [];
    if (seed.state !== "open") {
      transitionList.push({ from: "open", to: "acknowledged", actor_kind: "user", actor_name: "Venue Owner", reason: "Taking this at the desk.", created_at: iso(clock - Math.max(0.6, seed.created - 2) * 60_000) });
    }
    if (seed.state === "resolved") {
      transitionList.push({ from: "acknowledged", to: "resolved", actor_kind: "user", actor_name: "Venue Owner", reason: "Checked with the customer; equipment is back in place.", created_at: iso(clock - Math.max(0.2, seed.created - 4) * 60_000) });
    }
    alertNext.set(id(seed.n), transitionList);
    const pc = pcs[seed.pc];
    const eventId = id(0x900 + (seed.n - 0x501));
    return {
      id: id(seed.n),
      pc_id: pc.id,
      pc_name: pc.name,
      device_id: seed.device === null || seed.device === undefined ? null : devices.find((d) => d.pc_id === pc.id && d.category === "headset")?.id ?? id(0x2ff),
      kind: seed.kind,
      title: seed.title,
      severity: seed.severity,
      state: seed.state,
      detail: seed.detail,
      event_id: seed.kind === "pc_offline" ? null : eventId,
      created_at: iso(clock - seed.created * 60_000),
      updated_at: iso(clock - Math.max(1, seed.created - 2) * 60_000),
      _evidence: seed.kind === "pc_offline" ? null : {
        id: eventId,
        kind: seed.kind === "peripheral_removed" ? "device_disconnected" : seed.kind,
        occurred_at: iso(clock - (seed.created + 0.2) * 60_000),
        payload: {
          pc: pc.name,
          device: { name: seed.kind === "unknown_device" ? "SanDisk Ultra USB Drive" : "HyperX Cloud III", category: seed.kind === "unknown_device" ? "storage" : "headset", vendor_id: 1204, product_id: 49291 },
          observed_for_secs: 22,
          session_active: [2, 5, 8].includes(seed.pc),
          resolution: "Pending operator review",
        },
      },
    };
  });
  void alertStateOrder;

  const assetSeeds = [
    [0x401, "KB-01", "keyboard", "KB-01-A7C2", 0, "assigned", "in_place", false, "Main keyboard"],
    [0x402, "MS-01", "mouse", "MS-01-4B9E", 0, "assigned", "in_place", false, "Main mouse"],
    [0x403, "HS-01", "headset", "HS-01-55D1", 1, "assigned", "missing", true, "Headset for PC-02"],
    [0x404, "KB-02", "keyboard", "KB-02-71F0", 1, "assigned", "in_place", false, null],
    [0x405, "MS-02", "mouse", "MS-02-9C13", 2, "assigned", "in_place", false, null],
    [0x406, "HS-02", "headset", "HS-02-3A44", 2, "assigned", "in_place", false, "Checked at session start"],
    [0x407, "CT-01", "controller", "CT-01-8E20", 4, "assigned", "moved", true, "Seen on PC-09"],
    [0x408, "KB-03", "keyboard", "KB-03-B902", null, "in_stock", "in_stock", false, "Spare shelf"],
    [0x409, "MS-03", "mouse", "MS-03-62C7", null, "in_stock", "in_stock", false, null],
    [0x40a, "HS-03", "headset", null, null, "in_stock", "in_stock", false, "No serial on label"],
    [0x40b, "ST-01", "storage", "ST-01-DD17", null, "in_stock", "plugged_in", true, "USB drive found on PC-11"],
    [0x40c, "KB-04", "keyboard", "KB-04-2E6A", 6, "assigned", "in_place", false, null],
    [0x40d, "MS-04", "mouse", "MS-04-F381", 6, "assigned", "in_place", false, null],
    [0x40e, "WEB-01", "webcam", "WB-01-3C5D", 8, "assigned", "in_place", false, "VIP room"],
    [0x40f, "AUD-01", "audio", "AU-01-90B4", 10, "assigned", "unobservable", false, "No serial reported by the device"],
    [0x410, "KB-05", "keyboard", "KB-05-OLD1", null, "retired", "retired", false, "Retired after liquid damage"],
  ];
  const assets = assetSeeds.map(([n, label, category, serial, pcIndex, state, observation, needsAttention, notes]) => {
    const pc = pcIndex === null ? null : pcs[pcIndex];
    return {
      id: id(n),
      label,
      category,
      serial,
      notes,
      state,
      state_label: state === "in_stock" ? "In stock" : state === "assigned" ? "Assigned" : "Retired",
      observation,
      needs_attention: needsAttention,
      pc_id: pc?.id ?? null,
      pc_name: pc?.name ?? null,
      assigned_at: pc === null ? null : ago(60 * 24 * 9),
      seen_pc_id: observation === "moved" || observation === "plugged_in" ? pcs[8].id : pc?.id ?? null,
      seen_pc_name: observation === "moved" || observation === "plugged_in" ? pcs[8].name : pc?.name ?? null,
      seen_pc_count: pc === null && observation === "in_stock" ? 0 : 1,
      created_at: ago(60 * 24 * 30),
      updated_at: ago(60 * 24),
      retired_at: state === "retired" ? ago(60 * 24 * 2) : null,
    };
  });

  const eventKinds = ["device_connected", "device_disconnected", "unknown_device", "agent_resync", "agent_started"];
  const events = [];
  for (let i = 0; i < 42; i += 1) {
    const pc = pcs[i % pcs.length];
    const kind = i === 3 ? "unknown_device" : eventKinds[i % eventKinds.length];
    const device = devices.find((d) => d.pc_id === pc.id) ?? devices[0];
    events.push({
      id: id(0x901 + i),
      pc_id: pc.id,
      pc_name: pc.name,
      device_id: kind === "unknown_device" ? null : device.id,
      kind,
      occurred_at: ago(6 + i * 31),
      received_at: ago(6 + i * 31 - 0.05),
      payload: {
        agent_version: pc.agent_version,
        sequence: 1200 + i,
        device: { name: kind === "unknown_device" ? "SanDisk Ultra USB Drive" : device.name, category: kind === "unknown_device" ? "storage" : device.category, vendor_id: device.vendor_id, product_id: device.product_id },
        port: device.port,
      },
    });
  }

  const auditActions = ["auth.login", "alert.acknowledged", "alert.resolved", "inventory.registered", "inventory.assigned", "session.started", "session.ended", "settings.policy_updated", "alert_rule.updated", "user.created", "enrollment_token.created"];
  const audit = [];
  for (let i = 0; i < 36; i += 1) {
    const action = auditActions[i % auditActions.length];
    audit.push({
      id: id(0xa01 + i),
      actor_kind: i % 5 === 0 ? "system" : "user",
      actor_email: i % 5 === 0 ? null : "owner@venue.local",
      action,
      target_type: action.split(".")[0],
      target_id: id(0x101 + (i % 12)),
      metadata: { source: i % 5 === 0 ? "rule_engine" : "dashboard", detail: action.replaceAll(".", " ") },
      created_at: ago(8 + i * 24),
    });
  }

  const rules = [
    ["peripheral_removed", "Peripheral removed", "warning", "critical", 20, 300, true],
    ["repeated_removals", "Repeated removals", "warning", "critical", 0, 600, true],
    ["unknown_device", "Unknown device", "info", "warning", 0, 120, true],
    ["pc_offline", "PC offline", "warning", "critical", 60, 300, true],
    ["peripheral_moved", "Peripheral moved", "warning", "warning", 30, 600, true],
    ["tamper_suspected", "Tamper suspected", "critical", "critical", 0, 900, false],
  ].map(([kind, title, severity, session_severity, verification, cooldown, enabled], index) => ({
    kind,
    title,
    severity,
    session_severity,
    default_severity: severity,
    default_session_severity: session_severity,
    verification_secs: verification,
    cooldown_secs: cooldown,
    enabled,
    updated_at: ago(60 * 24 * 3 - index * 45),
  }));

  const users = [
    { id: id(0xb01), email: "owner@venue.local", display_name: "Venue Owner", role: "owner", is_active: true, created_at: ago(60 * 24 * 120), last_login_at: ago(2) },
    { id: id(0xb02), email: "manager@venue.local", display_name: "Dana Manager", role: "manager", is_active: true, created_at: ago(60 * 24 * 70), last_login_at: ago(240) },
    { id: id(0xb03), email: "desk@venue.local", display_name: "Desk Tech", role: "technician", is_active: true, created_at: ago(60 * 24 * 44), last_login_at: ago(960) },
    { id: id(0xb04), email: "viewer@venue.local", display_name: "Weekend Viewer", role: "viewer", is_active: false, created_at: ago(60 * 24 * 20), last_login_at: null },
  ];

  const tokens = [
    { id: id(0xc01), label: "Row B — PC-12 replacement", expires_at: later(60 * 20), used_at: null, created_at: ago(180) },
    { id: id(0xc02), label: "Console Bar — PC-13", expires_at: later(60 * 44), used_at: null, created_at: ago(120) },
    { id: id(0xc03), label: "VIP Room — PC-10", expires_at: ago(60 * 3), used_at: ago(60 * 5), created_at: ago(60 * 24) },
    { id: id(0xc04), label: "Row A — PC-04", expires_at: ago(60 * 26), used_at: null, created_at: ago(60 * 50) },
  ];

  db = { pcs, sessions, devices, alerts, alertNext, assets, events, audit, rules, users, tokens, policy: { enabled: true, warning_after_secs: 300, grace_secs: 300, updated_at: ago(60 * 24 * 4) }, seq: 0xd00 };
}

reset();

function pcSummary(pc) {
  return {
    id: pc.id,
    name: pc.name,
    os_version: pc.os_version,
    agent_version: pc.agent_version,
    location: pc.location,
    status: pc.status,
    last_seen_at: pc.last_seen_at,
    enrolled_at: pc.enrolled_at,
    revoked_at: pc.revoked_at,
    devices_present: pc.devices_present,
    open_alerts: db.alerts.filter((a) => a.pc_id === pc.id && a.state === "open").length,
  };
}

function sessionView(session) {
  const endMs = session.ended_at === null ? Date.now() : Date.parse(session.ended_at);
  const active = session.ended_at === null;
  return {
    id: session.id,
    pc_id: session.pc_id,
    pc_name: db.pcs.find((pc) => pc.id === session.pc_id)?.name ?? "PC",
    customer: session.customer,
    started_at: session.started_at,
    planned_end_at: session.planned_end_at,
    ended_at: session.ended_at,
    end_reason: session.end_reason,
    end_reason_label: session.end_reason_label,
    end_note: session.end_note,
    warned_at: session.warned_at,
    escalated_at: session.escalated_at,
    active,
    overdue: active && session.planned_end_at !== null && Date.parse(session.planned_end_at) < Date.now(),
    duration_secs: Math.max(0, Math.floor((endMs - Date.parse(session.started_at)) / 1000)),
  };
}

function tokenView(token) {
  const state = token.used_at !== null ? "used" : Date.parse(token.expires_at) <= Date.now() ? "expired" : "pending";
  return { ...token, state };
}

function policyView() {
  const p = db.policy;
  return {
    ...p,
    escalate_after_secs: p.warning_after_secs + p.grace_secs,
    warning_after_minutes: Math.round(p.warning_after_secs / 60),
    grace_minutes: Math.round(p.grace_secs / 60),
  };
}

function overviewView() {
  const open = db.alerts.filter((a) => a.state === "open");
  return {
    online: db.pcs.filter((pc) => pc.status === "online").length,
    offline: db.pcs.filter((pc) => pc.status === "offline").length,
    devices_present: db.pcs.filter((pc) => pc.status === "online").reduce((sum, pc) => sum + pc.devices_present, 0),
    open_alerts: open.length,
    critical_alerts: open.filter((a) => a.severity === "critical").length,
    events_24h: db.events.filter((event) => Date.parse(event.occurred_at) >= Date.now() - 24 * 3600_000).length,
  };
}

function sendJson(res, status, body, headers = {}) {
  const payload = JSON.stringify(body);
  res.writeHead(status, {
    "Content-Type": "application/json; charset=utf-8",
    "Content-Length": Buffer.byteLength(payload),
    "Cache-Control": "no-store",
    ...headers,
  });
  res.end(payload);
}

function sendError(res, status, code, message, headers = {}) {
  sendJson(res, status, { code, message }, headers);
}

function sendText(res, status, text, type, extra = {}) {
  res.writeHead(status, { "Content-Type": type, "Cache-Control": "no-store", ...extra });
  res.end(text);
}

async function readBody(req) {
  const chunks = [];
  for await (const chunk of req) chunks.push(chunk);
  return Buffer.concat(chunks).toString("utf8");
}

function parseCookies(req) {
  const raw = req.headers.cookie ?? "";
  return Object.fromEntries(raw.split(";").map((part) => part.trim().split("=")).filter(([k, v]) => k && v !== undefined).map(([k, ...rest]) => [k, rest.join("=")]));
}

function authed(req) {
  return parseCookies(req).krida_session === "owner-fixture-session";
}

const SESSION_USER = {
  user: { id: id(0xb01), email: "owner@venue.local", display_name: "Venue Owner", role: "owner" },
  permissions: PERMISSIONS,
};

function paginate(items, url, defaultLimit = 50) {
  const limit = Math.min(500, Math.max(1, Number(url.searchParams.get("limit") ?? defaultLimit) || defaultLimit));
  const offset = Math.max(0, Number(url.searchParams.get("offset") ?? 0) || 0);
  return { slice: items.slice(offset, offset + limit), total: items.length, limit, offset };
}

function csvEscape(value) {
  const text = value === null || value === undefined ? "" : String(value);
  return /[",\n]/.test(text) ? `"${text.replaceAll('"', '""')}"` : text;
}

function toCsv(rows) {
  return `${rows.map((row) => row.map(csvEscape).join(",")).join("\n")}\n`;
}

function healthSeries(pcId, range) {
  const rangeMinutes = { "15m": 15, "1h": 60, "6h": 360, "24h": 1440, "7d": 10080, "30d": 43200, "90d": 129600 }[range] ?? 1440;
  const to = Date.now();
  const from = to - rangeMinutes * 60_000;
  const buckets = 24;
  const bucketSecs = Math.max(60, Math.floor((rangeMinutes * 60) / buckets));
  const span = rangeMinutes * 60_000;
  const points = [];
  let firstSample = null;
  let latestSample = null;
  for (let i = 0; i < buckets; i += 1) {
    const at = iso(from + ((i + 0.5) / buckets) * span);
    if (i === 7 || i === 8 || i === 19) {
      points.push({ at, samples: 0, cpu_percent: null, memory_used_percent: null, disk_free_percent: null });
      continue;
    }
    const wave = Math.sin((i / buckets) * Math.PI * 3.2 + (pcId.charCodeAt(pcId.length - 2) % 7));
    const point = {
      at,
      samples: 3,
      cpu_percent: Math.round((46 + wave * 18 + (i % 4) * 3) * 10) / 10,
      memory_used_percent: Math.round((58 + Math.cos(i / 5) * 7 + (i % 3)) * 10) / 10,
      disk_free_percent: Math.round((41.5 - (i / buckets) * 1.8) * 10) / 10,
    };
    firstSample ??= at;
    latestSample = at;
    points.push(point);
  }
  return { range, from: iso(from), to: iso(to), bucket_secs: bucketSecs, retention_days: 30, oldest_sample_at: firstSample, latest_sample_at: latestSample, points };
}

function handleApi(req, res, url, path) {
  const method = req.method ?? "GET";
  const bodyText = arguments[4];

  if (path === "/healthz") {
    return sendJson(res, 200, { product: "KRIDA", version: "1.0.0", protocol_version: 1, status: "ok" });
  }

  if (path === "/api/v1/auth/login" && method === "POST") {
    let body = {};
    try { body = JSON.parse(bodyText); } catch { /* empty */ }
    if (body.email === "owner@venue.local" && body.password === PASSWORD) {
      return sendJson(res, 200, SESSION_USER, { "Set-Cookie": `${COOKIE}; Path=/; HttpOnly; SameSite=Strict` });
    }
    return sendError(res, 401, "invalid_credentials", "Invalid credentials.");
  }
  if (path === "/api/v1/auth/me" && method === "GET") {
    return authed(req) ? sendJson(res, 200, SESSION_USER) : sendError(res, 401, "unauthorized", "Sign in to continue.");
  }
  if (path === "/api/v1/auth/logout" && method === "POST") {
    return sendJson(res, 200, { status: "ok" }, { "Set-Cookie": "krida_session=; Path=/; Max-Age=0; HttpOnly; SameSite=Strict" });
  }
  if (!authed(req)) return sendError(res, 401, "unauthorized", "Sign in to continue.");
  if (path === "/api/v1/auth/password" && method === "POST") {
    let body = {};
    try { body = JSON.parse(bodyText); } catch { /* empty */ }
    if (body.current_password !== PASSWORD) return sendError(res, 400, "invalid_current_password", "The current password is not correct.");
    return sendJson(res, 200, { status: "ok" });
  }
  if (path === "/api/v1/auth/ws-ticket" && method === "POST") {
    return sendJson(res, 200, { ticket: `fixture-${Date.now()}`, expires_in_secs: 30 });
  }

  if (path === "/api/v1/overview" && method === "GET") return sendJson(res, 200, overviewView());

  // Alerts ---------------------------------------------------------------
  if (path === "/api/v1/alerts" && method === "GET") {
    const state = url.searchParams.get("state");
    const severity = url.searchParams.get("severity");
    const kind = url.searchParams.get("kind");
    const pcId = url.searchParams.get("pc_id");
    let list = db.alerts.filter((a) => (!state || a.state === state) && (!severity || a.severity === severity) && (!kind || a.kind === kind) && (!pcId || a.pc_id === pcId));
    list = [...list].sort((a, b) => Date.parse(b.created_at) - Date.parse(a.created_at));
    const page = paginate(list, url, 25);
    const alerts = page.slice.map((entry) => {
      const copy = { ...entry };
      delete copy._evidence;
      return copy;
    });
    return sendJson(res, 200, { alerts, total: page.total, limit: page.limit, offset: page.offset });
  }
  let match = /^\/api\/v1\/alerts\/([^/]+)(?:\/(acknowledge|resolve))?$/.exec(path);
  if (match && method === "GET" && !match[2]) {
    const alert = db.alerts.find((a) => a.id === match[1]);
    if (!alert) return sendError(res, 404, "not_found", "That alert does not exist.");
    const rest = { ...alert };
    delete rest._evidence;
    return sendJson(res, 200, { alert: rest, transitions: db.alertNext.get(alert.id) ?? [], evidence: alert._evidence });
  }
  if (match && match[2] && method === "POST") {
    const alert = db.alerts.find((a) => a.id === match[1]);
    if (!alert) return sendError(res, 404, "not_found", "That alert does not exist.");
    let body = {};
    try { body = JSON.parse(bodyText); } catch { /* empty */ }
    const reason = typeof body.reason === "string" ? body.reason.trim() : "";
    if (reason.length < 3 || reason.length > 500) return sendError(res, 422, "invalid_reason", "A reason between 3 and 500 characters is required.");
    if (match[2] === "acknowledge" && alert.state !== "open") return sendError(res, 409, "invalid_transition", "Only an open alert can be acknowledged.");
    if (match[2] === "resolve" && alert.state === "resolved") return sendError(res, 409, "invalid_transition", "This alert is already resolved.");
    const from = alert.state;
    const to = match[2] === "acknowledge" ? "acknowledged" : "resolved";
    alert.state = to;
    alert.updated_at = iso(Date.now());
    const transitions = db.alertNext.get(alert.id) ?? [];
    transitions.push({ from, to, actor_kind: "user", actor_name: "Venue Owner", reason, created_at: alert.updated_at });
    db.alertNext.set(alert.id, transitions);
    return sendJson(res, 200, { status: "ok", state: to, from });
  }
  if (path === "/api/v1/alert-rules" && method === "GET") return sendJson(res, 200, { rules: db.rules });
  match = /^\/api\/v1\/alert-rules\/([^/]+)$/.exec(path);
  if (match && method === "PATCH") {
    const rule = db.rules.find((r) => r.kind === decodeURIComponent(match[1]));
    if (!rule) return sendError(res, 404, "not_found", "That rule does not exist.");
    let body = {};
    try { body = JSON.parse(bodyText); } catch { /* empty */ }
    if (body.severity !== undefined) rule.severity = body.severity;
    if (body.session_severity !== undefined) rule.session_severity = body.session_severity;
    if (body.verification_secs !== undefined) rule.verification_secs = body.verification_secs;
    if (body.cooldown_secs !== undefined) rule.cooldown_secs = body.cooldown_secs;
    if (body.enabled !== undefined) rule.enabled = body.enabled;
    rule.updated_at = iso(Date.now());
    return sendJson(res, 200, rule);
  }

  // Fleet ----------------------------------------------------------------
  if (path === "/api/v1/pcs" && method === "GET") {
    const q = (url.searchParams.get("q") ?? "").toLowerCase();
    const status = url.searchParams.get("status");
    const sort = url.searchParams.get("sort") ?? "name";
    const dir = url.searchParams.get("dir") === "desc" ? -1 : 1;
    let list = db.pcs.map(pcSummary).filter((pc) => (q === "" || `${pc.name} ${pc.location ?? ""}`.toLowerCase().includes(q)) && (!status || status === "all" || pc.status === status));
    const sortKey = { name: "name", status: "status", last_seen: "last_seen_at", devices: "devices_present", alerts: "open_alerts", enrolled: "enrolled_at" }[sort] ?? "name";
    list = [...list].sort((a, b) => {
      const av = a[sortKey] ?? "";
      const bv = b[sortKey] ?? "";
      if (typeof av === "number" && typeof bv === "number") return (av - bv) * dir;
      return String(av).localeCompare(String(bv)) * dir;
    });
    const page = paginate(list, url, 50);
    return sendJson(res, 200, { pcs: page.slice, total: page.total, limit: page.limit, offset: page.offset });
  }
  match = /^\/api\/v1\/pcs\/([^/]+)\/health$/.exec(path);
  if (match && method === "GET") {
    const pc = db.pcs.find((p) => p.id === match[1]);
    if (!pc) return sendError(res, 404, "not_found", "That PC does not exist.");
    return sendJson(res, 200, healthSeries(pc.id, url.searchParams.get("range") ?? "24h"));
  }
  match = /^\/api\/v1\/pcs\/([^/]+)$/.exec(path);
  if (match && method === "GET") {
    const pc = db.pcs.find((p) => p.id === match[1]);
    if (!pc) return sendError(res, 404, "not_found", "That PC does not exist.");
    const pcAssets = db.assets.filter((a) => a.pc_id === pc.id).map((a) => ({ id: a.id, label: a.label, category: a.category, serial: a.serial, state: a.state, observation: a.observation, assigned_at: a.assigned_at }));
    const pcDevices = db.devices
      .filter((d) => d.pc_id === pc.id)
      .map((d) => {
        const copy = { ...d };
        delete copy.pc_id;
        return copy;
      });
    const pcEvents = db.events.filter((e) => e.pc_id === pc.id).slice(0, 6).map((e) => ({ id: e.id, kind: e.kind, device_name: e.payload?.device?.name ?? null, occurred_at: e.occurred_at }));
    return sendJson(res, 200, { pc: { id: pc.id, name: pc.name, os_version: pc.os_version, agent_version: pc.agent_version, location: pc.location, status: pc.status, last_seen_at: pc.last_seen_at, enrolled_at: pc.enrolled_at, revoked_at: pc.revoked_at }, devices: pcDevices, assets: pcAssets, events: pcEvents });
  }

  // Sessions -------------------------------------------------------------
  if (path === "/api/v1/sessions" && method === "GET") {
    const state = url.searchParams.get("state") ?? "active";
    const pcId = url.searchParams.get("pc_id") ?? "";
    const q = (url.searchParams.get("q") ?? "").toLowerCase();
    const all = db.sessions.map(sessionView);
    const list = all.filter((s) => (state === "all" || (state === "active" ? s.active : !s.active)) && (pcId === "" || s.pc_id === pcId) && (q === "" || `${s.customer} ${s.pc_name}`.toLowerCase().includes(q))).sort((a, b) => Number(b.active) - Number(a.active) || Date.parse(b.started_at) - Date.parse(a.started_at));
    const page = paginate(list, url, 25);
    const ended = all.filter((s) => !s.active);
    return sendJson(res, 200, { sessions: page.slice, total: page.total, active: all.filter((s) => s.active).length, average_secs: ended.length === 0 ? 0 : Math.round(ended.reduce((sum, s) => sum + s.duration_secs, 0) / ended.length), limit: page.limit, offset: page.offset });
  }
  if (path === "/api/v1/sessions" && method === "POST") {
    let body = {};
    try { body = JSON.parse(bodyText); } catch { /* empty */ }
    const pc = db.pcs.find((p) => p.id === body.pc_id);
    if (!pc) return sendError(res, 404, "pc_not_found", "Choose an enrolled PC.");
    if (db.sessions.some((s) => s.pc_id === pc.id && s.ended_at === null)) return sendError(res, 409, "pc_busy", `${pc.name} already has an active session.`);
    const customer = typeof body.customer === "string" ? body.customer.trim() : "";
    if (customer === "") return sendError(res, 422, "invalid_customer", "Enter a customer label.");
    const minutes = body.minutes === undefined || body.minutes === null ? null : Number(body.minutes);
    if (minutes !== null && (!Number.isFinite(minutes) || minutes <= 0)) return sendError(res, 422, "invalid_minutes", "Booked length must be a positive number of minutes.");
    const session = { id: id(++db.seq), pc_id: pc.id, customer, started_at: iso(Date.now()), planned_end_at: minutes === null ? null : iso(Date.now() + minutes * 60_000), ended_at: null, end_reason: null, end_reason_label: null, end_note: null, warned_at: null, escalated_at: null };
    db.sessions.push(session);
    return sendJson(res, 201, sessionView(session));
  }
  match = /^\/api\/v1\/sessions\/([^/]+)(?:\/(extend|end))?$/.exec(path);
  if (match && method === "GET" && !match[2]) {
    const session = db.sessions.find((s) => s.id === match[1]);
    if (!session) return sendError(res, 404, "not_found", "That session does not exist.");
    const equipment = db.assets.filter((a) => a.pc_id === session.pc_id).map((a) => ({ asset_id: a.id, label: a.label, state: a.observation === "missing" ? "missing" : a.observation === "unobservable" ? "unverified" : "verified", state_label: a.observation === "missing" ? "Missing" : a.observation === "unobservable" ? "Unverified" : "Verified", checked_at: session.started_at }));
    const alerts = db.alerts.filter((a) => a.pc_id === session.pc_id).slice(0, 4).map((a) => ({ id: a.id, kind: a.kind, severity: a.severity, state: a.state, detail: a.detail, created_at: a.created_at }));
    return sendJson(res, 200, { ...sessionView(session), equipment, alerts });
  }
  if (match && match[2] === "extend" && method === "POST") {
    const session = db.sessions.find((s) => s.id === match[1]);
    if (!session) return sendError(res, 404, "not_found", "That session does not exist.");
    if (session.ended_at !== null) return sendError(res, 409, "session_ended", "An ended session cannot be extended.");
    let body = {};
    try { body = JSON.parse(bodyText); } catch { /* empty */ }
    const minutes = Number(body.minutes);
    if (!Number.isFinite(minutes) || minutes <= 0) return sendError(res, 422, "invalid_minutes", "Enter a positive number of minutes.");
    const base = session.planned_end_at === null ? Date.now() : Math.max(Date.now(), Date.parse(session.planned_end_at));
    session.planned_end_at = iso(base + minutes * 60_000);
    return sendJson(res, 200, sessionView(session));
  }
  if (match && match[2] === "end" && method === "POST") {
    const session = db.sessions.find((s) => s.id === match[1]);
    if (!session) return sendError(res, 404, "not_found", "That session does not exist.");
    if (session.ended_at !== null) return sendError(res, 409, "session_ended", "This session has already ended.");
    let body = {};
    try { body = JSON.parse(bodyText); } catch { /* empty */ }
    if (!["customer_left", "operator_ended"].includes(body.reason)) return sendError(res, 422, "invalid_reason", "Choose an end reason.");
    session.ended_at = iso(Date.now());
    session.end_reason = body.reason;
    session.end_reason_label = body.reason === "customer_left" ? "Customer left" : "Ended by staff";
    session.end_note = typeof body.note === "string" && body.note.trim() !== "" ? body.note.trim() : null;
    return sendJson(res, 200, sessionView(session));
  }

  // Inventory ------------------------------------------------------------
  if (path === "/api/v1/inventory/import-template" && method === "GET") {
    const csv = "label,category,serial,notes,pc\nKB-06,keyboard,KB-06-9F1A,Spare keyboard,\nMS-06,mouse,MS-06-2D77,Desk 2,PC-02\n";
    return sendText(res, 200, csv, "text/csv; charset=utf-8", { "Content-Disposition": 'attachment; filename="krida-inventory-template.csv"' });
  }
  if (path === "/api/v1/inventory/import" && method === "POST") {
    const lines = bodyText.split(/\r?\n/).filter((line) => line.trim() !== "");
    if (lines.length < 2 || !lines[0].toLowerCase().startsWith("label,category")) return sendError(res, 400, "invalid_import", "The import could not be saved: row 1: expected the template header label,category.");
    let imported = 0;
    let assigned = 0;
    let withSerial = 0;
    for (const line of lines.slice(1)) {
      const [label, category = "other", serial = "", notes = "", pcName = ""] = line.split(",");
      const pc = db.pcs.find((p) => p.name === pcName.trim());
      db.assets.push({ id: id(++db.seq), label: label.trim(), category, serial: serial.trim() || null, notes: notes.trim() || null, state: pc ? "assigned" : "in_stock", state_label: pc ? "Assigned" : "In stock", observation: pc ? "in_place" : "in_stock", needs_attention: false, pc_id: pc?.id ?? null, pc_name: pc?.name ?? null, assigned_at: pc ? iso(Date.now()) : null, seen_pc_id: pc?.id ?? null, seen_pc_name: pc?.name ?? null, seen_pc_count: pc ? 1 : 0, created_at: iso(Date.now()), updated_at: iso(Date.now()), retired_at: null });
      imported += 1;
      if (pc) assigned += 1;
      if (serial.trim() !== "") withSerial += 1;
    }
    return sendJson(res, 200, { imported, assigned, with_serial: withSerial });
  }
  if (path === "/api/v1/inventory/export" && method === "GET") {
    const rows = [["label", "category", "serial", "state", "observation", "pc", "needs_attention"]];
    for (const a of db.assets) rows.push([a.label, a.category, a.serial ?? "", a.state, a.observation, a.pc_name ?? "", a.needs_attention ? "yes" : "no"]);
    return sendText(res, 200, toCsv(rows), "text/csv; charset=utf-8", { "Content-Disposition": 'attachment; filename="krida-inventory.csv"' });
  }
  if (path === "/api/v1/inventory" && method === "GET") {
    const q = (url.searchParams.get("q") ?? "").toLowerCase();
    const category = url.searchParams.get("category");
    const state = url.searchParams.get("state");
    const pcId = url.searchParams.get("pc_id");
    const attention = url.searchParams.get("attention") === "true";
    const sort = url.searchParams.get("sort") ?? "label";
    const dir = url.searchParams.get("dir") === "desc" ? -1 : 1;
    let list = db.assets.filter((a) => (q === "" || `${a.label} ${a.serial ?? ""} ${a.pc_name ?? ""}`.toLowerCase().includes(q)) && (!category || a.category === category) && (!state || a.state === state) && (!pcId || a.pc_id === pcId) && (!attention || a.needs_attention));
    const sortKey = { label: "label", category: "category", state: "state", assigned: "assigned_at", registered: "created_at" }[sort] ?? "label";
    list = [...list].sort((a, b) => String(a[sortKey] ?? "").localeCompare(String(b[sortKey] ?? "")) * dir);
    const page = paginate(list, url, 25);
    return sendJson(res, 200, { assets: page.slice, total: page.total, limit: page.limit, offset: page.offset, export_limit: 20000 });
  }
  if (path === "/api/v1/inventory" && method === "POST") {
    let body = {};
    try { body = JSON.parse(bodyText); } catch { /* empty */ }
    const pc = db.pcs.find((p) => p.id === body.pc_id) ?? null;
    const label = typeof body.label === "string" && body.label.trim() !== "" ? body.label.trim() : `Unit-${db.assets.length + 1}`;
    const asset = { id: id(++db.seq), label, category: body.category ?? "other", serial: body.serial?.trim() || null, notes: body.notes?.trim() || null, state: pc ? "assigned" : "in_stock", state_label: pc ? "Assigned" : "In stock", observation: pc ? "in_place" : "in_stock", needs_attention: false, pc_id: pc?.id ?? null, pc_name: pc?.name ?? null, assigned_at: pc ? iso(Date.now()) : null, seen_pc_id: pc?.id ?? null, seen_pc_name: pc?.name ?? null, seen_pc_count: pc ? 1 : 0, created_at: iso(Date.now()), updated_at: iso(Date.now()), retired_at: null };
    db.assets.push(asset);
    return sendJson(res, 201, asset);
  }
  match = /^\/api\/v1\/inventory\/([^/]+)(?:\/(assign|unassign|retire|restore))?$/.exec(path);
  if (match) {
    const asset = db.assets.find((a) => a.id === match[1]);
    if (!asset) return sendError(res, 404, "not_found", "That peripheral does not exist.");
    if (method === "PATCH" && !match[2]) {
      let body = {};
      try { body = JSON.parse(bodyText); } catch { /* empty */ }
      if (body.label !== undefined) asset.label = body.label;
      if (body.category !== undefined) asset.category = body.category;
      if (body.serial !== undefined) asset.serial = body.serial === "" ? null : body.serial;
      if (body.notes !== undefined) asset.notes = body.notes === "" ? null : body.notes;
      asset.updated_at = iso(Date.now());
      return sendJson(res, 200, asset);
    }
    if (method === "POST" && match[2] === "assign") {
      let body = {};
      try { body = JSON.parse(bodyText); } catch { /* empty */ }
      const pc = db.pcs.find((p) => p.id === body.pc_id);
      if (!pc) return sendError(res, 404, "pc_not_found", "That PC does not exist.");
      asset.pc_id = pc.id; asset.pc_name = pc.name; asset.state = "assigned"; asset.state_label = "Assigned"; asset.observation = "in_place"; asset.assigned_at = iso(Date.now()); asset.needs_attention = false;
      return sendJson(res, 200, asset);
    }
    if (method === "POST" && match[2] === "unassign") {
      asset.pc_id = null; asset.pc_name = null; asset.state = "in_stock"; asset.state_label = "In stock"; asset.observation = "in_stock"; asset.assigned_at = null; asset.needs_attention = false;
      return sendJson(res, 200, asset);
    }
    if (method === "POST" && match[2] === "retire") {
      if (asset.state === "assigned") return sendError(res, 409, "asset_assigned", "Unassign the peripheral before retiring it.");
      asset.state = "retired"; asset.state_label = "Retired"; asset.observation = "retired"; asset.retired_at = iso(Date.now()); asset.needs_attention = false;
      return sendJson(res, 200, asset);
    }
    if (method === "POST" && match[2] === "restore") {
      asset.state = "in_stock"; asset.state_label = "In stock"; asset.observation = "in_stock"; asset.retired_at = null;
      return sendJson(res, 200, asset);
    }
  }

  // Events / audit -------------------------------------------------------
  if (path === "/api/v1/events/export" && method === "GET") {
    const rows = [["occurred_at", "kind", "pc", "device"]];
    for (const e of db.events) rows.push([e.occurred_at, e.kind, e.pc_name, e.payload?.device?.name ?? ""]);
    return sendText(res, 200, toCsv(rows), "text/csv; charset=utf-8", { "Content-Disposition": 'attachment; filename="krida-events.csv"' });
  }
  if (path === "/api/v1/events" && method === "GET") {
    const kind = url.searchParams.get("kind");
    const pcId = url.searchParams.get("pc_id");
    const q = (url.searchParams.get("q") ?? "").toLowerCase();
    const list = db.events.filter((e) => (!kind || e.kind === kind) && (!pcId || e.pc_id === pcId) && (q === "" || `${e.pc_name} ${e.kind} ${JSON.stringify(e.payload)}`.toLowerCase().includes(q)));
    const limit = Math.min(200, Math.max(1, Number(url.searchParams.get("limit") ?? 50) || 50));
    const cursor = url.searchParams.get("cursor");
    const start = cursor ? Number(Buffer.from(cursor, "base64url").toString("utf8")) || 0 : 0;
    const page = list.slice(start, start + limit);
    const next = start + limit < list.length ? Buffer.from(String(start + limit)).toString("base64url") : null;
    return sendJson(res, 200, { events: page, next_cursor: next, retention: { days: 30, oldest_occurred_at: db.events.at(-1)?.occurred_at ?? null, newest_occurred_at: db.events[0]?.occurred_at ?? null }, export_limit: 20000 });
  }
  if (path === "/api/v1/audit/export" && method === "GET") {
    const rows = [["created_at", "actor", "action", "target"]];
    for (const e of db.audit) rows.push([e.created_at, e.actor_email ?? e.actor_kind, e.action, e.target_id ?? ""]);
    return sendText(res, 200, toCsv(rows), "text/csv; charset=utf-8", { "Content-Disposition": 'attachment; filename="krida-audit.csv"' });
  }
  if (path === "/api/v1/audit" && method === "GET") {
    const q = (url.searchParams.get("q") ?? "").toLowerCase();
    const since = url.searchParams.get("since");
    const until = url.searchParams.get("until");
    const list = db.audit.filter((e) => (q === "" || `${e.action} ${e.actor_email ?? ""} ${JSON.stringify(e.metadata)}`.toLowerCase().includes(q)) && (!since || Date.parse(e.created_at) >= Date.parse(since)) && (!until || Date.parse(e.created_at) <= Date.parse(until)));
    const page = paginate(list, url, 50);
    return sendJson(res, 200, { entries: page.slice, total: page.total, limit: page.limit, offset: page.offset, retention: { days: null, oldest_created_at: db.audit.at(-1)?.created_at ?? null, newest_created_at: db.audit[0]?.created_at ?? null }, export_limit: 20000 });
  }

  // Settings -------------------------------------------------------------
  if (path === "/api/v1/settings/policy" && method === "GET") return sendJson(res, 200, policyView());
  if (path === "/api/v1/settings/policy" && method === "PATCH") {
    let body = {};
    try { body = JSON.parse(bodyText); } catch { /* empty */ }
    if (typeof body.enabled !== "boolean" || !Number.isInteger(body.warning_after_secs) || !Number.isInteger(body.grace_secs) || body.warning_after_secs < 30 || body.warning_after_secs > 3600 || body.grace_secs < 30 || body.grace_secs > 3600) return sendError(res, 422, "invalid_policy", "Warning and grace must be whole minutes from 1 to 60.");
    db.policy = { enabled: body.enabled, warning_after_secs: body.warning_after_secs, grace_secs: body.grace_secs, updated_at: iso(Date.now()) };
    return sendJson(res, 200, policyView());
  }

  // Administration -------------------------------------------------------
  if (path === "/api/v1/users" && method === "GET") return sendJson(res, 200, { users: db.users });
  if (path === "/api/v1/users" && method === "POST") {
    let body = {};
    try { body = JSON.parse(bodyText); } catch { /* empty */ }
    if (db.users.some((u) => u.email === body.email)) return sendError(res, 409, "email_taken", "An account with that email already exists.");
    const user = { id: id(++db.seq), email: body.email, display_name: body.display_name, role: body.role, is_active: true, created_at: iso(Date.now()), last_login_at: null };
    db.users.push(user);
    return sendJson(res, 201, { id: user.id, email: user.email, role: user.role });
  }
  match = /^\/api\/v1\/users\/([^/]+)\/deactivate$/.exec(path);
  if (match && method === "POST") {
    const user = db.users.find((u) => u.id === match[1]);
    if (!user) return sendError(res, 404, "not_found", "That operator does not exist.");
    user.is_active = false;
    return sendJson(res, 200, { status: "ok" });
  }
  if (path === "/api/v1/enrollment-tokens" && method === "GET") return sendJson(res, 200, { tokens: db.tokens.map(tokenView) });
  if (path === "/api/v1/enrollment-tokens" && method === "POST") {
    let body = {};
    try { body = JSON.parse(bodyText); } catch { /* empty */ }
    const token = { id: id(++db.seq), label: body.label, expires_at: iso(Date.now() + Number(body.hours) * 3600_000), used_at: null, created_at: iso(Date.now()) };
    db.tokens.unshift(token);
    return sendJson(res, 201, { id: token.id, label: token.label, token: `krida_enrol_${randomUUID().replaceAll("-", "").slice(0, 28)}`, expires_at: token.expires_at });
  }

  return sendError(res, 404, "not_found", `No fixture route for ${method} ${path}.`);
}

const server = createServer(async (req, res) => {
  try {
    const url = new URL(req.url ?? "/", `http://${req.headers.host ?? "127.0.0.1"}`);
    const path = url.pathname;

    if (path === "/__fixture/reset" && req.method === "POST") {
      reset();
      return sendJson(res, 200, { status: "reset" });
    }

    if (path.startsWith("/api/v1/") || path === "/healthz") {
      if (path === "/healthz") return handleApi(req, res, url, path, "");
      const bodyText = ["POST", "PATCH", "PUT"].includes(req.method ?? "") ? await readBody(req) : "";
      return handleApi(req, res, url, path, bodyText);
    }

    // Static SPA ---------------------------------------------------------
    let relative = decodeURIComponent(path);
    if (relative.endsWith("/")) relative += "index.html";
    let file = resolve(DIST, `.${relative}`);
    if (!file.startsWith(DIST) || !existsSync(file) || statSync(file).isDirectory()) {
      file = join(DIST, "index.html");
    }
    if (!existsSync(file)) {
      return sendText(res, 503, "Run `pnpm build` before starting the UI fixture.", "text/plain; charset=utf-8");
    }
    const ext = extname(file);
    const data = readFileSync(file);
    res.writeHead(200, {
      "Content-Type": MIME[ext] ?? "application/octet-stream",
      "Content-Length": data.length,
      "Cache-Control": ext === ".html" ? "no-store" : "public, max-age=31536000, immutable",
      "Content-Security-Policy": "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self' ws: wss:; base-uri 'self'; form-action 'self'; frame-ancestors 'none'",
      "X-Content-Type-Options": "nosniff",
      "Referrer-Policy": "same-origin",
    });
    res.end(data);
  } catch (error) {
    res.writeHead(500, { "Content-Type": "application/json; charset=utf-8" });
    res.end(JSON.stringify({ code: "fixture_error", message: String(error) }));
  }
});

// Minimal RFC 6455 server text frame for the live hello, so the console shows
// "Live" without pulling a WebSocket dependency into the fixture.
server.on("upgrade", (req, socket) => {
  const key = req.headers["sec-websocket-key"];
  if (typeof key !== "string") {
    socket.destroy();
    return;
  }
  const accept = createHash("sha1").update(`${key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11`).digest("base64");
  socket.write(
    "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n" +
      `Sec-WebSocket-Accept: ${accept}\r\n\r\n`,
  );
  const hello = JSON.stringify({ type: "hello", user_id: id(0xb01), server_time: iso(Date.now()), protocol_version: 1 });
  const payload = Buffer.from(hello, "utf8");
  const header = payload.length < 126 ? Buffer.from([0x81, payload.length]) : Buffer.from([0x81, 126, payload.length >> 8, payload.length & 0xff]);
  socket.write(Buffer.concat([header, payload]));
  socket.on("data", (chunk) => {
    // Reply to ping frames with pong, and close cleanly when asked.
    if ((chunk[0] & 0x0f) === 0x8) socket.end(Buffer.from([0x88, 0x00]));
    if ((chunk[0] & 0x0f) === 0x9) socket.write(Buffer.concat([Buffer.from([0x8a, chunk.length - 6]), chunk.subarray(6)]));
  });
  socket.on("error", () => undefined);
});

server.listen(PORT, HOST, () => {
  console.log(`KRIDA UI fixture on http://${HOST}:${PORT} (dist: ${DIST})`);
});
