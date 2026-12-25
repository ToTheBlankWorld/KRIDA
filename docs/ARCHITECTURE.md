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

**Introduced: Stages 02–03, network layer in Stage 05, Windows installer in Stage 13.**

```text
                       ┌──────────────────────────────────────────┐
   Service Control     │            krida-agent (service)         │
   Manager ───────────►│ service_host: dispatcher + control flags │
                       │        │ stop / pause / resume            │
   Win32 device  ─────►│ Device Monitor thread                    │
   notifications       │  CM_Register_Notification (2 filters)    │
                       │        │ bounded queue (512)              │
                       │        ▼                                 │
                       │ Device State Machine                     │
                       │  identity · settle · verify window       │
                       │        │                                 │
                       │        ▼                                 │
                       │ Monitoring loop (250 ms tick, synchronous)│
                       │  drain decisions → Event Pipeline        │
                       │  normalise · classify ──► Outbox (redb)  │
                       │  reload config · enforce outbox limits   │
                       │  Health Sampler ──► health.json          │
                       │  structured logs ──► rotating files      │
                       │                                          │
                       │ Transport Worker (Stage 05) ◄── Outbox   │
                       │  enroll · heartbeat · upload events      │
                       └──────────────────────────────────────────┘
```

**Threading model.** A small, fixed thread budget — the agent must be invisible on a gaming machine's resource monitor:

| Thread | Purpose | Idle cost |
| --- | --- | --- |
| SCM dispatcher | `StartServiceCtrlDispatcher` must be registered on the process's first thread; it blocks for the life of the service | Blocked in the Service Control Manager |
| Service control handler | Delivered by the SCM on its own thread; sets an atomic flag and reports `PAUSED`/`RUNNING` back | Invoked only on a control event |
| Device notification | Owns the two Configuration Manager registrations; the callback only queues | Invoked by Windows on a system thread |
| Monitoring loop | Drains notifications, decides presence, enqueues events, samples health, reloads configuration | Sleeps in 50 ms slices between 250 ms ticks |

The agent is deliberately **synchronous** (D-025): there is no Tokio runtime, no async executor and no
timer wheel in `krida-agent`. One loop owns all mutable state, so there is no lock ordering to get wrong
and a stage report can state exactly which thread does what. The cost is that the loop must never block
for long — every operation on the loop is either a bounded in-memory step or a single small file write.

Device monitoring is **event-driven**; there is no enumeration polling loop. Enumeration happens on: service start, device arrival, device removal, and explicit resync requests. A full `SetupAPI` enumeration is O(milliseconds) and runs only when something actually changed.

**Device identity.** The unit of identity is the *physical* device, not the operating system's interface node. A composite USB receiver exposing keyboard and mouse HID collections is one physical device, and neither child is reported as a directly identifiable peripheral. See §6.

**Service lifecycle.** `krida-agent.exe` with no arguments hands the process to the SCM dispatcher. `console` runs the same loop attached to a console (Ctrl+C drains and exits), `install` / `uninstall` register and remove the service, `start` / `stop` / `status` drive the registration, and `probe` prints local state read-only. A clean stop writes `clean-shutdown` and enqueues `agent_stopped`; a start that finds the marker missing logs a warning, because the previous run did not end in an orderly way. `pause` stops sampling, enumeration and health writes but keeps the process and its queue, and the SCM is told `PAUSED` so `sc query` matches reality.

**Configuration.** `%ProgramData%\KRIDA\agent.toml`, validated before use, written atomically on first
start. Presence timings, outbox limits, health interval and log level apply on the next reload
(`service.reload_secs`); `data_dir` and `logging.directory` are refused with a warning and need a
restart, because applying them live would orphan the outbox or split the log being written (D-026).
An invalid file on reload is logged and the running configuration stays in force.

**Durable outbox.** Events are written to a local `redb` database before any network attempt, then
delivered at-least-once with stable event IDs. The server deduplicates on `(pc_id, event_id)`, so retries
and crashes are safe. `redb` was chosen over SQLite in Stage 03 (D-023): the SQLite binding then pulled a crate
with an open advisory into the lockfile and into the same `links` slot `sqlx` needs. The advisory was cleared
post-1.0.0 by the `sqlx` 0.9.1 upgrade (D-079), while `redb` remains the pure-Rust, C-free store. The outbox is
size-capped (default 50 000 events / 30 days) with FIFO eviction of the oldest *low-value* telemetry
first, and a hard stop on eviction of security events — those are never silently dropped; if the cap is
reached the agent reports `outbox_overflow` in its health sample instead (D-027). `redb` keeps freed
pages, so the runtime asks the outbox to compact at startup and hourly when the file is at least 4 MiB
and `redb` reports more than twice the stored payload plus 512 KiB of fragmented or free space (D-070).
Compaction runs between transport polls, preserves queued events and returns the file towards its
layout floor after a backlog drains; a small or mostly live file is left untouched.

**Latency observation.** `Link` keeps a fixed-size histogram (about 18 KiB) of accepted event-batch
round-trip times, measured around `AgentApi::send_batch`; failed calls stay in the failure counter
instead of the distribution. The simulator merges per-agent histograms into one fleet distribution and
reports count/min/mean/p50/p95/p99/max in its summary and load result JSON; no wire frame, route or
configuration field was added (D-083).

**Health sample.** Every `health.sample_secs` the agent writes `health.json` atomically: CPU, memory,
per-disk free space, uptime, OS name and version, host name, agent version, device count, outbox depth
and overflow flag. It is the file a support engineer reads first, and the file the dashboard will show
once Stage 07 exists.

**Logs.** Daily files under `data_dir\logs` with a file-count cap, written synchronously so a crash does
not lose the last line. Every record passes through the redaction filter before it reaches the file:
`token=`, `password:`, `"authorization": "…"` and their siblings are replaced with `[redacted]` (D-028).
The level can be changed by editing the configuration, without a restart.

**Secrets at rest.** The agent credential is sealed with Windows DPAPI at machine scope (`CryptProtectData` with `CRYPTPROTECT_LOCAL_MACHINE`), stored under `%ProgramData%\KRIDA\`. The raw secret is never written to disk, logs or crash dumps.

**Least privilege.** The service runs as `NT AUTHORITY\LocalService`, and installation grants that
account modify access to `%ProgramData%\KRIDA` (inherited to the outbox, logs and health file) and
nothing else (D-029). SetupAPI enumeration of device properties and `CM_Register_Notification` need no
administrative rights, so the monitoring loop itself runs without them; only `install` and `uninstall`
require an elevated process, and they refuse to run without one. `uninstall` stops the service and waits
for the SCM to report `STOPPED` before deleting the registration: deleting a *running* service only
marks it for deletion, which would leave a live agent behind an "uninstalled" report (D-031).

**Packaging (Stage 13).** `deploy/windows/agent/KridaAgent.wxs` declares a per-machine x64 MSI built with
WiX 3.14 by `scripts/package/build-agent-msi.ps1`, which embeds the release binary and
`agent.toml.example` and writes a SHA-256 sidecar. The package installs `krida-agent.exe` under
`C:\Program Files\KRIDA Agent`, registers `KRIDAAgent` as automatic `NT AUTHORITY\LocalService` with
restart-on-failure actions, starts it, seeds `%ProgramData%\KRIDA\agent.toml` only when absent
(`NeverOverwrite`/`Permanent`) and grants the `LocalService`/`Administrators` data-directory ACL. Uninstall
removes the service and binary and deliberately preserves `agent.toml` (D-056). The package is unsigned.

**Implemented in Stage 03.** The crate contains the Windows-free half — the `platform::DeviceSource`
trait, `platform::mock::MockDeviceSource`, `inventory::assemble`, `monitor::Monitor`, `presence`, plus
`config`, `outbox`, `health`, `logging` and `service` — and `platform::windows` (SetupAPI and
Configuration Manager) and `platform::service_host` (SCM registration, control handling, the console
Ctrl+C handler and the data-directory ACL). The service lifecycle, the durable outbox, live
configuration reload, health sampling and redacted logs are verified on Windows
(`PROJECT_STATUS.md` §6). The two Configuration Manager subscriptions from Stage 02 (device instances
and device interfaces, D-022) are unchanged. Not built yet: the transport worker, enrolment, heartbeat
and event upload (Stage 05).

### 3.3 `krida-server` — the central server

**Introduced: Stages 04–06.**

```text
┌──────────────────────────── krida-server ─────────────────────────────┐
│                                                                       │
│  Tower middleware stack (outermost → innermost) — IMPLEMENTED         │
│    security headers (+ HSTS when TLS) · per-address rate limiter ·    │
│    tracing span (method + path only) · 20 s timeout ·                 │
│    declared-length body guard (413) · body limit 512 KiB · SPA        │
│  Not present, by design: CORS (same-origin SPA, D-040)               │
│                                                                       │
│  Routes — IMPLEMENTED                                                 │
│    GET  /healthz                      liveness probe (no budget)      │
│    POST /api/v1/agent/{register,heartbeat,events,credential/rotate}   │
│      register: enrolment token; others: bearer credential, per-PC     │
│    POST /api/v1/auth/{login,logout,ws-ticket}  GET /api/v1/auth/me    │
│    GET  /api/v1/{overview,pcs,pcs/{id},pcs/{id}/health}               │
│    GET  /api/v1/{alerts,alerts/{id},alert-rules,events,events/export} │
│    GET  /api/v1/{audit,audit/export,inventory,inventory/{id}}         │
│    GET  /api/v1/{inventory/export,inventory/import-template}         │
│    GET|POST|PATCH on /api/v1/inventory{,/{id}} and its transitions    │
│    GET|POST /api/v1/sessions, /sessions/{id}/{extend,end}             │
│    GET|PATCH /api/v1/settings/policy                                  │
│    /api/v1/ws                         ticketed WebSocket              │
│    every other path                   SPA shell or JSON 404           │
│                                                                       │
│  Policy: routes/catalogue.rs (declared access) enforced inside        │
│    AuthUser::from_request_parts, before any body is parsed (D-053);   │
│    handlers restate it with Role::can                                │
│  Repositories (sqlx)  ──►  PostgreSQL — IMPLEMENTED                   │
└───────────────────────────────────────────────────────────────────────┘
```

**Two source files are worth naming.** `extract.rs` holds `JsonBody`, which turns any body-decode
failure into the standard error envelope (D-014), and `ClientAddr`, which reads the peer address for
audit without refusing to work when no `ConnectInfo` extension is present — the integration tests
build a router directly and have no socket.

**Three files exist so that a rule is enforced once rather than remembered.** `routes/catalogue.rs`
declares every endpoint and the access it needs; `ratelimit.rs` owns the per-address budgets; and
`middleware`-level decisions that depend on the request (HSTS, the redacted span) live in
`routes/mod.rs` next to the router they describe. The catalogue is enforced in the authentication
extractor rather than by convention, which is what makes "authorisation is decided before the body is
read" true for routes nobody has written yet.

**Layering rule.** Handlers translate HTTP; they contain no business rules. Services own policy and transactions. Repositories own SQL. This keeps the alert engine testable without an HTTP client and keeps SQL out of handlers.

**Background workers.**

| Worker | Interval | Responsibility | Status |
| --- | --- | --- | --- |
| Maintenance sweep | 15 s | Expire sessions; flip silent PCs to offline and raise `pc_offline`; raise removals whose verification window elapsed; close repeated-removal alerts whose pattern ended; resolve offline alerts for PCs reporting again; apply the venue policy to running sessions; prune the login throttle and the request limiter; purge events and host samples past their retention window | **Implemented** |
| Live hub | event-driven | Fans domain events to subscribed dashboard sockets over a bounded broadcast channel; a lagging subscriber is told to `resync` rather than buffering without bound | **Implemented** |

The sweeper is a single task spawned at startup. It is not a scheduler: retention rides the same tick
as everything else, because a purge that runs every fifteen seconds needs no cron.

**Service hosting, configuration and PKI (Stage 13).** `crates/krida-server/src/service_host.rs` registers
`KRIDAServer` with the Service Control Manager as an automatic `NT AUTHORITY\LocalService` service whose
launch arguments are `service run`, with restart actions at 5 s, 30 s and 60 s and a 24 h reset period
(D-057). In service mode the configuration is read from the ACL-protected
`%ProgramData%\KRIDA-Server\server.env` through `Config::from_file`, which shares one validation path with
`Config::from_env`; the console entry point still reads process environment variables. `KRIDA_LOG_DIR`
enables daily rolling log files via `tracing-appender`; startup failures before logging is initialised are
appended to `logs\startup-error.log`. `pki.rs` computes the reported SHA-256 fingerprint over the CA
certificate DER and exposes `rotate_server`, reached via `krida-server rotate-server`, which signs a new
server leaf and key under the existing CA without touching the CA files. Post-1.0.0 `rotate_ca` and
`retire_ca` (`rotate-ca`/`retire-ca`) add a cross-signed overlap: a new root is issued, cross-signed by
the old CA into `venue-ca-cross.pem`, and presented with the new leaf in `server.pem` until retirement
removes old-root trust (D-078). `scripts/deploy/install-server.ps1` copies binaries and the dashboard,
creates or reuses the venue PKI, applies ACLs, writes `server.env`, creates a `LocalSubnet`-scoped
firewall rule naming the executable and registers/starts the service; `uninstall-server.ps1` reverses it
while preserving data unless `-RemoveData` is passed; `verify-ports.ps1` asserts the live socket and
firewall contract. See [DEPLOYMENT.md](DEPLOYMENT.md).

**The alert engine** (`alerts.rs`, driven by `engine.rs`) is not a separate service. There are two
entry points and one policy source:

- `alerts::on_event` is called by the ingestion handler after the batch transaction commits, once for
  each event that was actually stored, in request order — a duplicate cannot raise a second alert,
  because the event that would have justified it was never applied. Because the whole batch is already
  committed, count-based rules see every stored event in the batch; `repeated_removals` therefore raises
  at the first qualifying disconnect in request order and records it as the evidence event (D-082).
- `alerts::reconcile` is called by the sweep for the rules that need time rather than an event.
- Every severity, verification window and cooldown is read from `alert_rules` (D-035). The agent never
  sends a severity and the server never derives one from a payload.
- Each rule stores two severities (D-077): `severity` when no customer session is live on the PC and
  `session_severity` when one is. When an alert is raised the engine reads the PC's live session, picks
  the matching severity, and records that session id on the alert and in its audit metadata. Changing
  a rule or starting/ending a session never rewrites alerts that already exist.

Built-in severities outside / during a session: `peripheral_removed`, `repeated_removals`,
`unknown_device`, `pc_offline` and `peripheral_moved` are `warning` / `critical`; `tamper_suspected`
and `session_disconnected` are `critical` in both; `session_interrupted` and
`session_equipment_missing` are `warning` in both. An operator-calibrated rule keeps its value in both
contexts until each is changed separately.

| Rule | Trigger | Window / cooldown | Dedupe |
| --- | --- | --- | --- |
| `peripheral_removed` | A protected peripheral — or a hub — is absent when the sweep runs | `verification_secs` (20 s default) before raising; `cooldown_secs` 300 | `removed:{device}` |
| `repeated_removals` | ≥ 3 disconnects of one device in 10 min | Raised immediately; closed by the sweep once the count falls back below the threshold; `cooldown_secs` 600 | `repeat:{device}` |
| `unknown_device` | An unrecognised device is attached | `cooldown_secs` 0 (every distinct device is its own story) | `unknown:{pc}:{device key}` |
| `pc_offline` | No heartbeat for the configured grace period | Raised by the sweep; resolved by the sweep when the PC reports again | `pc_offline:{pc}` |
| `peripheral_moved` | A known identity key appears on a different PC within 24 h | `cooldown_secs` 3600 | `moved:{key}:{from PC}:{to PC}` |
| `tamper_suspected` | Reserved for the inventory rules of a later stage | — | — |

**Correlation.** A hub that disappears and takes its children with it raises one alert: the removal of a
child whose PC also lost a hub within ten seconds is suppressed, and the hub's own alert explains the
loss. A device that returns closes its removal alert automatically; a repeated-removal alert is closed by
the sweep only when the measured count says the pattern stopped, so the closure is evidence rather than a
guess. Alerts are never deleted — `state` moves, and `alert_transitions` keeps every move with its actor
and reason (D-037).

**The lifecycle** is `open -> acknowledged -> resolved` (reopening a resolved alert is permitted), and a
transition requires a signed-in operator holding `acknowledge_alerts` plus a reason of 3–500 characters.
The reason is stored on the transition and repeated in the audit trail. Engine transitions are recorded
as the `system` actor with the fact that justified them.

### 3.4 `web` — the owner dashboard

**Introduced: Stage 07.** React 19 + TypeScript SPA, built with Webpack 5 and SWC on Node.js (D-091), styled with Tailwind 4. Everyday controls are **Glisse 1.0.2** glass components wrapped in `web/src/components/ui` (every exported control is used: Button, Checkbox, Combobox, ContextMenu, Dialog, Glass, Input, Menu, Modal + parts, Progress, RadioGroup, ScrollArea, SearchField, SegmentedControl, Select, Sheet, Sidebar + parts, Slider, Spinner, Stepper, Switch, TabBar, Toolbar); **Liquid Glass UI** (vendored verbatim under `web/src/components/liquid-glass/`, MIT, `@ui-sdk/core` + `@ui-sdk/react` 0.1.0-beta.13) supplies its full user-facing set — WebGL2 glass (`GlassCard`, `GlassBadge`, `GlassTabs`, `GlassButton` link buttons), animated actions (`GlassActionButton` sweep, `GlassSlideToConfirm`, `GlassButtonGroup`, `GlassTabBar`), inputs and overlays (`GlassInput`, `GlassSelect`, `GlassDropdownMenu`, `GlassPopover`, `GlassMenu`, `GlassDialog`, `GlassSearch`, `GlassAccordion`, `GlassDateReel`, `GlassToaster`) and controls (`Checkbox`, `Switch`, `RangeSlider` with `GlassCounter`) — while shadcn/ui primitives (Radix UI) remain for tables, tooltips, textareas and portal-based row menus (D-093, D-094). Server state is read through TanStack Query; every response is parsed through a Zod schema in `web/src/lib/api/schemas.ts` before the UI sees it. Routing is React Router with every screen behind `React.lazy`, so a cold load downloads the shell and the screen it opens, not the others; the heavy shell search palette and Venue server popover are lazy imports too. Zod is configured `jitless: true` so parsing never probes `new Function` under the `script-src 'self'` CSP (D-068).

- Served by the Rust server from the same origin as the API. Same-origin avoids CORS entirely and lets the session cookie be `SameSite=Strict` with no cross-site exceptions. The server reads the build from `KRIDA_WEB_DIR` (default `web/dist`); an absent build is a `503`, never a blank page (D-040).
- **Administration** (`/administration`, post-1.0.0) is lazy-loaded and split by permission: operator accounts (`manage_users`) and enrolment tokens (`manage_devices`). The account menu exposes self-service password change to every signed-in operator. The UI hides unusable controls but the server enforces every endpoint.
- Marked text assets of at least 256 bytes are gzip-compressed when the client negotiates gzip, with `Vary: Accept-Encoding`; API responses, fonts, images and tiny assets remain unencoded (D-067).
- No client-side authorisation decisions. The UI hides controls it knows the user cannot use, but every request is authorised again on the server.
- Live updates via the WebSocket hub; HTTP is used for all mutations and for initial page loads. A socket message is a *hint to refetch*, never data to render (D-039).
- No fabricated data. Empty states are explicit; a component that has no backend data shows an empty state, never a plausible-looking placeholder.
- Theme is a stored choice, else `prefers-color-scheme`, else dark. Both palettes are checked for contrast by a unit test rather than by eye.
- Glass layer (D-093, D-094): Glisse is themed only through its `--lg-*` custom properties mapped to KRIDA tokens per theme; clear glass refracts a fixed decorative `GlassBackdrop` marked `data-glisse-backdrop` and hidden from assistive technology. Tailwind's `dark:` variant is bound to `[data-theme="dark"]` so Liquid Glass labels follow the stored theme. The desktop rail is Glisse `Sidebar`, the mobile drawer is a `Glass` dialog, and primary navigation below 768 px is a fixed Glisse `TabBar` with content clearance. Glisse's `SidebarInset` is the single `<main>`; the routed skip target is a plain element inside it. Table row-action menus stay on portal-based Radix `DropdownMenu` because Glisse's in-place `Menu` is clipped by horizontal table scrollers; Glisse `Menu`/`ContextMenu` are used where nothing clips them. Liquid Glass overlays (selects, dropdowns, popovers, menus, dialogs, search, date reels, toaster) use their popup/top-layer surfaces and engine-driven morph/stretch/grow motion; toasts replace the custom host with `GlassToaster` live regions, a three-card stack, swipe, page-lean and Clear all. The mobile shell clips horizontal canvas bleed (`overflow-x: clip`) so the floating glass tab bar never widens the document.
- The bundle size is a gate, not an aspiration: `pnpm bundle:check` fails the build above 680 KiB gzip JavaScript, 28 KiB CSS, or 392 KiB for the entry chunk (D-042, D-051, D-091, D-093, raised for the complete component adoption by D-094; measured 626.5 / 23.8 / 361.7 KiB).
- Toolchain pins are deliberate and recorded in D-041: TypeScript `~5.9` and ESLint 9 because the type-aware lint stack does not yet support newer majors.

---

## 4. Deployment topology

### 4.1 Single-venue deployment (target for release 1.0)

| Component | Host | Port | Protocol |
| --- | --- | --- | --- |
| KRIDA Server (API + SPA + `/healthz`) | Server PC (`KRIDAServer` service, `LocalService`) | 8443 | HTTPS/WSS (TLS 1.3) |
| PostgreSQL | Server PC | 5432 | Loopback only — never exposed to the LAN |
| KRIDA Agent (`KRIDAAgent` service, MSI-installed) | Each gaming PC | — | Outbound only; no listening socket |

**Surfaces:** the server exposes one LAN-facing port (default deployment bind `0.0.0.0:8443`); `/healthz` is
served on the same TLS listener, so there is no separate health port. PostgreSQL binds to loopback.
`verify-ports.ps1` asserts this against live sockets and Windows Firewall: TCP 8443 owned only by
`krida-server.exe`, 5432 loopback only, no agent listener, every enabled inbound allow rule covering 8443
or naming the server exe restricted to a non-Any remote scope and the installed exe, and no inbound allow
rule for 5432. Port 80 is not opened; a plaintext listener on a routable address is refused at startup.

**Name resolution.** KRIDA runs no mDNS responder. [DEPLOYMENT.md](DEPLOYMENT.md) documents three supported
access paths in order of preference: a dedicated router/DNS A record (with a static IP or DHCP reservation
for the server), a static hosts-file entry on each client, or the direct IP address. Every name and IP
clients use must be in the server certificate SANs (`KRIDA_TLS_NAMES`); named access is convenience, never
a certificate requirement (see §5.3).

**Server host layout.** Binaries and dashboard live in `C:\Program Files\KRIDA Server`; mutable state
(`server.env`, `pki\`, `logs\`) lives in `C:\ProgramData\KRIDA-Server` with ACLs restricting
`server.env` and the server key to `LocalService` read plus Administrators/SYSTEM full; `venue-ca.key` is
not readable by `LocalService` or local users. Backups and restore are shell runbooks over PostgreSQL
(`backup-database.ps1` / `restore-database.ps1`), not an in-server feature.

### 4.2 Development deployment

PostgreSQL runs in Docker, the server runs from `cargo run`, the agent runs as a console binary with a mock platform adapter, and the dashboard runs in the Node.js Webpack dev server on `http://127.0.0.1:3000`, proxying `/api` and `/healthz` to `KRIDA_DEV_SERVER` (default `https://127.0.0.1:8080`) so the browser sees one origin. Production still serves the static `web/dist` build from the Rust server; Node.js is a build and development tool, not a runtime dependency of a deployed venue.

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
  │ POST /enrollment-tokens {label, hours}                  │
  ├───────────────────►│ token = 256-bit CSPRNG              │
  │◄───────────────────┤ return token ONCE (store SHA-256)   │
  │                    │                                    │
  │  install agent with --server --token                    │
  ├────────────────────┼───────────────────────────────────►│
  │                    │◄── POST /agent/register {token,…} ─┤
  │                    │ verify hash, single-use, not expired│
  │                    │ create PC row, mint agent secret    │
  │                    ├─── {pc_id, credential} ───────────►│
  │                    │                                    │ seal with DPAPI
```

**Implemented.** The PC record is created at registration rather than beforehand: the agent knows the
machine name and OS version first-hand, and a pre-created record would only be a placeholder that the
real machine then overwrites. A token is therefore *not* bound to a PC id ahead of time — it authorises
exactly one registration, and claims its PC inside the same transaction that consumes it, so two
racing agents cannot both consume the same token.

Properties: no shared secret ships in the binary; tokens are single-use and expire after 24 hours by
default (configurable 1 h – 30 d); the credential is generated server-side from the OS CSPRNG and
returned exactly once. **Implemented over TLS as of Stage 05.** The exchange happens on a listener
terminated by the venue certificate, so the credential is not observable on the segment. An agent that
presents a valid secret for PC A can only ever write data for PC A — the PC identity is derived from the
credential lookup, never from a body field.

The agent stores the credential sealed by DPAPI in its data directory, with an ACL applied to the empty
temporary file before the secret is written and an atomic rename into place. It rotates the secret when
that file is older than `server.rotate_after_hours`, and the server also enforces
`KRIDA_CREDENTIAL_MAX_AGE_HOURS` (default 60 days): an older credential is refused on ordinary routes with
`401 credential_expired` and may only call the rotation endpoint, so the agent rotates rather than
re-enrolling. A revoked PC is told to stop rather than to retry (DECISIONS D-033, D-034, D-069).

### 5.3 TLS and certificate strategy

KRIDA runs a small local PKI so that encrypted transport does not depend on internet reachability or public DNS:

- `krida-server init` (**implemented**) generates a venue root CA (10-year validity) and a server
  certificate (2-year validity) signed by it. The printed SHA-256 fingerprint is over the CA certificate
  DER so it can be compared with the `venue-ca.pem` delivered to agents.
- `krida-server rotate-server` (**implemented, unit-tested**) signs a new server leaf and key under the
  existing CA with a new SAN list without touching the CA files or its fingerprint. Enrolled agents keep
  trusting the same CA; during a CA rollover it preserves the cross-signed CA in `server.pem`. Operators
  must regrant `LocalService` read on the new `server.key` (documented in `DEPLOYMENT.md` §6) or re-run
  the installer, which reapplies ACLs while reusing the PKI.
- `krida-server rotate-ca` and `retire-ca` (**implemented, unit-tested**, post-1.0.0, D-078) replace the
  venue CA without re-enrolling the fleet. `rotate-ca` generates a new CA with a distinct subject,
  cross-signs its certificate with the old CA (`venue-ca-cross.pem`), replaces `venue-ca.pem`/`venue-ca.key`
  with the new root/key and writes `server.pem` as the new leaf plus the cross-signed CA, so old-root and
  new-root pinned agents both validate the server. `retire-ca` validates the rollover state, rewrites
  `server.pem` leaf-only and removes the cross file, ending old-root trust. Every replacement is staged
  with rollback on failure; see [DEPLOYMENT.md](DEPLOYMENT.md) §6 for the two-step runbook.
- The root CA private key is written only to the server host. `init` creates it empty, tightens its ACL
  to Administrators, SYSTEM and owner rights, and only then writes the key, so it never exists under an
  inherited read permission. It is not passphrase-protected. The deployed `KRIDAServer` service runs as
  `LocalService`, which is granted read access to `server.pem`/`server.key` but **not** to `venue-ca.key`
  (D-032). The CA is not included in any automatic backup.
- Agents **pin the venue CA** as their only root: `Transport` is built from `server.ca_cert` with
  `tls_certs_only`, so a share-level man-in-the-middle presenting any other certificate fails the
  handshake, public CA or not.
- The listener refuses to bind a non-loopback address without TLS (`ensure_listener_is_safe`), so the
  LAN port and the certificate cannot get out of step.
- The dashboard is served with the same server certificate. The deployment guide documents installing the
  venue CA into the owner workstation's trust store so that browsers accept it; agents do not use the
  Windows trust store.
- Plain HTTP is available only on loopback.
- The venue CA publishes no CRL or OCSP responder, so Windows Schannel `curl.exe` needs `--ssl-no-revoke`
  together with `--cacert venue-ca.pem`. Agent revocation is server-side credential revocation, not
  certificate revocation. Replacing the CA uses the cross-signed `rotate-ca`/`retire-ca` overlap so the
  fleet does not need re-enrolment, only distribution of the new `venue-ca.pem` and an agent restart
  (D-078).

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

| Tier | Evidence | Example key | Confidence |
| --- | --- | --- | --- |
| `serial` | Manufacturer serial number | `serial:4F2A9C11` | High — survives port changes |
| `topology` | Physical location path from the device tree | `topology:PCIROOT(0)#PCI(1400)#USBROOT(0)#USB(6)` | Medium — survives reboot, not a port change |
| `instance` | Instance identifier with port tokens stripped | `instance:usb\vid_046d&pid_c547\5&2a1b4c3d&0&1` | Low — changes with port and session |
| `hardware` | VID/PID only | `hardware:046d:c547` | Very low — ambiguous between identical units |

The identity key always records which tier produced it, so the UI can express confidence instead of implying false precision. Two identical mice on two PCs are distinguished by their PC UUID; two identical mice on one PC are distinguished only if they expose serials.

Implemented in `krida-core`: `DeviceIdentity::resolve` (`device.rs`) picks the tier; `serial_from_instance_id` (`inventory.rs`) extracts the serial. The serial is read from the USB **instance identifier** (`USB\VID_046D&PID_C547\4F2A9C11`), because that is where Windows records the descriptor string. The same identifier also carries a port-derived segment (`5&2A1B4C3D&0&1`) that has the shape of a serial and is not one, so the extractor rejects that form, all-zero and known placeholder values, and implausibly short values: a device without a serial falls to the topology tier instead of receiving a key that changes every time it is moved.

### 6.3 Assembly: one physical device, one row

`krida-agent`'s `inventory::assemble` turns the raw enumeration into the peripheral list, and it is the only place that does:

- **Composite families.** A node is folded into its parent when it is a HID collection (`HID\…`) or carries a function interface (`&MI_`, `&COL`) **and** reports the same VID/PID as the parent. A hub's downstream device reports its own identifiers and stays a separate asset. Identity is resolved once, from the head of the family: an interface child has no serial of its own, so resolving it separately would invent a port-derived key for a device that has one.
- **Classification** runs on every node of the family and the strongest signal wins, because the parent of a composite device reports only "USB Composite Device" while the interface's hardware ID is what says `HID_DEVICE_SYSTEM_MOUSE`. Signals, strongest first: driver class, hardware/compatible identifier, description, driver service.
- **Infrastructure is not inventory.** Root hubs, host controllers, ACPI firmware devices, software-enumerated nodes (audio endpoints, print queues) and anything not reachable through an external bus (USB, Bluetooth, SD, IEEE 1394, WPD, USB printing) are dropped. A device is inventory only if it can leave the building; a root hub cannot. The drop count is reported (`examined` vs `infrastructure_count`), so a rule that starts discarding real peripherals is visible rather than silent.
- A device matching a 2.4 GHz receiver signature is classified `Receiver`, renamed, and its HID collections are suppressed rather than promoted to a phantom mouse or keyboard; the suppressed count is recorded. Hubs remain rows, and their children link to them as `parent`.

Two limits are deliberate. A USB device soldered to the board (an internal card reader, a fingerprint reader on the same internal bus) is indistinguishable from a peripheral by bus alone and is reported. A receiver whose descriptor does not carry a vendor signature is classified as an ordinary device until the owner corrects it. One gap remains: Bluetooth peripherals are recognised as external, but their identity is not yet resolved to the Bluetooth address and falls back to the instance tier (Stage 03).

### 6.4 Disconnection classification

Removal of a device is an *observation*, not a conclusion. Windows does not emit "the customer took the mouse"; it emits a stream of node changes, and the same physical event can produce several of them. The rules that turn that stream into arrivals and removals live in `krida-core/src/presence.rs` as a pure state machine with no clock of its own: every call carries the current instant, so tests drive time deterministically and the agent supplies its monotonic clock.

| Constant | Value | Why |
| --- | --- | --- |
| `ARRIVAL_SETTLE` | 2 s | A device must be seen for this long before its arrival is announced, so a composite device is not reported before its children have enumerated. |
| `REMOVAL_SETTLE` | 3 s | A device Windows *announced* leaving must stay away this long before the removal is reported. Longer than a driver restart, shorter than a person closing a session. |
| `SILENT_DISAPPEARANCE_GRACE` | 15 s | A device that stops appearing in the enumeration **without** a removal notification gets this much longer, because the agent was told nothing and a single missed enumeration must not be enough. |

Transitions: staged → present when the settle elapses; present → lingering on a removal notification or on absence from an enumeration; lingering → removed after the debounce that matches the reason (`notified` 3 s, `silent` 15 s); lingering → present when the device returns, and **nothing is announced**, because the removal it was waiting out was never announced either. A device that vanishes before it was ever announced is forgotten rather than reported, so no removal is announced for a loss that never happened. A device that returns *after* its removal was announced is a new arrival and passes through `ARRIVAL_SETTLE` like any other. When a parent is removed in the same batch, its children are suppressed: one unplugged hub is one event, not seven, while a child that leaves on its own is still reported. A clock that steps backwards is treated as zero elapsed, so an NTP correction delays an alert by one interval instead of forever.

The four questions the model asks, and where each stands:

| Question | Status |
| --- | --- |
| Did the parent disappear, or only a child interface? | **Implemented** — composite assembly and parent links in `inventory.rs` |
| Does the identity reappear before its removal is announced? | **Implemented** — `PresenceTracker` cancels the pending removal silently |
| Is a shutdown or reboot in progress? | **Not implemented** — Stage 03 (service lifecycle) |
| Is a customer on the PC, and was that customer the last actor? | **Not implemented** — needs session data (Stage 07) |

Consequently the event classifications and alert defaults below are the target model, not all of it shipped:

| Observed | Classification | Status |
| --- | --- | --- |
| Device returns within the window, same identity | Transient reset, nothing announced | **Implemented** |
| Parent hub disappears | One announcement for the hub, children suppressed | **Implemented** |
| Registered device gone, no return | Removal announced with `notified` or `silent` reason | **Implemented** as the primitive; the registered-device and severity policy that turns it into an alert is Stage 06 |
| Agent exits before flushing (shutdown) | `AgentShutdown` — closes the session instead of alerting | **Not implemented** — Stage 03 |
| Unknown USB arrives | `UnknownDeviceAttached` | **Not implemented** — needs the registered-device set (Stage 06) |

### 6.5 Monitor loop

`krida-agent/src/monitor.rs` wires source → `assemble` → `PresenceTracker` and contains no Win32:

- Each `step` drains at most `MAX_NOTIFICATIONS_PER_STEP` (128) notifications and enumerates at most once for the batch; a notification is a hint to re-read the tree, not a fact about it.
- Notifications wake the loop; a full enumeration also runs every `DEFAULT_RESYNC_INTERVAL` (60 s), so a missed callback degrades into a delayed observation instead of a permanent blind spot.
- Dropped notifications are counted by the source and carried on the snapshot, so a saturated queue is visible in telemetry rather than inferred from a missing event.
- The step reports its presence decisions, whether it enumerated, how many notifications it consumed and how many the platform dropped, and the current inventory is readable between steps.

---

## 7. Communication protocol

**Contract fixed in Stage 01; implemented in Stage 05.**

### 7.1 Conventions

- Base path `/api/v1`. Major version in the path; breaking changes require a major bump and a documented migration window.
- JSON over HTTPS. `Content-Type: application/json` is required; its absence is a distinct error code, not a parse failure.
- **Implemented (S05):** JSON over TLS, terminated with the venue certificate; a plaintext listener is refused on any non-loopback address. The agent pins the venue CA and enforces HTTPS off loopback.
- **Implemented:** the protocol version travels in the request body (`protocol_version`), not in a header. A batch with the wrong version returns `400 unsupported_protocol`. The planned header-based negotiation with `426 Upgrade Required` is **not** implemented.
- **Implemented:** errors are `application/json` with `{"code": "…", "message": "…"}`. Stable codes: `unauthorized`, `credential_expired`, `permission_denied`, `not_found`, `malformed_payload`, `missing_content_type`, `invalid_request`, `invalid_enrollment_token`, `unsupported_protocol`, `internal_error`. RFC 9457 `problem+json` was considered and **not** adopted; the custom envelope is smaller and the codes are the contract.
- **Not implemented:** `X-Request-Id` propagation. Requests are traced by `tracing` spans, but no request identifier is echoed to the client yet.
- Request size limits are the framework defaults; explicit caps are carried by Stage 11.
- Timestamps are RFC 3339 with UTC offset; the server is authoritative for time but stores agent-reported occurrence times alongside its own receive time.

### 7.2 Agent endpoints

| Method | Path | Auth | Status |
| --- | --- | --- | --- |
| POST | `/agent/register` | enrollment token | **Implemented** — exchange a single-use token for a per-agent secret |
| POST | `/agent/heartbeat` | agent secret | **Implemented** — liveness; returns server time and the next interval |
| POST | `/agent/events` | agent secret | **Implemented** — batched events, idempotent per event id |
| PUT | `/agent/inventory` | agent secret | Not implemented |
| GET | `/agent/config` | agent secret | Not implemented |
| POST | `/agent/credential/rotate` | agent secret (expired but unrevoked accepted) | **Implemented (S05)** — returns a new secret once and replaces the digest; the old secret stops working immediately; D-069 lets an expired credential rotate so it can recover |

Agent authentication: `Authorization: Bearer <secret>`. The server hashes the presented secret with
SHA-256 and resolves the PC with a single indexed lookup on `pcs.credential_hash`. A digest comparison
is constant-time by construction: the lookup is a B-tree probe, so the server cannot leak the secret
byte-by-byte through response timing. The secret itself is never stored, only its digest — the database
does not contain anything that can be replayed.

The same lookup carries `COALESCE(credential_rotated_at, enrolled_at)` and enforces the server's
credential age ceiling (`KRIDA_CREDENTIAL_MAX_AGE_HOURS`, default 1440 h). An expired but unrevoked
credential is refused on heartbeat, ingest and any other ordinary agent route with `401
credential_expired`, a distinct code the agent answers by rotating instead of deleting its credential.
`POST /agent/credential/rotate` is the one route that accepts an expired credential (proving possession
of the secret being replaced); revoked or replaced secrets are still `401 unauthorized` (D-069).

The PC identity used for writes is taken from the credential, never from the request body. A batch
containing an event for a different `pc_id` is refused with `403` before any row is written.

**Liveness is written with the batch transaction, after validation** (D-015, D-082). Extraction
authenticates but does not mutate: a malformed or foreign batch must not prove that a machine is
running, and if the database fails mid-batch the liveness update rolls back with the writes.

### 7.3 Idempotency and replay

- Event IDs are UUIDv7 generated by the agent and stable across retries.
- `POST /agent/events` deduplicates on the event's primary key: the agent mints the UUID and the server inserts it, so a replay hits a uniqueness violation that is counted as a duplicate rather than an error. A duplicate is acknowledged, not re-applied.
- **Implemented:** the whole batch is validated before the first write. A batch with one invalid event writes nothing, so there is no observable partial state (found by testing; see PROJECT_STATUS §4.4).
- **Implemented (D-082):** the batch is persisted in one database transaction. Device state is collapsed to one upsert per stable key (last snapshot wins; a connect followed by a disconnect resets the absence window), unique event IDs are inserted set-based with `ON CONFLICT (id) DO NOTHING`, and liveness is updated in the same transaction. A database failure rolls the whole batch back — events, device state and liveness — and the agent's retry stores it once because event IDs are stable. `accepted` counts events inserted by this call and `duplicates` everything already present, including repeated identifiers inside the same batch. Alerts run only after commit, for stored events in request order.
- A stale `received_at` skew beyond ±10 minutes is recorded as a metric and does not reject the event; events are evidence and rejecting them would silently lose data.

### 7.4 Dashboard endpoints and live updates

REST for reads and all mutations; WebSocket for server-push. The socket authenticates with a short-lived single-use ticket fetched over the authenticated HTTP session, so the session cookie is never exposed to the WebSocket handshake and cannot be replayed by a third-party origin (D-039).

**Implemented:** the read and lifecycle surfaces the dashboard calls. The admin router mounts `/overview` and `/audit` at the API root — there is no `/admin/` prefix on either.

| Method | Path | Notes |
| --- | --- | --- |
| GET | `/api/v1/alerts` | `state`, `severity`, `kind`, `pc_id`, `q`, `sort`, `dir`, `limit`, `offset`; paged, newest first. An unrecognised value is `400`, never ignored |
| GET | `/api/v1/alerts/{id}` | The alert, its transition chain, and the linked event with the agent's original payload |
| POST | `/api/v1/alerts/{id}/acknowledge` | `{"reason": "…"}` required; 200 / 404 / 409 |
| POST | `/api/v1/alerts/{id}/resolve` | Same contract |
| GET | `/api/v1/pcs` | `q`, `status`, `sort`, `dir`, `limit`, `offset`; paged. `sort` is an allow-list (`name`, `status`, `last_seen`, `devices`, `alerts`, `enrolled`) |
| GET | `/api/v1/pcs/{id}` | One PC with its devices, the assets assigned to it and its recent events |
| GET | `/api/v1/inventory` | `q`, `category`, `state`, `pc_id`, `attention`, `sort`, `dir`, `limit`, `offset`; the asset register, paged. The envelope also carries `export_limit` (20 000) |
| GET | `/api/v1/inventory/export` | The same filters and sort, with paging ignored; CSV (8 columns), capped at 20 000 rows, formula-guarded, `view_fleet` + `export_data`, audited as `assets.export` |
| GET | `/api/v1/inventory/import-template` | Header-only CSV template (`label,category,serial,notes,pc`), `manage_devices` |
| POST | `/api/v1/inventory/import` | Raw `text/csv` UTF-8 body (512 KiB cap, at most 1 000 data rows); all-or-nothing creation of new assets, optional PC match by name, `manage_devices`, audited as `assets.import` |
| POST | `/api/v1/inventory` | Register a peripheral; `{label, category, serial?, notes?}` |
| GET | `/api/v1/inventory/{id}` | One registered peripheral with its observation |
| PATCH | `/api/v1/inventory/{id}` | Edit label, category, serial and notes |
| POST | `/api/v1/inventory/{id}/assign` | `{pc_id}`; 409 `asset_assigned` when the unit is already on another PC, `asset_retired` when it is retired |
| POST | `/api/v1/inventory/{id}/unassign` | Back to stock |
| POST | `/api/v1/inventory/{id}/retire` | Requires the unit to be unassigned (`asset_assigned`); never deletes |
| POST | `/api/v1/inventory/{id}/restore` | Retired → in stock |
| GET | `/api/v1/alert-rules` | Every rule with both live values (`severity`, `session_severity`) and both built-in defaults |
| PATCH | `/api/v1/alert-rules/{kind}` | Owner only; validates both severity fields and the window bounds against the same `CHECK` constraints; audited with both values |
| GET | `/api/v1/events` | `pc_id`, `kind`, `q`, `since`, `until`, `cursor`, `limit`; keyset-paged, with the retention envelope |
| GET | `/api/v1/events/export` | The same filters, with paging ignored; CSV, capped at 20 000 rows, `export_data` |
| GET | `/api/v1/pcs/{id}/health` | `range` from a fixed allow-list; the series bucketed server-side, 404 for an unknown PC |
| GET | `/api/v1/overview` | The counts the landing screen shows |
| GET | `/api/v1/audit` | `action`, `actor`, `target`, `q`, `since`, `until`, `limit`, `offset`; newest first, `view_audit` |
| GET | `/api/v1/audit/export` | The same filters; CSV, capped at 20 000 rows, `export_data`, audited |
| GET | `/api/v1/sessions` | `state` (`active`/`ended`/`all`), `pc_id`, `q`, `limit`, `offset`; the board, with `active`/`average_secs` in the envelope, `view_fleet` |
| GET | `/api/v1/sessions/{id}` | One session with its desk check (`equipment[]`) and the alerts raised during it, `view_fleet` |
| POST | `/api/v1/sessions` | `{pc_id, customer, minutes}`; 409 `pc_busy` when the PC already has a live session, `manage_sessions` |
| POST | `/api/v1/sessions/{id}/extend` | `{minutes}` from a fixed allow-list; 409 `session_ended`, `manage_sessions` |
| POST | `/api/v1/sessions/{id}/end` | `{reason, note?}`; reason is `customer_left` or `operator_ended`, 409 `session_ended`, `manage_sessions` |
| GET | `/api/v1/settings/policy` | The venue's disconnection policy with the escalation threshold derived from its parts, `view_fleet` |
| PATCH | `/api/v1/settings/policy` | Owner only; `{enabled, warning_after_secs, grace_secs}`; audited as `settings.policy` with the previous values |
| GET | `/api/v1/users` | Operator accounts (owner, `manage_users`), without password hashes |
| POST | `/api/v1/users` | Create an operator; owner (`manage_users`); lower-cased unique email, password 12-256, role from the fixed set; audited `user.create` |
| POST | `/api/v1/users/{id}/deactivate` | Deactivate an operator; owner (`manage_users`); refuses self with `409 self_deactivation`; deletes all of the account's sessions; audited `user.deactivate` |
| GET | `/api/v1/enrollment-tokens` | The 200 most recent enrolment tokens with derived state (`pending`/`used`/`expired`); `manage_devices` |
| POST | `/api/v1/enrollment-tokens` | Create a single-use token; `{label, hours?}` (1-80 chars, 1-720 hours, default 24); returns the plaintext once; `manage_devices`; audited `enrollment_token.create` |
| POST | `/api/v1/auth/password` | Self-service password change; `{current_password, new_password}`; `Access::Session`; new password 12-256 and different, current password verified with Argon2id under the login throttle, hash updated and every other session deleted in one transaction, calling session kept; audited `user.password_change` with `revoked_sessions` |
| POST | `/api/v1/auth/ws-ticket` | Issues a single-use socket ticket; needs a normal session |
| GET | `/api/v1/ws?ticket=` | WebSocket upgrade; the ticket is consumed on redemption, used or not |

**Paging (S08).** The fleet, alert queue and inventory pages share one `Paging` extractor: `limit`
defaults to 50 and is capped at 200, `offset` must be non-negative, and `dir` accepts only `asc` or
`desc`. Every list answers `{<rows>: […], total, limit, offset}` so the screen can render a pager
without a second request. Nothing is silently clamped: a bad `limit`, `offset` or `dir` is a `400`, and
a `sort` code outside the allow-list is `invalid_sort`. The sort code selects a constant `ORDER BY`
fragment from a match arm — the caller's text never reaches the SQL — and every order ends with `id` so
the page boundaries are total.

The inventory list carries one filter that is policy rather than data: `attention=true` returns the rows
where the register and the fleet disagree. The predicate is written to agree with
`krida_core::asset::observe()` and the integration suite asserts the list matches the badge; `count_assets`
reuses the same join so the pager cannot disagree with the rows it is paging.

Pagination is keyset on `(occurred_at, id)`, not `OFFSET`: several events routinely share a millisecond,
and an offset would shift every page whenever a new event arrived. The cursor is opaque to the client and
is only returned when the page is full, so a client stops rather than polling for an empty page.

**Socket contract.** The ticket is 64 hex characters, lives 30 s, and is stored as a SHA-256 digest keyed by that digest; redemption deletes the entry before checking the clock, so a replay is dead even if the real client has not connected. At most 1 024 tickets may be outstanding and at most 64 sockets open, and the connection permit is released when the socket closes. Issuing over the ticket cap answers `503 live_ticket_capacity`; a handshake over the socket cap answers `503 live_at_capacity` and still consumes its ticket. The server sends `hello` on upgrade, then `alert.created`, `alert.updated` and `resync`. Message types are additive: a client must ignore an unknown `type`, and the dashboard parses the union by hand so it does rather than throwing. A subscriber that lags past the 256-message broadcast buffer receives `resync` and refetches what is on screen; the server does not replay the gap.

The pushed `alert.created` / `alert.updated` payload is an `AlertNotice` — identity, PC, state and display fields — and is deliberately not the alert row the REST API returns. The dashboard reads only the identity from it and invalidates the relevant queries, so an alert that arrives by push and one that arrives by a later fetch cannot show different values. Two shapes can drift: the browser fixture and the server test named in D-039 exist because they already did, and every pushed alert was silently dropped until it was fixed.

---

## 8. Data model

**Introduced: Stage 04 (migrations).** PostgreSQL 16, all access through `sqlx`, every table created by a tracked migration.

```text
users ──< sessions
users ──< enrollment_tokens ──> pcs (used_by_pc)
pcs ───< devices ─< device_events
pcs ───< alerts ──> devices (device_id)
alerts ──> device_events (event_id, the evidence)
alerts ──< alert_transitions (append-only lifecycle log)
assets ──> pcs (pc_id: where the register says the unit belongs)
assets ··· devices (matched on the serial number, not a foreign key)
alert_rules (one row per alert kind: the policy the engine reads)
audit_log (no foreign key required; actor_kind says who)
pcs ───< host_samples (one row per sample the agent reported, Stage 09)
pcs ───< customer_sessions ──< session_equipment ──> assets (Stage 10)
alerts ──> customer_sessions (session_id: the rental the alert happened during)
venue_settings (one row: the venue's disconnection policy)
```

Not every piece of state is a table. Live socket tickets exist only in memory, keyed by digest, for
thirty seconds: a ticket that outlived a process restart would be a credential with no owner, so losing
them on restart is the correct behaviour rather than a durability gap.

The target model in earlier drafts of this document had `venues`, `agent_credentials`,
`pc_devices`, `gaming_sessions` and `heartbeat_samples`. Those tables **do not exist**. The list below
is the schema as migrated, not the schema as planned — a distinction worth keeping, because several
design notes elsewhere in this repository still describe the intended shape.

| Table | Purpose | Key columns | Retention |
| --- | --- | --- | --- |
| `users` | Operators | `email` (unique on `lower(email)`), `password_hash` (Argon2id), `role`, `is_active` | Permanent; deactivated, never deleted |
| `sessions` | Dashboard sessions | `token_hash` (SHA-256, unique), `expires_at`, `last_seen_at` | Rows follow the user (`ON DELETE CASCADE`); expiry sweep is Stage 11 |
| `pcs` | Registered gaming PCs | `name`, `os_version`, `status`, `credential_hash` (unique), `last_seen_at`, `revoked_at`, `credential_rotated_at` | Permanent |
| `enrollment_tokens` | One-time provisioning | `token_hash` (unique), `expires_at`, `used_at`, `used_by_pc` | 30 days |
| `devices` | Peripherals seen on a PC | `(pc_id, stable_key)` unique, `tier`, `category`, `vendor_id`, `product_id`, `present`, `absent_since` | Permanent |
| `device_events` | Event log | `id` (agent-minted UUIDv7, the dedupe key), `pc_id`, `device_id`, `kind`, `occurred_at`, `received_at`, `payload` (jsonb) | Default 365 d, purged by the sweep |
| `host_samples` | Sampled CPU/memory/disk, one row per heartbeat that carried a sample (D-047) | `(pc_id, sampled_at)` primary key, `received_at`, `cpu_percent`, `memory_used_bytes`, `memory_total_bytes`, `disk_available_bytes`, `disk_total_bytes` | Default 90 d, purged by the sweep |
| `customer_sessions` | A rental: who sits at which PC, from when and until when (D-050) | `pc_id`, `customer`, `started_at`, `planned_end_at`, `ended_at`, `end_reason`, `end_note`, `warned_at`, `escalated_at` | Permanent; a session is a billing record and is never deleted |
| `session_equipment` | The desk check taken when a session started (D-050) | `(session_id, asset_id)` primary key, `label`, `state` (`verified`/`missing`/`unverified`), `checked_at` | Follows its session |
| `venue_settings` | Venue-wide policy as data; one row, enforced by `CHECK (id)` | `policy_enabled`, `policy_warning_secs`, `policy_grace_secs` (each `CHECK`-bounded), `updated_at`, `updated_by` | Permanent |
| `alerts` | Actionable findings | `kind`, `severity`, `state`, `detail`, `dedupe_key`, `event_id`, `acknowledged_by`, `resolved_by` | Permanent |
| `assets` | What the venue owns (D-043) | `label`, `category`, `serial` (unique on `lower(serial)` while not retired), `state` (`in_stock`/`assigned`/`retired`), `pc_id`, `assigned_at`, `retired_at`, `notes` | Permanent; retire is a state, not a delete |
| `alert_rules` | Alert policy as data (D-035) | `kind` (primary key), `severity`, `verification_secs`, `cooldown_secs`, `enabled`, `updated_at` | Permanent; seeded by migration `0004` |
| `alert_transitions` | Append-only lifecycle log (D-037) | `alert_id`, `from_state`, `to_state`, `actor_kind` (`user`/`system`), `actor_user_id`, `reason` (`CHECK` 3–500 characters) | Permanent |
| `audit_log` | Append-only admin trail | `actor_user_id`, `actor_kind`, `action`, `target_type`, `target_id`, `metadata` (jsonb), `ip` | Permanent |

The agent credential lives on `pcs.credential_hash` rather than in its own table, and a single
credential per PC is the supported shape. Rotation (D-034) replaces that one digest and records
`credential_rotated_at`; it does not create a second live secret, so no overlap column or table was
needed. Revocation sets `revoked_at` and replaces the digest with one whose plaintext was discarded, so
the PC keeps its row, its events and its audit trail while its old secret stops working (migration
`0003_pc_revocation.sql`).

**The register is not the device list (S08).** `devices` is what an agent *saw*, keyed by
`(pc_id, stable_key)`, and a row disappears from the working set with the machine. `assets` is what the
venue *owns*, and it outlives any one PC: a keyboard registered as `KB-04` is still `KB-04` after it is
unplugged, carried to another desk, or retired into a drawer. The two are joined by the serial number,
and only by the serial number: the register stores the normalised form the agent's `serial:` identity tier
uses, so a match is a text comparison rather than a guess about ports. An asset registered without a
serial is a catalogue entry the product can never verify, which is why the fleet screen refuses to
prefill one from a port-only device (`device_has_no_serial`).

The `state` column is the register's own lifecycle (`in_stock` → `assigned` → `retired`, and back).
*Observation* is not stored at all: `krida_core::asset::observe()` derives `in_stock`, `in_place`,
`missing`, `moved`, `plugged_in`, `retired` or `unobservable` from the register row plus whether — and
where — the fleet currently reports the serial. A stored observation would be a cached answer to a
question the devices table can already answer, and it would go stale the moment an agent reported a
change. The SQL predicate behind `attention=true` is written to agree with that function, and the
integration suite asserts the two do not drift.

### 8.1 Integrity rules

- Foreign keys everywhere, `ON DELETE RESTRICT` by default. Deleting a PC with history is a soft delete (`retired_at`); history is never cascaded away.
- `audit_log` has no `UPDATE`/`DELETE` grant for the application role. It is append-only at the database privilege level, not merely by convention.
- Timestamps are `timestamptz`. The database stores UTC; rendering to local time is a presentation concern.
- Enumerated values are stored as text with `CHECK` constraints rather than PostgreSQL enums, so adding a value is a migration that does not require a table rewrite.

### 8.2 Indexing plan

As migrated, each with the query that justifies it:

| Index | Query |
| --- | --- |
| `pcs_credential_hash_key` (unique) | Resolve a bearer credential on **every** agent request — the hottest path in the system (D-015) |
| `pcs_online_last_seen_idx` (partial, `status = 'online'`) | The offline sweep only ever looks at online rows |
| `pcs_status_idx` | Fleet summary grouped by status |
| `pcs_last_seen_idx` | "Recently seen" ordering on the dashboard |
| `sessions_token_hash_key` (unique) | Resolve a session cookie on every dashboard request |
| `sessions_expiry_idx` | Expiry sweep |
| `devices_pc_id_stable_key_key` (unique) | Upsert a device by identity key |
| `devices_pc_idx (pc_id, category)` | List a PC's peripherals by category |
| `device_events_pc_time_idx`, `device_events_time_idx` | Per-PC history and global recent-events feed |
| `device_events_cursor_idx (occurred_at DESC, id DESC)`, `device_events_pc_cursor_idx (pc_id, occurred_at DESC, id DESC)` | Keyset pagination of event history; the single-column indexes cannot serve the `id` tiebreak, so a batch sharing one timestamp would skip or repeat rows through a timestamp-only cursor |
| `devices_absent_idx` (partial, `absent_since IS NOT NULL`) | The sweep's removal candidates: only rows that are currently absent |
| `alerts_state_idx (state, created_at DESC)` | Open alert list |
| `alerts_live_dedupe_idx` (partial unique) | Makes a duplicate live alert *impossible* rather than merely unlikely |
| `alerts_device_idx (device_id, created_at DESC)` | "What has happened to this device" in the device detail and the moved-device lookup |
| `alert_transitions_alert_idx (alert_id, created_at ASC)` | The detail chain, in the order the moves happened |
| `assets_serial_live_key` (partial unique on `lower(serial)`, `state <> 'retired'`) | Registering a unit, and keeping two live rows from claiming one serial |
| `assets_pc_idx` (partial, `pc_id IS NOT NULL`) | The PC detail panel and the inventory list filtered by `pc_id` |
| `assets_state_label_idx (state, label)` | The inventory page filtered by state and ordered by label |
| `devices_stable_key_lower_idx` (partial on `lower(stable_key)`, `present`) | The per-row serial lookup behind the inventory list. Measured on the 100-PC fixture: without it Postgres sequentially scanned `devices` once per registered asset, and the page cost grew as assets × devices |
| `audit_created_idx`, `audit_actor_idx` | Audit feed and per-operator history |
| `host_samples` primary key `(pc_id, sampled_at)` | One PC's series for a window — the only range predicate the health chart issues. It also gives the insert its `ON CONFLICT` target, so no second index is added on the same columns |
| `host_samples_sampled_idx (sampled_at)` | The retention purge, which deletes by wall-clock time across every PC |
| `customer_sessions_active_pc_key` (unique on `pc_id` where `ended_at IS NULL`) | One live session per PC, enforced by the database rather than by a read-then-write in the handler. Two front-desk stations starting a session on the same machine at once is a race the constraint wins |
| `customer_sessions_started_idx (started_at DESC, id DESC)` | The board's unfiltered history and its `ended` filter, newest first; `id` totals the order so an offset page cannot repeat a row |
| `customer_sessions_pc_idx (pc_id, started_at DESC)` | "This machine's rentals" on PC detail, and the `pc_id` filter on the board |
| `alerts_session_idx` (partial, `session_id IS NOT NULL`) | The alerts raised during one session, which is a small subset of a permanent table |

Every index above exists because the application issues that query. Unreferenced indexes are removed
during the Stage 13 review.

### 8.3 History, health and retention (S09)

**Samples ride the heartbeat.** A `HeartbeatRequest` may carry an optional `health` object: CPU percent,
used/total memory and available/total disk. The field is additive and optional, so an agent built before
Stage 09 keeps reporting, and the server stores nothing for a heartbeat that omitted it. The agent
samples at 60 s while the heartbeat is 15 s (D-047), so the same sample is offered four times; the row is
keyed `(pc_id, sampled_at)` and inserted with `ON CONFLICT DO NOTHING`, which makes a duplicate a
no-op rather than an error or a second row.

**A gap is a gap.** Nothing is written for a heartbeat that did not arrive. When a range is bucketed,
buckets with no rows come back with `samples: 0` and null measurements, not zeroes, and the chart draws a
line break there. Interpolating across an outage would invent a report the machine never made — the one
claim a monitoring product cannot afford to fabricate.

**Bucketing is server-side and by range code.** The browser asks for `15m`, `1h`, `6h`, `24h`, `7d`,
`30d` or `90d`; the server maps that to a step (60 s for the first two, then 300, 900, 3600, 21 600 and
86 400 s) so a response never exceeds 168 points. The caller cannot choose a bucket size, and the
response echoes `bucket_secs` so the screen can label the axis honestly (D-047).

**Retention is configurable and enforced by the sweep.** `KRIDA_HEALTH_RETENTION_DAYS` (default 90) and
`KRIDA_EVENT_RETENTION_DAYS` (default 365) are validated to `1..=3650`; the maintenance sweep deletes
rows older than the window. Every list and series response carries the window plus `oldest_*`, so an
empty screen reads "this is older than the window" rather than "nothing happened" (D-048). The audit
trail is deliberately outside this machinery: it is evidence, it has no window, and no job deletes it.

**Exports are the filtered result, not the page.** `/events/export`, `/audit/export` and
`/inventory/export` take the same filters as their screens and ignore the cursor/offset/page parameters,
so what an operator downloads is what the filter describes. They require `export_data` (the audit trail
additionally requires `view_audit`, and the inventory export also requires `view_fleet`); taking a copy
is a separate decision from reading a screen (D-049). Rows are capped at 20 000 rather than streamed,
a shortened file ends with a same-width `# TRUNCATED` marker (D-076), and every field is RFC 4180
escaped with a leading-formula guard. The inventory export's columns are
`label,category,serial,notes,state,pc,observation,registered_at`; the list envelope reports the same
`export_limit` so the screen can warn before the operator downloads a shortened file.

**Inventory import is atomic and additive.** `POST /inventory/import` accepts only raw `text/csv`
(UTF-8, 512 KiB body cap, at most 1 000 data rows) and only the five authorable columns
`label,category,serial,notes,pc`; an export is a report, not a backup, and its derived columns are
refused by name. The RFC 4180 parser accepts a UTF-8 BOM, CRLF or LF line endings, doubled quotes and
quoted commas or line breaks, but rejects NULs, stray quotes, text after a closing quote, wrong column
counts and unknown, duplicate or missing headers. Every row is run through the same validators as
register/edit (`label`, `category`, normalised non-placeholder `serial`, bounded `notes`); duplicate
serials inside one file are refused case-insensitively. A row's `pc` cell matches an enrolled PC name
(trimmed, case-insensitive); an unknown or ambiguous name is a row error rather than a guess. All rows
are inserted in one transaction with one `assets.import` audit entry, so one bad row leaves the register
unchanged, and `fleet.changed` (`assets`) is announced only after commit. An import creates new rows and
never edits or assigns existing ones (D-081).

### 8.4 Sessions, the desk check and the disconnection policy (S10)

**A session is a record, not a lock.** `customer_sessions` says who is sitting at which PC and until when.
Nothing in the product restricts the machine: the agent has no shell, no screen capture and no input
control (AGENTS.md §3.4), so "session" means the venue's own bookkeeping plus the two conclusions the
server can honestly draw from data it already has — the machine went quiet, or the desk was short of a
unit (D-050).

**One live session per PC, enforced by a constraint.** `customer_sessions_active_pc_key` is a unique index
on `pc_id` where `ended_at IS NULL`. Two front-desk stations starting a session on the same machine at the
same instant is a race a read-then-insert loses; the second insert fails and the handler answers `409
pc_busy` naming the customer already there.

**The desk check is taken once, at the boundary.** Starting a session copies the assets the register says
belong to that PC into `session_equipment` with the state the fleet reports at that moment: `verified` (the
register expects the unit and an agent sees its serial here), `missing` (the register expects it and no
agent sees that serial anywhere) or `unverified` (the register holds the unit without a serial, so there is
nothing to match on). The third state exists because collapsing it into `missing` would page an operator
about a catalogue entry the product could never verify; collapsing it into `verified` would be a lie. Only
`missing` raises an alert (`session_equipment_missing`), and the alert names the units.

**The policy is server-side, opt-in and never acts on hardware.** `venue_settings` holds `policy_enabled`
(default false, so a venue that never opens settings sees exactly the pre-Stage-10 behaviour),
`policy_warning_secs` and `policy_grace_secs`. The decision itself is `krida_core::session::evaluate`, a
pure function of (now, policy, session, last heartbeat): silence is measured from `max(last_seen,
started_at)`, clamped at zero so a heartbeat stamped in the future cannot run time backwards, and it
returns `Warn` at the first threshold and `Escalate` at warning + grace. Each step is recorded once on the
session (`warned_at`, `escalated_at`), so a sweep that crosses both thresholds raises the warning and the
escalation in the order a person would have seen them. The policy never ends a session and never touches
the PC: ending a rental is a billing decision the operator takes, and a server that could reach into a
gaming machine is a capability this product does not have.

**The agent is told, not asked.** `HeartbeatResponse` gained an optional `session` notice (identity,
customer, planned end, and whether the session is `running`/`warned`/`escalated`) so an agent can later show
the customer their remaining time. It is additive: an older agent ignores it, and the server ends nothing
based on the answer. The notice is a read of the same row the board reads, computed by
`sessions::notice(…)`, so the two cannot disagree.

---

## 9. Failure modes and recovery

KRIDA is installed in a venue that is running a business. Downtime has a cost and silent data loss is unacceptable.

| Failure | Detection | Behaviour | Recovery |
| --- | --- | --- | --- |
| Server unreachable | Agent transport error | Agent keeps monitoring and buffering; backoff with jitter | Drains outbox in order on reconnect |
| Agent crash | SCM auto-restart; missing `clean-shutdown` marker at the next start | Service restarts; the outbox and logs are on disk, so queued events survive a `TerminateProcess` | The next start logs "no clean-shutdown marker" and re-establishes the current device set as arrivals |
| Agent killed during a write | `redb` transaction boundary | The in-flight transaction is rolled back; the last committed batch is intact | None needed; the file is re-opened on start |
| Outbox at its cap, only security events left | Capacity check on every tick | Nothing is evicted; the health sample sets `outbox_overflow` | Operator raises `outbox.max_events`; the condition clears on the next sample |
| Configuration file edited into nonsense | Reload every `service.reload_secs` | Warning logged with the parse error; the running configuration stays in force | Fix the file; the next reload applies it |
| `data_dir` or `logging.directory` changed | Reload comparison | Warning logged; the change is ignored until a restart | Restart the service |
| Data directory unwritable (ACL damaged) | First write fails | The service reports the error, records a start-up failure file and stops | Fix the ACL; `install` re-grants it |
| PC reboot | Shutdown notification | Agent flushes best-effort and marks a clean stop | New session on boot; devices re-enumerated |
| Database down | Connection pool errors | Server returns `503` with `Retry-After`; agents retry | Automatic reconnection; no data loss because ingestion is transactional |
| Server restart mid-ingest | Transaction rollback | Batch is atomic — all or nothing (D-082) | Agent retries the batch; dedupe makes it safe |
| Clock skew | Agent-reported vs received time | Both stored; skew metric surfaced | Documented NTP requirement |
| Outbox full | Size cap reached | Evict low-value telemetry; raise local condition | Operator resolves via documented procedure |
| Credential revoked | `401 unauthorized` | Agent deletes its sealed credential, logs a clear local error and re-enrols if a token remains, otherwise stops in `Rejected` | Operator re-enrols the PC |
| Credential expired (server ceiling) | `401 credential_expired` | Agent keeps the credential, pauses briefly, rotates via `/agent/credential/rotate` and continues with the new secret | Automatic rotation (D-069); no operator action unless rotation keeps failing |

---

## 10. Capacity and performance targets

Targets are **design budgets**. Rows marked *measured* have been verified; the rest remain targets. Stage 12
results, hardware and method are in [PERFORMANCE.md](PERFORMANCE.md); each row below states its latest
measurement and any caveat.

| Dimension | Target | Latest measurement |
| --- | --- | --- |
| Fleet size | 100 PCs per server without configuration changes | **measured (S12, simulated loopback):** 100 simulated PCs, each a real agent runtime, 31.5 s mixed workload, 0 failures, 0 duplicates, 0 dropped, server peak WS 21.6 MiB. A real 100-PC LAN is **Not tested** |
| Heartbeat load | 100 × every 15 s ≈ 7 req/s sustained | **measured (S12):** 100 agents heartbeat-only accepted 200 heartbeats in 45.8 s including enrolment; mixed 100-agent run sustained 100.7 req/s (S04 HTTP-only: 388 req/s) |
| Event ingestion | 100 bursts/s peak | **measured (S12):** 100 simulated agents toggling one device per second sustained 107.0 events/s for 31.5 s (3 373 events, 0 failures); (S04 HTTP-only: 2 347 events/s of 50-event batches). Post-1.0.0 §38 (D-082) replaced the per-event write loop with one set-based transaction: debug build, in-process router, loopback PostgreSQL 16, 200-event HTTP batches over 5 samples gave median 1.57 ms/event (keyboard disconnects), 2.23 ms/event (toggle) and 0.25 ms/event (storage connects), against 15.10 / 15.56 / 13.24 before. Post-1.0.0 §39 (D-083) measured accepted event-batch round trips on the release TLS loopback path: 30 s runs at 10 / 50 / 100 simulated PCs gave merged p50 19.2 / 13.3 / 14.3 ms and p95 48.6 / 39.9 / 63.5 ms with zero failures, duplicates or dropped events; a 60 s 100-agent run gave p50 11.5 ms / p95 32.3 ms / p99 151.6 ms. The 100-agent 30 s p99/max varied between repeats and remains loopback-only |
| Alert latency | p95 < 2 s observation → dashboard | **server side measured (S06):** p95 42 ms ingestion → alert row (21–42 ms across two runs), debug build, loopback. Stage 07 p95 56 ms to socket frame; the dashboard leg under Stage 12 load was not re-measured |
| Dashboard list read | p95 < 250 ms at 100 PCs | **measured (S08):** 100 PCs, 198 devices, 100 assets, debug build, loopback, 9 samples per endpoint — `/pcs` median 31 ms (p90 40 ms), `/inventory` median 42 ms (p90 52 ms, worst 53 ms), `/alerts` median 23 ms, `/overview` median 5 ms. Session lookup, JSON serialisation and the whole HTTP round trip are included. Not re-run under Stage 12 load |
| Agent idle CPU | < 0.5 % of one core, averaged over 1 h | **measured (post-1.0.0 §40, D-084):** 0.471 % of one core (0.039 % of the machine) over 3 600.3 s, release console agent, 4 devices, no server; 16.906 CPU-seconds; max 5-second sample 14.885 % at startup (4.993 % excluding it); meets the 0.5 % budget. Stage 12 measured 0.52 % over 808.5 s |
| Agent RAM | < 40 MiB working set | **measured (post-1.0.0 §40):** 17.07 MiB mean / 17.43 MiB peak working set, 8.74 MiB peak private over the one-hour idle run; §41 concurrent 2-hour idle agent: 23.76 MiB peak working set, 8.70 MiB peak private; S12: 19.23 MiB working set, 8.13 MiB private after 808.5 s idle (S03: 18.6 MiB / 7.8 MiB after 3.5 min) |
| Server RAM | < 300 MiB steady state at 100 agents | **measured (S12):** 21.6 MiB peak WS (12.2 MiB private) at 100 simulated agents, mixed load; 18.7 MiB peak WS over the 10-minute 30-agent soak; post-1.0.0 §41 2-hour 30-agent soak: 28.70 MiB peak WS (10.80 MiB private) with a small slow post-warm-up working-set drift (+0.58 MiB between halves) disclosed |
| Server CPU | < 10 % of one core at 100 agents idle | **measured (S12):** 5.7 % of one core over the 45 s heartbeat-only 100-agent run including the enrolment burst; 27.7 % of one core at 107 events/s mixed load (2.3 % of 12 logical CPUs); post-1.0.0 §41 2-hour 30-agent soak: 4.2 % of one core (0.3 % of 12 logical CPUs; 300.36 CPU-seconds) |
| Cold service start | < 2 s to first heartbeat attempt | **partially measured:** the service reaches `RUNNING` in ~0.8 s (S03); in console mode the first enrolment completes 402–422 ms after the agent logs its start, including the TLS handshake and the credential write (S05). Service-start-to-first-heartbeat is not measured |

Method, hardware and caveats: [PERFORMANCE.md](PERFORMANCE.md) and
[TESTING_STRATEGY.md §5.5](TESTING_STRATEGY.md). All Stage 12 load and recovery runs were single-host
loopback (agents on `127.0.0.1 + i`, pinned TLS, release build); they establish a floor for the product's
own cost, not a two-host venue network claim. The Stage 04 throughput measurements were loopback runs
*without* TLS. The Stage 05 transport numbers (with TLS) are in `PROJECT_STATUS.md` §7.5 and are
end-to-end call times, not a capacity figure. Post-1.0.0 §41 ran a two-hour 30-agent mixed + concurrent
idle soak on loopback: 108 146 events delivered exactly once, accepted-batch p95 42.5 ms, server peak
28.70 MiB WS, idle agent 0.476 % sample mean / 0.485 % from total CPU time and 23.76 MiB peak WS, with a
small slow post-warm-up server working-set drift disclosed; §40 remains the clean-host idle budget
reference.

---

## 11. Technology choices

| Concern | Choice | Why (summary) |
| --- | --- | --- |
| Language | Rust, stable, edition 2024 | Memory safety without GC; small static binaries; first-class Windows FFI |
| Async runtime | Tokio in the server only | De-facto standard; required by Axum and sqlx. The agent runs a synchronous loop (D-025) |
| HTTP | Axum + Tower + Hyper | Composable middleware, typed extractors, WebSocket support |
| Database | PostgreSQL 16 + sqlx | Required; strong constraints, JSONB evidence, proven operational story |
| Migrations | sqlx migrations | Versioned and tracked, verified in CI against a real database |
| Serialisation | Serde + JSON | Ubiquitous, well-audited |
| Time | `time` (`OffsetDateTime`, centralised in `krida_core::timestamp`) | Explicit RFC 3339 UTC parsing/formatting matching the existing wire format without the unmaintained `chrono` dependency (D-080) |
| IDs | UUIDv7 | Time-ordered, sortable, globally unique, generated off-box where needed |
| Password hashing | Argon2id | Memory-hard, current OWASP recommendation |
| TLS | rustls via tokio-rustls | Memory-safe TLS; no OpenSSL deployment dependency |
| Windows APIs | `windows` crate + `windows-service` | Maintained official Microsoft bindings; the service wrapper keeps the `unsafe` in one module |
| System metrics | `sysinfo` (evaluated against direct PDH/`GetSystemTimes`) | Adequate and maintained; re-validated in Stage 12 against accuracy requirements |
| Agent local store | `redb` | Pure-Rust embedded key-value store: no C dependency, no advisory, no `links` clash with sqlx (D-023) |
| Agent configuration | TOML via `toml`, validated before use | Human-editable by a venue technician, which JSON is not |
| Frontend | React 19 + TypeScript + Tailwind 4 + Glisse 1.0.2 + Liquid Glass UI + shadcn/ui (Radix UI), Webpack 5 + SWC, Jest 30 | Accessible glass controls and WebGL surfaces/effects with CSS fallbacks, portal-based table menus, Node.js build/dev toolchain without Vite, no runtime CDN dependency, static output served by the Rust server (D-091, D-093, D-094) |

Rejected and deferred options are recorded with rationale in [DECISIONS.md](DECISIONS.md).

---

## 12. Evolution path

Designed-for, not built:

- **Notifications**: a `notifiers` trait with Telegram/e-mail adapters, driven from the alert engine through an outbox so that a broken notifier cannot block ingestion. Requires the venue to opt in and supply egress.
- **Mobile companion**: the REST/WS API is already the sole contract, so a mobile client is an additional consumer. [MOBILE_ARCHITECTURE.md](MOBILE_ARCHITECTURE.md) records the design only (D-065); nothing is built, packaged or claimed in v1.0.0.
- **Multi-venue**: `venues` exists in the schema with a single row. Multi-tenant isolation would require row-level security and a review of every query — deliberately not assumed.
- **Higher fleet density**: the server is stateless apart from the database, so horizontal scaling is possible if a venue ever needs it. Not built.

---

## 13. Test and demonstration harnesses (not product code)

The Stage 14 acceptance harness lives in `scripts/e2e/` deliberately outside the Cargo workspace:

- `scripts/e2e/agent/` is a standalone crate (`krida-e2e-agent`, own workspace and lockfile) that runs
  one real `Runtime<MockDeviceSource>` per process with three serial-bearing mock peripherals and a
  loopback TCP control channel (`unplug`, `plug`, `state`, `shutdown`). It shares the real agent's
  enrolment, TLS pinning, sealed credential, outbox, heartbeat and presence pipeline; only the device
  source is scripted.
- `scripts/e2e/browser-acceptance.mjs` is a zero-dependency Node driver for installed Edge/Chrome over the
  Chrome DevTools Protocol. It signs in through the login form, holds the Alerts screen open, records
  navigation entries and WebSocket frames, and controls the dashboard through a loopback HTTP API.
- `scripts/e2e/run-acceptance.ps1` orchestrates the thirteen acceptance steps against the release server
  and a scratch PostgreSQL database, writing timestamped evidence, logs and screenshots.

Nothing in `scripts/e2e/` is compiled into a product binary, shipped in an installer, or reachable from the
server; it exists to reproduce the software path and record what was and was not proved (D-060,
[END_TO_END_ACCEPTANCE.md](END_TO_END_ACCEPTANCE.md)).
