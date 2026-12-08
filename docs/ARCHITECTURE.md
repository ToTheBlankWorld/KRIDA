# KRIDA — System Architecture

| Field | Value |
| --- | --- |
| Status | **Target architecture.** Stage 00 has established the repository, workspace and engineering standards only. Each section states the stage at which its design becomes live code. |
| Audience | Engineers implementing KRIDA, and reviewers assessing the design before it is built |
| Related | [SECURITY.md](SECURITY.md), [DECISIONS.md](DECISIONS.md), [PROJECT_ROADMAP.md](PROJECT_ROADMAP.md) |

---

## 1. Purpose and scope

KRIDA protects and manages the shared gaming equipment of a single venue — typically 30 to 100+ PCs on one local network — and reports what is happening to a venue owner in real time.

The system is **LAN-first**: the venue's own network is the only transport required for all core functionality. There is no cloud dependency, no mandatory internet egress and no vendor-operated control plane. Future outbound integrations (Telegram, e-mail, push notifications) are strictly optional side channels and must never become a single point of failure.

### 1.1 In scope

- Event-driven peripheral arrival, removal and identity tracking on every registered PC.
- Classification of peripheral disconnections so that transient or explainable events do not become false theft alarms.
- PC liveness, health telemetry and inventory.
- Real-time alerting, acknowledgement and resolution with a full audit trail.
- Customer session tracking and per-session equipment verification.
- Role-based administration of the venue.
- Offline tolerance: agents queue work while the server is unreachable and drain it afterwards.

### 1.2 Explicit non-goals

The following are deliberately out of scope. They are documented because they are frequently requested in this product category, and because adding any of them later must be a deliberate, reviewed decision — not an accidental side effect.

- Remote shell execution, arbitrary command dispatch, file transfer or remote desktop.
- Keylogging, screen capture, clipboard capture, browser history, credential collection.
- Hidden or stealth installation. The agent is registered through the Windows Service Control Manager by an administrator and is visible in `services.msc`.
- Content filtering or parental controls on customer machines.
- DRM or licence enforcement on customer machines.
- Cross-venue/cloud federation in the first release (the data model leaves room; the implementation does not presume it).

---

## 2. System context

```text
                     ┌───────────────────┐
                     │   Venue Owner     │
                     │  (browser)        │
                     └─────────┬─────────┘
                               │ HTTPS + WebSocket
                               ▼
┌──────────────────────────────────────────────────────────────────────┐
│                        VENUE LOCAL NETWORK                           │
│                                                                      │
│   ┌────────────────────┐        ┌──────────────────────────────┐     │
│   │  Gaming PC x N     │        │  Server host                 │     │
│   │  ┌──────────────┐  │        │  ┌────────────────────────┐  │     │
│   │  │ KRIDA Agent  │──┼───────►│  │ KRIDA Server           │  │     │
│   │  │ (service)    │  │  TLS   │  │  REST + WS             │  │     │
│   │  └──────┬───────┘  │        │  └───────┬────────────────┘  │     │
│   │         │ HID/USB  │        │          │ SQL               │     │
│   │  ┌──────▼───────┐  │        │  ┌───────▼────────────────┐  │     │
│   │  │ Peripherals  │  │        │  │ PostgreSQL             │  │     │
│   │  └──────────────┘  │        │  └────────────────────────┘  │     │
│   └────────────────────┘        └──────────────────────────────┘     │
│                                                                      │
└──────────────────────────────────────────────────────────────────────┘

        ( optional, never required )      │
                                          ▼
                        Telegram / e-mail / push gateway
```

### 2.1 Actors

| Actor | Trust | Capabilities |
| --- | --- | --- |
| **Venue owner** | Fully trusted operator | Everything: fleet, alerts, sessions, users, policy, audit |
| **Manager** | Trusted staff | Fleet operations, alerts, sessions, inventory; cannot manage owner accounts or security policy |
| **Technician** | Limited staff | View fleet/alerts, register and reassign peripherals, acknowledge alerts |
| **Viewer** | Read-only | View dashboards and history; no mutations |
| **KRIDA Agent** | Semi-trusted: provisioned per PC | Write device/heartbeat data for **its own** PC only |
| **Venue customer** | Untrusted | No credentials. Physically interacts with the PC and its peripherals |

### 2.2 Trust boundaries

1. **Customer ↔ gaming PC**: physical boundary. Everything the customer can do must be survivable, not preventable — the agent observes, it does not lock the machine.
2. **Agent ↔ server**: network boundary inside the venue LAN. Authenticated, encrypted, per-agent credentials. An agent is trusted for its own PC and nothing else.
3. **Browser ↔ server**: untrusted network boundary. Session-authenticated, server-side authorisation, CSRF-protected.
4. **Server ↔ database**: local process boundary. Least-privilege database role, parameterised queries only.

Full threat analysis is in [SECURITY.md](SECURITY.md).

---

## 3. Component architecture

The system is three deployable components plus one shared library crate. Components communicate only through versioned, serialised contracts defined in `krida-core`; they never share process memory or database connections.

```text
crates/
├── krida-core      Pure domain + protocol types. No I/O, no async, no platform code.
├── krida-agent     Windows service binary. Depends on krida-core.
├── krida-server    Axum server binary. Depends on krida-core.
└── krida-cli       Operator CLI (bootstrap, provisioning, diagnostics).
```

### 3.1 `krida-core` — shared contract

**Introduced: Stage 01.** Contains:

- Domain identifiers (`PcId`, `AgentId`, `DeviceId`, `EventId`, `AlertId`, `UserId`, `SessionId`) as distinct newtypes over UUID, so an ID cannot be passed where another kind is expected.
- Peripheral taxonomy (`DeviceCategory`), event taxonomy (`DeviceEventKind`), alert taxonomy (`AlertKind`), severities.
- Wire DTOs for every agent and dashboard endpoint, including the protocol version.
- Typed errors and error codes that appear in API responses.
- Validation helpers (identifier formats, hostname rules, bounds).

Constraints: this crate has **no** `tokio`, no `sqlx`, no `windows`, no filesystem access. It is deterministic and trivially testable, which is what makes cross-component contract tests cheap.

### 3.2 `krida-agent` — the Windows service

**Introduced: Stages 02–03, network layer in Stage 05.**

```text
                       ┌──────────────────────────────────────┐
                       │        krida-agent (service)         │
                       │                                      │
  Win32 device  ──────►│ Device Monitor thread                │
  notifications        │  CM_Register_Notification            │
                       │  (message-pump thread)               │
                       │        │ bounded channel           │
                       │        ▼                             │
                       │ Device State Machine                 │
                       │  identity · debounce · verify window │
                       │        │                             │
                       │        ▼                             │
                       │ Event Pipeline ──────────────────────┼──► Outbox (SQLite)
                       │  normalise · classify · dedupe       │         │
                       │                                      │         │
                       │ Health Sampler (Tokio interval)      │         │
                       │  CPU · RAM · disk · uptime           │         │
                       │                                      │         │
                       │ Transport Worker (Tokio)  ◄──────────┼─────────┘
                       │  enroll · heartbeat · upload events  │
                       │  exponential backoff + jitter        │
                       └──────────────────────────────────────┘
```

**Threading model.** A small, fixed thread budget — the agent must be invisible on a gaming machine's resource monitor:

| Thread | Purpose | Idle cost |
| --- | --- | --- |
| SCM dispatcher | Windows service control events; must return within ~30 s | Blocked on `SERVICE_CONTROL` |
| Device notification | Owns `CM_Register_Notification`; runs a Win32 message pump | Blocked in `GetMessage` |
| Tokio runtime (2 workers) | Health sampling, transport, timers | Parked |

Device monitoring is **event-driven**; there is no enumeration polling loop. Enumeration happens on: service start, device arrival, device removal, and explicit resync requests. A full `SetupAPI` enumeration is O(milliseconds) and runs only when something actually changed.

**Device identity.** The unit of identity is the *physical* device, not the operating system's interface node. A composite USB receiver exposing keyboard and mouse HID collections is one physical device, and neither child is reported as a directly identifiable peripheral. See §6.

**Durable outbox.** Events are written to a local SQLite database before any network attempt, then delivered at-least-once with stable event IDs. The server deduplicates on `(pc_id, event_id)`, so retries and crashes are safe. The outbox is size-capped (default 50 000 events / 30 days) with FIFO eviction of the oldest *low-value* telemetry first, and a hard stop on eviction of security events — those are never silently dropped; if the cap is reached the agent raises a local `outbox_full` condition that is reported on the next successful heartbeat.

**Secrets at rest.** The agent credential is sealed with Windows DPAPI at machine scope (`CryptProtectData` with `CRYPTPROTECT_LOCAL_MACHINE`), stored under `%ProgramData%\KRIDA\`. The raw secret is never written to disk, logs or crash dumps.

**Least privilege.** The service account is `NT AUTHORITY\LocalService` where possible. SetupAPI enumeration of device properties and `CM_Register_Notification` do not require administrative rights; only installation/uninstallation does. This is verified in Stage 03 and documented with the required Windows rights.

### 3.3 `krida-server` — the central server

**Introduced: Stages 04–06.**

```text
┌──────────────────────────── krida-server ─────────────────────────────┐
│                                                                       │
│  Tower middleware stack (outermost → innermost)                       │
│    request-id · tracing · body-limit · timeout · CORS(off by default) │
│    · rate-limit · TLS · auth extractor · RBAC guard                   │
│                                                                       │
│  Routes                                                               │
│    /api/v1/agent/*    bearer agent credential, per-PC scope           │
│    /api/v1/auth/*     session login/logout                            │
│    /api/v1/*          session cookie + RBAC                           │
│    /api/v1/ws         WebSocket hub (ticket auth)                     │
│    /                  static dashboard assets (SPA fallback)          │
│                                                                       │
│  Domain services                                                      │
│    enrollment · liveness · ingest · alerts · sessions · audit         │
│                                                                       │
│  Repositories (sqlx)  ──►  PostgreSQL                                 │
└───────────────────────────────────────────────────────────────────────┘
```

**Layering rule.** Handlers translate HTTP; they contain no business rules. Services own policy and transactions. Repositories own SQL. This keeps the alert engine testable without an HTTP client and keeps SQL out of handlers.

**Background workers.**

| Worker | Interval | Responsibility |
| --- | --- | --- |
| Liveness sweeper | 10 s | Marks agents stale/offline and raises `pc_offline` / `agent_unresponsive` |
| Alert verifier | 5 s | Applies verification windows before an alert is raised |
| Retention | hourly | Purges telemetry beyond the configured retention horizon |
| Outbox broadcaster | event-driven | Fans domain events to the WebSocket hub |

All workers are cancellable through a single `CancellationToken` and drain on shutdown.

### 3.4 `web` — the owner dashboard

**Introduced: Stage 07.** React + TypeScript SPA, built with Vite, styled with Tailwind, built on Radix UI primitives with a local component library.

- Served by the Rust server from the same origin as the API. Same-origin avoids CORS entirely and lets the session cookie be `SameSite=Strict` with no cross-site exceptions.
- No client-side authorisation decisions. The UI hides controls it knows the user cannot use, but every request is authorised again on the server.
- Live updates via the WebSocket hub; HTTP is used for all mutations and for initial page loads.
- No fabricated data. Empty states are explicit; a component that has no backend data shows an empty state, never a plausible-looking placeholder.

---

## 4. Deployment topology

### 4.1 Single-venue deployment (target for release 1.0)

| Component | Host | Port | Protocol |
| --- | --- | --- | --- |
| KRIDA Server (API + SPA) | Server PC | 8443 | HTTPS/WSS (TLS 1.3) |
| KRIDA Server (health probe, loopback only) | Server PC | 8081 | HTTP on `127.0.0.1` |
| PostgreSQL | Server PC | 5432 | Loopback only — never exposed to the LAN |
| KRIDA Agent | Each gaming PC | — | Outbound only |

**Surfaces:** the server exposes one LAN-facing port. PostgreSQL binds to loopback. The agent makes outbound connections only and listens on nothing. Port 80 is not opened; if plain HTTP is needed for a first-run redirect it is a documented opt-in for the setup wizard only and is disabled in production configuration.

**Name resolution.** The server registers itself on the LAN, and the dashboard is documented as `https://krida-server.local:<port>`. mDNS/LLMNR availability differs between Windows versions and routers, so the deployment guide documents three supported access paths in order of preference: dedicated A record on the venue router, static entry in the hosts file, or direct IP. Named access is a convenience, never a requirement for the certificate (see §5.3).

### 4.2 Development deployment

PostgreSQL runs in Docker, the server runs from `cargo run`, the agent runs as a console binary with a mock platform adapter, and the dashboard runs under the Vite dev server on `localhost` with an explicit CORS allow-list enabled only in `development` profile.

---

## 5. Identity and trust

### 5.1 Three independent identity domains

| Domain | Subject | Credential | Lifetime |
| --- | --- | --- | --- |
| **PC** | A registered gaming PC | PC UUID, immutable once enrolled | Lifetime of the record |
| **Agent** | The agent process on that PC | 256-bit random bearer secret | Long-lived, rotatable, revocable |
| **User** | A human operator | Argon2id password hash + server session | Session 12 h idle / 7 d absolute |

These never substitute for one another: a user session cannot read agent endpoints, and an agent credential cannot reach a single dashboard route.

### 5.2 Agent provisioning flow

```text
Owner                Server                        Agent (on target PC)
  │                    │                                    │
  │ POST /pcs          │                                    │
  ├───────────────────►│ create PC record (no credential)    │
  │                    │                                    │
  │ POST /pcs/:id/enrollment-token                          │
  ├───────────────────►│ token = 256-bit CSPRNG              │
  │◄───────────────────┤ return token ONCE (never stored raw)│
  │                    │                                    │
  │  install agent with --server --token                    │
  ├────────────────────┼───────────────────────────────────►│
  │                    │◄── POST /agent/enroll {token,…} ───┤
  │                    │ verify hash, single-use, not expired│
  │                    │ mint agent secret, store SHA-256    │
  │                    ├─── {pc_id, agent_secret} ─────────►│
  │                    │                                    │ seal with DPAPI
```

Properties: no shared secret ships in the binary; a token is bound to exactly one PC record; tokens are single-use and expire after 15 minutes by default; the exchange happens over TLS so the secret is never observable on the wire. An agent that presents a valid secret for PC A can only ever write data for PC A — the PC identity is derived from the credential lookup, never from a body field.

### 5.3 TLS and certificate strategy

KRIDA runs a small local PKI so that encrypted transport does not depend on internet reachability or public DNS:

- `krida-server init` (Stage 05) generates a venue root CA and a server certificate.
- The root CA private key is written only to the server host, permissions-restricted, and is used solely to issue/renew the server certificate.
- Agents ship with **certificate pinning to the venue CA** configured at enrollment, so a share-level man-in-the-middle cannot simply present a different certificate — the agent trusts one specific CA or one specific SPKI hash.
- The dashboard is served with the same server certificate. The deployment guide documents installing the venue CA into the owner workstation's trust store so that browsers accept the certificate without warnings.
- Plain HTTP is available only on loopback and only in the `development` profile.

Rationale and rejected alternatives are recorded in [DECISIONS.md](DECISIONS.md#d-005-tls-with-a-venue-local-ca-instead-of-plain-http-on-the-lan).

---

## 6. Peripheral identity model

This is the heart of the product and the area where naive implementations fail.

### 6.1 Why a device instance ID is not a device identity

Windows may expose one physical peripheral as several interface nodes (HID collections), and a USB receiver as a hub with children. A composite gaming mouse typically appears as:

```text
USB\VID_046D&PID_C547\5&2F4A1B3C&0&1          ← physical device (parent)
  HID\VID_046D&PID_C547&MI_00\...              ← HID collection (interface)
  HID\VID_046D&PID_C547&MI_01\...              ← HID collection (interface)
```

Treating a HID collection as the asset produces duplicate inventory rows, false "disconnects" when only one collection is re-enumerated, and — worse — reports an unfalsifiable identity that changes across ports.

### 6.2 Identity key

Identity is computed from the strongest available evidence, in descending confidence:

| Priority | Evidence | Example key | Confidence |
| --- | --- | --- | --- |
| 1 | USB serial number | `usb:046d:c547:sn=3F9A21C0` | High — survives port changes |
| 2 | USB topology path (parent hub + port chain) | `usb:046d:c547:path=1-3.4` | Medium — survives reboot, not replug |
| 3 | Instance ID normalised (port tokens stripped) | `usb:046d:c547:inst=5&2F4A1B3C` | Low — changes with port/session |
| 4 | VID/PID + friendly name | `usb:046d:c547:model=G502` | Very low — ambiguous across identical units |

The identity key always records which evidence tier produced it, so the UI can express confidence instead of implying false precision. Two identical mice on two PCs are distinguished by their PC UUID; two identical mice on one PC are distinguished only if they expose serials.

### 6.3 Receiver and composite handling

- A physical device that exposes multiple HID collections is collapsed into one inventory entry.
- A device matching known 2.4 GHz receiver signatures (multi-collection HID with no serial, vendor receiver name pattern) is classified `WirelessReceiver` and **is not** reported as a mouse or keyboard.
- Children of such a receiver are attached to it but never promoted to independently tracked assets.
- Bluetooth peripherals use the Bluetooth address as identity and are distinguished from USB devices with the same VID/PID.
- This classification is heuristic. The dashboard surfaces the classification and the evidence for it, and lets the owner correct it; a heuristic is never presented as ground truth.

### 6.4 Disconnection classification

Removal of a device is an *observation*, not a conclusion. The state machine applies, in order:

1. **Immediate local facts** — did the parent USB device disappear, or only a child interface? Is the parent hub still present?
2. **Verification window** (configurable, default 30 s) — does the identity reappear within the window?
3. **Correlated context** — is a system shutdown in progress? Is the machine rebooting? Did the agent itself lose connectivity to the server at the same moment (which would make remote classification unreliable, not the device suspect)?
4. **Session context** — is a paying customer currently on the PC, and was that customer the last actor?

Only after these do we emit a `RegisteredDeviceDisconnected` event with the evidence attached. Whether it becomes a security alert depends on venue policy (Stage 06).

| Observed | Classification | Default alert |
| --- | --- | --- |
| Device returns within window, same identity | `TransientReset` | No |
| Parent hub disappears | `HubDisconnected` | Yes — one alert for the hub, children suppressed |
| Registered device gone, no return, in session | `RegisteredDeviceRemoved` | Yes, severity by category |
| Registered device gone, no session | `RegisteredDeviceRemoved` | Yes, lower severity |
| Agent exits before flushing (shutdown) | `AgentShutdown` | No — closes open session instead |
| Unknown USB arrives | `UnknownDeviceAttached` | Informational/Medium by policy |

---

## 7. Communication protocol

**Contract fixed in Stage 01; implemented in Stage 05.**

### 7.1 Conventions

- Base path `/api/v1`. Major version in the path; breaking changes require a major bump and a documented migration window.
- JSON over HTTPS. `Content-Type: application/json`. Request bodies limited to 1 MiB (agent), 64 KiB (dashboard mutations).
- Every request carries `X-KRIDA-Protocol: 1`. Mismatch returns `426 Upgrade Required` with a `min_protocol`/`max_protocol` body.
- Every response carries `X-Request-Id`, echoed from the request when supplied and generated otherwise; the same value appears in server logs.
- Errors use RFC 9457 `application/problem+json` with a stable machine-readable `code`.
- Timestamps are RFC 3339 with UTC offset; the server is authoritative for time but stores agent-reported occurrence times alongside its own receive time.

### 7.2 Agent endpoints

| Method | Path | Auth | Purpose |
| --- | --- | --- | --- |
| POST | `/agent/enroll` | enrollment token | Exchange token for a per-agent secret |
| POST | `/agent/heartbeat` | agent secret | Liveness, metrics, inventory revision |
| POST | `/agent/events` | agent secret | Batched device events, idempotent per event ID |
| PUT | `/agent/inventory` | agent secret | Full device snapshot with revision |
| GET | `/agent/config` | agent secret | Desired configuration (ETag) |
| POST | `/agent/credential/rotate` | agent secret | Rotate to a fresh secret |

Agent authentication: `Authorization: Bearer <secret>`; the server resolves the PC from the credential row using a constant-time comparison over the stored hash. The PC identity used for writes is taken from the credential, never from the request body.

### 7.3 Idempotency and replay

- Event IDs are UUIDv7 generated by the agent and stable across retries.
- `POST /agent/events` deduplicates on `(pc_id, event_id)` inside the ingestion transaction; a duplicate is acknowledged, not re-applied.
- Batches are applied atomically — a partially applied batch must never be observable.
- A stale `received_at` skew beyond ±10 minutes is recorded as a metric and does not reject the event; events are evidence and rejecting them would silently lose data.

### 7.4 Dashboard endpoints and live updates

REST for reads and all mutations; WebSocket for server-push. The socket authenticates with a short-lived single-use ticket fetched over the authenticated HTTP session, so the session cookie is never exposed to the WebSocket handshake and cannot be replayed by a third-party origin.

Server-push message types are versioned and additive: clients must ignore unknown `type` values.

---

## 8. Data model

**Introduced: Stage 04 (migrations).** PostgreSQL 16, all access through `sqlx`, every table created by a tracked migration.

```text
venues ─┬─< users ─< user_sessions
        ├─< pcs ─┬─< agent_credentials
        │        ├─< enrollment_tokens
        │        ├─< pc_devices >── devices
        │        ├─< device_events
        │        ├─< alerts
        │        ├─< gaming_sessions
        │        └─< heartbeat_samples
        ├─< settings
        └─< audit_log
```

| Table | Purpose | Key columns | Retention |
| --- | --- | --- | --- |
| `venues` | Venue identity and defaults | `id`, `name`, `timezone` | Permanent |
| `users` | Operators | `email` (unique, citext), `password_hash` (Argon2id), `role`, `status` | Permanent |
| `user_sessions` | Browser sessions | `token_hash`, `expires_at`, `revoked_at` | 30 days after expiry |
| `pcs` | Registered gaming PCs | `pc_number` (unique per venue), `hostname`, `pc_uuid` (unique) | Permanent |
| `agent_credentials` | Per-agent secrets | `pc_id`, `secret_hash`, `created_at`, `revoked_at` | Permanent (revocation is soft) |
| `enrollment_tokens` | One-time provisioning | `token_hash`, `pc_id`, `expires_at`, `used_at` | 30 days |
| `devices` | Physical peripherals | `identity_key` (unique per venue), `category`, `vendor_id`, `product_id`, `serial` | Permanent |
| `pc_devices` | Device attachment to a PC | `pc_id`, `device_id`, `instance_id`, `connection_state` | Permanent |
| `device_events` | Immutable event log | `event_id`, `pc_id`, `kind`, `occurred_at`, `received_at`, `evidence` (jsonb) | Configurable, default 365 d |
| `alerts` | Actionable findings | `kind`, `severity`, `state`, `opened_at`, `acknowledged_by`, `resolved_by` | Permanent |
| `gaming_sessions` | Customer rentals | `pc_id`, `started_at`, `ended_at`, `end_reason` | Permanent |
| `heartbeat_samples` | Telemetry time series | `pc_id`, `sampled_at`, `cpu_pct`, `mem_used`, `disk_used` | Default 30 d |
| `settings` | Policy and configuration | `key`, `value` (jsonb), `updated_by` | Permanent |
| `audit_log` | Append-only admin trail | `actor`, `action`, `target`, `metadata`, `created_at` | Permanent |

### 8.1 Integrity rules

- Foreign keys everywhere, `ON DELETE RESTRICT` by default. Deleting a PC with history is a soft delete (`retired_at`); history is never cascaded away.
- `audit_log` has no `UPDATE`/`DELETE` grant for the application role. It is append-only at the database privilege level, not merely by convention.
- Timestamps are `timestamptz`. The database stores UTC; rendering to local time is a presentation concern.
- Enumerated values are stored as text with `CHECK` constraints rather than PostgreSQL enums, so adding a value is a migration that does not require a table rewrite.

### 8.2 Indexing plan

`device_events (pc_id, occurred_at DESC)`, `device_events (kind, occurred_at DESC)`, `alerts (state, severity, opened_at DESC)`, `heartbeat_samples (pc_id, sampled_at DESC)`, `audit_log (created_at DESC)`, `pc_devices (pc_id)`, `pc_devices (device_id)`. Every index is justified by a query the application actually issues; unreferenced indexes are removed during Stage 13 review.

---

## 9. Failure modes and recovery

KRIDA is installed in a venue that is running a business. Downtime has a cost and silent data loss is unacceptable.

| Failure | Detection | Behaviour | Recovery |
| --- | --- | --- | --- |
| Server unreachable | Agent transport error | Agent keeps monitoring and buffering; backoff with jitter | Drains outbox in order on reconnect |
| Agent crash | SCM auto-restart | Service restarts; outbox persists on disk | Unflushed in-memory events lost, acknowledged in status |
| PC reboot | Shutdown notification | Agent flushes best-effort and marks a clean stop | New session on boot; devices re-enumerated |
| Database down | Connection pool errors | Server returns `503` with `Retry-After`; agents retry | Automatic reconnection; no data loss because ingestion is transactional |
| Server restart mid-ingest | Transaction rollback | Batch is atomic — all or nothing | Agent retries the batch; dedupe makes it safe |
| Clock skew | Agent-reported vs received time | Both stored; skew metric surfaced | Documented NTP requirement |
| Outbox full | Size cap reached | Evict low-value telemetry; raise local condition | Operator resolves via documented procedure |
| Credential revoked | `401 credential_revoked` | Agent stops sending and logs a clear local error | Operator re-enrols the PC |

---

## 10. Capacity and performance targets

Targets are **design budgets**. They become reported figures only after measurement in Stage 12; until then no number in this section is presented as measured.

| Dimension | Target |
| --- | --- |
| Fleet size | 100 PCs per server without configuration changes |
| Heartbeat load | 100 × every 15 s ≈ 7 req/s sustained |
| Event ingestion | 100 bursts/S peak (hub disconnection across the venue) |
| Alert latency | p95 < 2 s from agent observation to dashboard |
| Agent idle CPU | < 0.5 % of one core, averaged over 1 h |
| Agent RAM | < 40 MiB working set |
| Server RAM | < 300 MiB steady state at 100 agents |
| Server CPU | < 10 % of one core at 100 agents idle |
| Cold service start | < 2 s to first heartbeat attempt |

A benchmark methodology, hardware description and measured results will be published in [TESTING_STRATEGY.md](TESTING_STRATEGY.md) at Stage 12.

---

## 11. Technology choices

| Concern | Choice | Why (summary) |
| --- | --- | --- |
| Language | Rust, stable, edition 2024 | Memory safety without GC; small static binaries; first-class Windows FFI |
| Async runtime | Tokio | De-facto standard; required by Axum and sqlx |
| HTTP | Axum + Tower + Hyper | Composable middleware, typed extractors, WebSocket support |
| Database | PostgreSQL 16 + sqlx | Required; strong constraints, JSONB evidence, proven operational story |
| Migrations | sqlx migrations | Versioned and tracked, verified in CI against a real database |
| Serialisation | Serde + JSON | Ubiquitous, well-audited |
| Time | `chrono` | Explicit RFC 3339 handling; avoids hand-rolled time parsing |
| IDs | UUIDv7 | Time-ordered, sortable, globally unique, generated off-box where needed |
| Password hashing | Argon2id | Memory-hard, current OWASP recommendation |
| TLS | rustls via tokio-rustls | Memory-safe TLS; no OpenSSL deployment dependency |
| Windows APIs | `windows` crate | Maintained official Microsoft bindings |
| System metrics | `sysinfo` (evaluated against direct PDH/`GetSystemTimes`) | Adequate and maintained; re-validated in Stage 12 against accuracy requirements |
| Agent local store | SQLite (`rusqlite`, bundled) | Durable, transactional outbox without a service dependency |
| Frontend | React + TypeScript + Vite + Tailwind + Radix | Fast SPA build, accessible primitives, no runtime CDN dependency |

Rejected and deferred options are recorded with rationale in [DECISIONS.md](DECISIONS.md).

---

## 12. Evolution path

Designed-for, not built:

- **Notifications**: a `notifiers` trait with Telegram/e-mail adapters, driven from the alert engine through an outbox so that a broken notifier cannot block ingestion. Requires the venue to opt in and supply egress.
- **Mobile companion**: the REST/WS API is already the sole contract, so a mobile client is an additional consumer. Not started; not claimed.
- **Multi-venue**: `venues` exists in the schema with a single row. Multi-tenant isolation would require row-level security and a review of every query — deliberately not assumed.
- **Higher fleet density**: the server is stateless apart from the database, so horizontal scaling is possible if a venue ever needs it. Not built.
