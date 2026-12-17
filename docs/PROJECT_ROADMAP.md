# KRIDA — Project Roadmap

| Field | Value |
| --- | --- |
| Version | 1.0 (Stage 00 baseline) |
| Owners | KRIDA engineering |
| Related | [ARCHITECTURE.md](ARCHITECTURE.md), [SECURITY.md](SECURITY.md), [TESTING_STRATEGY.md](TESTING_STRATEGY.md), [PROJECT_STATUS.md](PROJECT_STATUS.md) |

This roadmap is the authoritative delivery plan. Each stage is a self-contained, verifiable increment. A stage is **not complete** until its functional, security, performance and regression criteria are evidenced — see [§19 Definition of Done](#19-definition-of-done).

---

## 1. Sequencing decisions

The stage list follows the project brief with two deliberate changes, both made for testability rather than convenience:

**Change 1 — the server foundation precedes the agent transport (S04 before S05).** The brief placed the secure communication protocol before the central server. A transport layer cannot be meaningfully verified without the peer that implements the other end: authentication, idempotent ingestion and revocation would all be written twice or verified by mocks that prove only that the mocks agree with each other. Building the server first lets every transport claim in S05 be demonstrated against a real, database-backed peer.

**Change 2 — the dashboard is split into foundation (S07) and feature screens (S08, S09).** A single "dashboard" stage would contain authentication, layout, realtime plumbing and six feature areas, which is too much surface to review or to regression-test as one unit.

Everything else follows the brief's ordering: foundation → shared contracts → native device engine → agent → server → transport/alerts → dashboard → health → sessions → hardening → performance → packaging → demonstration → commercial readiness.

### 1.1 Stage map

| Stage | Name | Primary component | Estimated effort | Risk |
| --- | --- | --- | --- | --- |
| 00 | Repository and Engineering Foundation | Repo | 1 session | Low |
| 01 | Shared Foundation and Domain Contracts | `krida-core` | 1–2 sessions | Low |
| 02 | Windows Device Detection Engine | `krida-agent` (platform) | 3–4 sessions | **High** |
| 03 | Windows Client Agent Service | `krida-agent` | 2–3 sessions | Medium–High |
| 04 | Central Server Foundation | `krida-server` | 2–3 sessions | Medium |
| 05 | Secure Agent Transport and Provisioning | both | 3–4 sessions | **High** |
| 06 | Alert and Event Engine | `krida-server` | 2–3 sessions | Medium |
| 07 | Owner Dashboard Foundation | `web` | 2–3 sessions | Medium |
| 08 | Fleet and Peripheral Monitoring UI | `web` | 3–4 sessions | Medium |
| 09 | PC Health, History and Audit UI | `web` | 2 sessions | Low–Medium |
| 10 | Session Management and Disconnection Policy | all | 2–3 sessions | Medium |
| 11 | Security Hardening | all | 2–3 sessions | **High** |
| 12 | Performance and Reliability | all | 2–3 sessions | Medium |
| 13 | Installer and Deployment | packaging | 2–3 sessions | Medium–High |
| 14 | End-to-End Demonstration | all | 1–2 sessions | Medium |
| 15 | Commercial Readiness | docs/release | 2 sessions | Low–Medium |

Effort is expressed in focused working sessions, not calendar time. The estimate is a planning aid and is revised after each stage.

---

## 2. Cross-cutting requirements

These apply to **every** stage and are not repeated in each section:

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` must pass.
- New public items are documented; new modules carry module-level docs.
- No `unwrap`/`expect`/`panic!` in non-test code paths that can be reached by external input.
- New external dependencies are justified in a commit message and recorded in `deny.toml` review.
- No secrets, credentials, tokens or personal data in the repository, fixtures, logs or test output.
- Every new endpoint and every new state transition has at least one negative test.
- Documentation is updated in the same commit as the behaviour it describes.

---

## 3. Stage 00 — Repository and Engineering Foundation

**Status: complete (this stage).**

### Objectives
Establish the repository, toolchain contract, lint/format baseline, CI gate and the complete architectural documentation set before a single line of product code exists.

### Features
- Git repository on `main`, HTTPS remote, conventional-commit discipline.
- Rust workspace manifest, pinned toolchain, shared lint configuration.
- Formatting (rustfmt), linting (clippy), dependency audit (cargo-audit/cargo-deny) configuration.
- CI workflow running format, lint, test and audit on Windows and Linux.
- Documentation set: architecture, security, development, testing strategy, decisions, roadmap, status.
- `AGENTS.md` engineering contract for current and future contributors.

### Architecture decisions
- Workspace layout (`crates/` + `web/`) fixed now so that later stages add directories rather than reorganise.
- Lint baseline: `clippy::all` + targeted restriction lints; `clippy::pedantic` deliberately not globally enabled (rationale in DECISIONS D-009).
- CI runs the full workspace on Windows (the product target) and the portable crates on Linux.

### Files and modules
`Cargo.toml`, `rust-toolchain.toml`, `rustfmt.toml`, `deny.toml`, `crates/krida-core/`, `.github/workflows/ci.yml`, `.gitignore`, `.gitattributes`, `.editorconfig`, `docs/*`, `AGENTS.md`, `README.md`, `LICENSE`, `SECURITY.md`.

### Dependencies
Rust stable ≥ 1.85 (edition 2024). No third-party runtime dependencies are introduced in this stage.

### Functional tests
- `cargo build --workspace` succeeds from a clean checkout.
- `cargo test --workspace` runs and passes the workspace smoke tests.
- CI workflow is syntactically valid and executes the same commands locally available.

### Security tests
- `.gitignore` coverage verified with `git status --ignored` after creating representative secret/artifact files.
- Secret-pattern scan over the full tree and the commit history.
- No credentials in any committed file.

### Performance tests
Not applicable — no runtime component exists yet. Build time is recorded as a baseline only.

### Completion criteria
- [x] Repository initialised on `main` with an HTTPS `origin`.
- [x] Workspace builds, lints clean and tests pass locally.
- [x] All six required documents plus `AGENTS.md` and `PROJECT_STATUS.md` exist and are accurate.
- [x] CI configuration committed and validated for syntax.
- [x] Stage 00 committed and pushed.

### Git commit strategy
- `chore: initialize KRIDA repository`
- `docs: establish architecture, security and roadmap baseline`
- `build: establish Rust workspace, lint policy and CI gate`

---

## 4. Stage 01 — Shared Foundation and Domain Contracts

### Objectives
Define every type that crosses a component boundary **before** any component is written, so the agent, server and dashboard are developed against a single stable contract.

### Features
- Newtype identifiers (`PcId`, `DeviceId`, `EventId`, `AlertId`, `UserId`, `SessionId`) with parse/format and validation.
- Peripheral taxonomy with explicit receiver/composite categories.
- Event taxonomy, alert taxonomy, severity ordering and display metadata.
- Wire DTOs for agent endpoints, dashboard endpoints and WebSocket messages, each with `serde` rename policy and unknown-field handling.
- Typed error catalogue with stable machine-readable codes.
- Configuration model shared by agent and server (layered defaults → file → environment).
- Structured logging initialisation helper shared by both binaries.
- Protocol version constants and compatibility negotiation.

### Architecture decisions
- One canonical wire representation per concept; no per-endpoint ad-hoc shapes.
- Enums are `#[non_exhaustive]` on the receiving side so a newer peer cannot crash an older one.
- IDs serialise as strings, never as integers.

### Files and modules
`crates/krida-core/src/{ids,device,event,alert,protocol,error,config,logging,version}.rs` plus integration tests under `crates/krida-core/tests/`.

### Dependencies
`serde`, `serde_json`, `thiserror`, `uuid`, `chrono`, `tracing`, `tracing-subscriber`, `config`.

### Functional tests
- Round-trip serialisation for every DTO.
- Forward-compatibility: a payload with unknown fields deserialises successfully.
- Identifier parsing rejects malformed and mistyped input.
- Configuration precedence: environment overrides file overrides defaults.

### Security tests
- Oversized/deeply nested JSON is rejected rather than exhausting memory.
- Serialisation never exposes internal-only fields (negative assertion on JSON keys).
- Error messages carry codes but no internal paths or SQL.

### Performance tests
- Serialise/deserialise a 1 000-event batch; record throughput as a baseline.

### Completion criteria
- [ ] All DTOs round-trip and are covered by tests.
- [ ] `cargo doc` builds without warnings.
- [ ] Contract fixtures committed for agent and server to test against.

### Git commit strategy
`feat(core): define domain model and identifier types`, `feat(core): define wire protocol contracts`, `feat(core): add shared configuration and logging`, `test(core): add contract and compatibility tests`.

---

## 5. Stage 02 — Windows Device Detection Engine

### Objectives
Build the native, event-driven device monitoring core that the entire product depends on, and prove its identity and classification logic against real hardware.

### Features
- `CM_Register_Notification` interface-class registration with a dedicated message-pump thread and clean shutdown.
- SetupAPI enumeration and property extraction: instance ID, hardware IDs, compatibility IDs, friendly name, manufacturer, bus-reported description, VID/PID, serial number.
- Parent/child resolution so HID collections map to their physical USB device.
- Identity key computation with evidence tiers (serial > topology path > normalised instance > model).
- Category classification: mouse, keyboard, headset, controller, webcam, storage, wireless receiver, composite, unknown.
- Receiver detection and child suppression.
- Event normalisation into `DeviceArrived` / `DeviceRemoved` / `DeviceChanged` with evidence.
- Device state table with an arrival settle, a removal debounce that distinguishes an announced removal from a silent disappearance, and no separate verification window (D-020).
- A clearly separated `MockDeviceSource` behind a trait for tests and CI, never presented as hardware validation.

### Architecture decisions
- Monitoring is event-driven; polling is limited to explicit resync after an event.
- Classification is evidence-producing, not a bare enum: every decision records why.
- `unsafe` is confined to `platform::windows` and each block carries a safety justification.

### Files and modules
`crates/krida-agent/src/platform/{mod,windows/*,mock/*}.rs`, `crates/krida-agent/src/device/{identity,classify,state}.rs`.

### Dependencies
`windows` (Win32_Devices_DeviceAndDriverInstallation, Win32_Devices_HumanInterfaceDevice, Win32_Foundation, Win32_System_LibraryLoader), `thiserror`, `tracing`.

### Functional tests
- Arrival and removal of a real USB mouse, keyboard, headset and USB stick are each observed exactly once.
- Replugging the same device reuses the same identity key when a serial is present.
- A composite device produces exactly one inventory entry.
- A wireless receiver is classified as a receiver and does not produce mouse/keyboard assets.
- Unplugging a hub emits one hub event and does not emit a false theft event per child.

### Security tests
- A malformed or truncated device property never causes a panic or unbounded allocation.
- The enumeration path cannot be driven by attacker-controlled strings into buffer over-reads (fuzz the property decoder).
- Running the monitor as a non-administrative account is verified to succeed.

### Performance tests
- Idle CPU over 10 minutes with no device changes.
- Event handling latency from Win32 callback to normalised event recorded on real hardware.
- Memory footprint of the state table at 64 devices.

### Completion criteria
- [x] Verified on real Windows hardware with at least four peripheral categories. (Enumerated and
      classified: mouse, keyboard, webcam, storage.)
- [ ] Receiver and composite handling demonstrated with evidence. (Composite: yes, on the reference
      machine. Receiver: no receiver was present, so only the unit tests cover it.)
- [ ] Idle CPU and RAM measured and recorded in PROJECT_STATUS. (Idle CPU over 10 minutes and the
      process working set are recorded; the state table's own footprint at 64 devices is not measured —
      PROJECT_STATUS §5.6.)
- [x] Known limitations (Bluetooth variance, vendor-specific receivers) documented.

### Git commit strategy
`feat(agent): add Windows device notification monitor`, `feat(agent): implement device identity and classification`, `feat(agent): add receiver and composite suppression`, `test(agent): add device state machine tests`.

---

## 6. Stage 03 — Windows Client Agent Service

### Objectives
Turn the monitoring engine into a service-shaped product: lifecycle, configuration, durable queue, health sampling and structured logs.

### Features
- Windows Service integration and console mode for development.
- Service control handling: start, stop, shutdown, pause/resume, with graceful drain.
- Configuration file with validation, atomic write and reload.
- Durable local outbox with bounded growth and eviction policy. *(Implemented with `redb` rather than
  SQLite — D-023.)*
- System health sampler: CPU, RAM, disk, uptime, OS identity, agent version.
- Structured rotating logs with redaction.
- Crash-safe restart behaviour and health reporting.

### Architecture decisions
- Service code is isolated from domain code so the agent can run as a console binary in tests.
- Outbox is the single source of truth for undelivered events.
- Sampler intervals are configuration, not constants.
- The agent runs one synchronous loop; there is no Tokio runtime in `krida-agent` (D-025).

### Files and modules
`crates/krida-agent/src/{service,config,outbox,health,logging}.rs`,
`crates/krida-agent/src/platform/service_host.rs`, `crates/krida-agent/agent.toml.example`,
`scripts/smoke/{service,console}-lifecycle.ps1`.

### Dependencies
`windows` (service APIs), `windows-service` (SCM registration and control dispatch), `redb` (outbox),
`sysinfo` (host sampling), `toml` (configuration), `serde_json` (health file), `tracing` +
`tracing-subscriber` + `tracing-appender` (rolling daily files; no `non_blocking` writer — D-028).
No Tokio and no SQLite (D-023, D-025).

### Functional tests
- Install, start, stop, uninstall as a real service on Windows.
- Events survive a service restart and an abrupt process kill.
- Configuration reload applies new values without dropping buffered events.
- Pause/resume reaches the SCM as `PAUSED`/`RUNNING` and the loop stops and resumes monitoring.

### Security tests
- The service binary cannot be reconfigured to point at an arbitrary file path (path validation).
- Log files do not contain secrets (grep-based assertion over generated logs).
- Outbox database permissions restrict access to the service account and administrators.
- The service account is `NT AUTHORITY\LocalService`, not `LocalSystem`.

### Performance tests
- Idle CPU/RAM over 1 hour. *(Post-1.0.0 §40 measured 0.471 % mean of one core over 3 600.3 s and 17.43 MiB peak working set; budget met. PROJECT_STATUS §40, PERFORMANCE.md §12.)*
- Outbox write throughput and database size growth rate.

### Completion criteria
- [x] Service lifecycle verified on Windows. (Install, autostart, `LocalService` account, ACL, start,
      pause/resume, stop, restart with the outbox intact, uninstall — all `PASS` under
      `scripts/smoke/service-lifecycle.ps1`.)
- [x] Durability verified across kill -9 equivalent. (`taskkill /F` during console mode: the outbox
      kept every committed event and the next start reported the missing clean-shutdown marker.)
- [x] Resource measurements recorded. (Idle 0.54 % of one core, 18.6 MiB working set, 386 events/s
      outbox writes; PROJECT_STATUS §6.6.)
- [x] Crash restart observed end to end. (After `taskkill /F` the SCM started a new process after the
      configured 5 s delay and the restarted process logged the missing clean-shutdown marker.
      PROJECT_STATUS §6.2.)

### Git commit strategy
`feat(agent): add Windows service lifecycle`, `feat(agent): implement durable event outbox`, `feat(agent): add system health sampling`, `docs(agent): document service permissions`.

---

## 7. Stage 04 — Central Server Foundation

### Objectives
Stand up the server skeleton with database migrations, configuration, authentication and the authorisation model — the substrate every later stage builds on.

### Features
- Axum application with layered middleware (request ID, tracing, limits, timeout, rate limit).
- PostgreSQL connection pool and migration runner with tracked migrations.
- Schema for venues, users, sessions, PCs, credentials, devices, events, alerts, audit.
- First-run bootstrap: create the owner account through a documented, single-use local procedure.
- Password authentication with Argon2id, lockout policy and session management.
- RBAC with a permission matrix enforced by extractors, not by handler branches.
- Audit logging for every administrative mutation.
- Health and readiness endpoints on loopback.
- Static SPA hosting with history fallback.

### Architecture decisions
- Handlers are thin; services hold policy; repositories hold SQL.
- Authorisation is an extractor requirement, so a route without a permission is a compile error at the handler signature.
- Runtime-checked SQL with integration tests against real PostgreSQL (DECISIONS D-006).

### Files and modules
`crates/krida-server/src/{main,app,config,db,migrations/,domain/,routes/,middleware/,auth,audit}.rs`.

### Dependencies
`axum`, `tower`, `tower-http`, `sqlx`, `argon2`, `rand`, `tokio`, `serde`.

### Functional tests
- Login, logout, session expiry, lockout after N failures.
- Every route rejects an unauthenticated request.
- Every route rejects a request lacking the required permission.
- Migrations apply from empty and re-apply idempotently.

### Security tests
- SQL injection attempts against every filter parameter.
- Password hashes verified to be Argon2id with a per-user salt.
- Session fixation, cookie flags and CSRF behaviour reviewed.
- Error bodies leak no stack traces or SQL.

### Performance tests
- Login latency and pool behaviour under concurrency.

### Completion criteria
- [ ] Fresh database migrates cleanly and server serves a health check.
- [ ] RBAC matrix tests pass for all four roles.
- [ ] Audit entries exist for every administrative mutation.

### Git commit strategy
`feat(server): bootstrap Axum application and configuration`, `feat(server): add PostgreSQL schema and migrations`, `feat(server): implement authentication and RBAC`, `feat(server): add audit logging`.

---

## 8. Stage 05 — Secure Agent Transport and Provisioning

### Objectives
Connect the two halves securely: venue PKI, one-time provisioning, per-agent credentials, heartbeat and idempotent event ingestion.

### Features
- Venue CA generation and server certificate issuance (`krida-server init`).
- TLS termination with pinned server identity and documented certificate rotation.
- Enrollment tokens: single-use, expiring, bound to one PC.
- Agent credential generation, hashed storage, rotation and revocation.
- Agent client with rustls, certificate pinning, exponential backoff with jitter.
- Heartbeat, event batch upload, inventory sync and config fetch.
- Server-side deduplication and atomic batch ingestion.
- Agent-side DPAPI secret sealing.

### Architecture decisions
- Bearer agent credentials over TLS rather than mTLS for 1.0 (DECISIONS D-004), with mTLS identified as an additive hardening path.
- PC identity always derived from the credential, never from the request body.
- Event IDs generated by the agent → at-least-once delivery, exactly-once effect.

### Files and modules
`crates/krida-server/src/{tls,enrollment,ingest}.rs`, `crates/krida-agent/src/transport/*`, `crates/krida-agent/src/platform/windows/dpapi.rs`.

### Dependencies
`rustls`, `tokio-rustls`, `rcgen`, `reqwest` (rustls), `windows` (DPAPI).

### Functional tests
- Provision a PC, enrol an agent, observe heartbeat and inventory.
- Kill the server, accumulate events, restart the server, confirm ordered drain with no duplicates.
- Revoke a credential and confirm the agent is rejected and reports the condition.
- Rotate credentials without losing queued events.

### Security tests
- Enrollment token replay is rejected; expired and used tokens are rejected.
- Agent A cannot write data attributed to PC B.
- Requests with an invalid, revoked or absent credential are rejected on every agent route.
- A certificate from a different CA is rejected (pinning effective).
- Event replay does not create duplicate rows.

### Performance tests
- Enrolment time, heartbeat round-trip latency on the LAN.

### Completion criteria
- [x] Full provisioning flow demonstrated end to end.
- [x] Revocation demonstrated.
- [x] Offline queue drain demonstrated with duplicate-free result.

### Verification (completed)
`scripts/smoke/agent-transport.ps1`: 47 checks, 0 failures, on the reference machine with release
binaries and a scratch database (`PROJECT_STATUS.md` §7). The implementation deviates from the file
list above in layout, not in behaviour: the PKI lives in `krida-server/src/pki.rs` with the `init`
subcommand rather than a `tls.rs`; enrolment, heartbeat, ingest and rotation are handlers in
`routes/agent.rs` over `store.rs`; the agent's transport is one `transport.rs` module and the scheduler
is `link.rs`, with credentials in `credential.rs` and `platform/dpapi.rs`.

Two items from the feature list are deliberately not in this stage: inventory sync and config fetch.
Both need a server-side model to sync against, which is Stage 07/08 work; the agent already carries
inventory in its events, so nothing is blocked by the omission.

### Git commit strategy
`feat(server): add venue PKI and TLS termination`, `feat(server): implement agent enrollment and credentials`, `feat(agent): implement authenticated transport with backoff`, `feat(server): add idempotent event ingestion`, `test(security): verify agent isolation and revocation`.

---

## 9. Stage 06 — Alert and Event Engine

**Status: complete** for everything that does not depend on a gaming-session domain or on hardware. Results
are in [PROJECT_STATUS.md §8](PROJECT_STATUS.md); the decisions are D-035 to D-038.

### Objectives
Turn raw events into correct, deduplicated, explainable alerts with a full lifecycle and audit trail.

### Features
- Event classification with evidence retention.
- Verification windows before escalation.
- Rule evaluation with configurable severity thresholds per venue.
- Deduplication and cooldown for repeated disconnections.
- Alert lifecycle: open → acknowledged → resolved, with required actor and reason.
- Correlation: hub removal suppresses child alerts; a device moving to another PC is detected as `PeripheralMoved`.
- Offline detection driven by heartbeat lapse.
- Event history queries with filters and pagination.
- Audit trail for every alert action.

### Architecture decisions
- Rules are data plus a small evaluator, not hard-coded branches, so severity is configurable.
- Alerts reference the events that caused them; the chain is always reconstructable.

### Files and modules
`crates/krida-server/src/alerts.rs` (the rule evaluator), `engine.rs` (the loop and the sweep),
`routes/alerts.rs` (queue, detail, lifecycle, rules) and `routes/events.rs` (history),
`migrations/0004_alert_engine.sql`, and `crates/krida-core/src/{alert,event}.rs` for the wire codes. The
roadmap's planned `alerts/*`, `events/*` and `liveness.rs` modules were not needed at this size: one
`alerts.rs` and one `routes/events.rs` are each under 400 lines and splitting them would add indirection,
not clarity.

### Functional tests
- Registered mouse removal in session produces a high-severity alert. — **passed post-1.0.0** (D-077,
  `PROJECT_STATUS.md` §33): the session domain arrived in Stage 10, rules carry `session_severity`, and
  `severity_follows_whether_a_customer_session_is_live_and_links_the_alert` asserts a removal during a
  live session raises `critical` and links the session. It was blocked at Stage 06 for want of a
  session domain.
- Removal outside a session produces a lower-severity alert. — **passed post-1.0.0** (D-077): the same
  engine test detaches a mouse on an idle PC and asserts `warning` with no linked session.
- Reinsertion inside the correlation window produces no alert. — **passed**: the window is server-side and
  rule-driven, verified by `a_device_that_returns_before_the_window_raises_nothing`.
- Hub removal produces one alert, not one per child. — **passed**:
  `a_hub_removal_raises_one_alert_and_suppresses_its_children`.
- Alert acknowledgement and resolution persist with actor and timestamp. — **passed**:
  `alert_lifecycle_requires_a_reason_and_records_the_actor` and
  `acknowledgement_records_actor_and_reason_and_cannot_repeat`.

### Security tests
- A client cannot escalate severity through event payload manipulation. — **passed**.
- Alert actions from a role without permission are rejected. — **passed** (viewer → 403; technician
  cannot change rules).
- Audit entries are append-only (no update/delete path exists). — **passed**.

### Performance tests
- Alert latency from ingestion to WebSocket delivery. — **not tested**: no WebSocket exists until Stage 07.
  The server-side path (ingestion → alert row) was measured instead: median 26 ms, p95 42 ms.
- Deduplication behaviour under a 200-event burst. — **passed**: 200 events stored, one alert.

### Completion criteria
- [x] Alert lifecycle verified for all alert kinds that have a producer (removal, repetition, unknown
      device, moved device, offline). `tamper_suspected` is seeded as data and has no producer yet.
- [x] Severity configurability verified — through the API, with the engine reading the rule, and with the
      agent unable to influence it.
- [ ] False-positive window behaviour verified with **real hardware**. The window is verified with real
      events from the ingestion path, but no cable was pulled and no physical unplug was part of this
      stage. The criterion stays open until it is.

### Git commit strategy
`feat(alerts): implement event classification and rules`, `feat(alerts): add verification windows and deduplication`, `feat(alerts): implement acknowledgement and resolution`, `test(alerts): cover lifecycle and suppression`.

---

## 10. Stage 07 — Owner Dashboard Foundation

**Status: complete** for the foundation and the screens that prove the wiring. Results are in
[PROJECT_STATUS.md §9](PROJECT_STATUS.md); the decisions are D-039 to D-042. Editing alert rules,
filtering and sorting the fleet, and device registration are Stage 08 scope and were not built here.

### Objectives
Establish the frontend: build system, design system, authentication screens, application shell, API client and live-update plumbing.

### Features
- Vite + React + TypeScript (strict) + Tailwind project.
- Design tokens, dark-first theme with a complete light theme.
- Component primitives built on Radix: button, input, dialog, dropdown, table, toast, badge, tabs, tooltip.
- Login, session bootstrap, logout and unauthorised handling.
- Application shell: sidebar, top bar, breadcrumb, responsive collapse.
- Typed API client **validated against the shared contract** with Zod at runtime, not a generator: the
  wire contract is small and a generated client would still need runtime validation, so both would exist.
- WebSocket client with reconnection and backoff, authenticated with a single-use ticket.
- Global loading, error and empty-state patterns.

### Architecture decisions
- SPA rather than SSR (DECISIONS D-002): no Node runtime in the venue, one deployable origin.
- Same-origin serving, eliminating CORS from production.
- Server state via a query cache; no duplicated client-side business rules.

### Files and modules
`web/src/{app,routes,components/ui,lib/api,lib/ws,styles}`; server side `crates/krida-server/src/live.rs`,
`routes/live.rs`, `routes/web.rs`.

### Dependencies
`react`, `react-dom`, `react-router`, `@tanstack/react-query`, `@radix-ui/*`, `tailwindcss`, `zod`, `sonner`, `lucide-react`.

### Functional tests
- Login redirects, session restore, logout, and expiry handling.
- Theme toggle persists across reloads.
- WebSocket reconnects after a forced disconnect and shows connection state.
- Keyboard navigation across the shell.

### Security tests
- Token storage is httpOnly cookie only; nothing sensitive in `localStorage`.
- Rendered content escapes user-controlled strings (no `dangerouslySetInnerHTML`).
- Client-side route guards are proven not to be the only authorisation (direct API calls fail).

### Performance tests
- Production bundle size budget; first contentful paint on a LAN.

### Completion criteria
- [x] `pnpm typecheck`, `pnpm lint`, `pnpm build` all clean.
- [x] Authentication flow verified against the real server.
- [x] Both themes pass a contrast check.
- [x] The live channel delivers a new alert without a reload, against a real server.
- [x] The bundle budget is a gate with measured headroom (D-042).

### Git commit strategy
`feat(web): scaffold dashboard with Vite and Tailwind`, `feat(web): add design system primitives`, `feat(web): implement authentication and app shell`, `feat(web): add typed API client and live updates`.

---

## 11. Stage 08 — Fleet and Peripheral Monitoring UI

**Status: complete (2026-12-15) with stated limitations — see `PROJECT_STATUS.md` §10.** Stage 07 built
first-pass screens for the fleet, a PC detail, the alert queue and its detail. Stage 08 added the *operating*
layer on top of them: server-driven search, filter, sort and paging, an asset register with registration,
assignment, retirement and restore, and the PC-detail panel that shows what the register believes belongs to
that PC. "Current session" stays unbuilt because the gaming-session domain does not exist (PROJECT_STATUS
§8.7).

### What landed

- Fleet, alert queue and inventory are paged, filtered and sorted **by the server**; the query is the state,
  so a view is a URL (D-044). Persisted named views were not built and are not needed for that to work.
- `assets` is a first-class table matched to the fleet by normalised serial; observation is derived, never
  stored (D-043). Registration, assignment, unassignment, retirement and restore are audited and
  conflict-checked.
- The alert queue filters by state, severity, kind, PC and free text.
- `fleet.changed` on the live channel refreshes the fleet and inventory caches after an inventory mutation.
- The inventory serial lookup earned a partial index after the 100-PC fixture measured 93 ms → 42 ms (D-046).
- A device whose identity is port-only cannot be pre-filled into the register (`device_has_no_serial`), and
  a hand-catalogued unit reads `unobservable` rather than pretending to be present.

### Objectives
Deliver the screens the venue owner actually operates: fleet overview, PC detail, inventory and alert centre.

### Features
- Fleet overview with real aggregates from the API. *(First pass landed in Stage 07.)*
- PC list with search, filter, sort and saved views.
- PC detail: vitals, devices and recent events. *(First pass landed in Stage 07; current session is blocked.)*
- Peripheral inventory with registration and assignment flows.
- Alert centre with severity, filters, acknowledgement and resolution. *(Queue, detail, acknowledge and
  resolve landed in Stage 07; severity and multi-field filters remain.)*
- Live updates without full-page refresh. *(Landed in Stage 07.)*
- Proper empty, loading, error and permission-denied states.

### Architecture decisions
- Tables are server-driven: pagination, filtering and sorting are query parameters, never client-side over a full dataset.
- Destructive actions require confirmation and are reversible where the data model allows.

### Files and modules
`web/src/routes/{overview,pcs,devices,alerts}`, shared table/filter components.

### Functional tests
- Filters narrow results, clear correctly, and are reflected in the URL.
- Acknowledgement updates the alert list and the audit trail.
- Permission-restricted controls are hidden **and** their endpoints reject.

### Security tests
- Cross-role visibility: a viewer cannot mutate through the UI or the API.
- Injected strings in names and hostnames render inert.

### Performance tests
- Table interaction latency at 100 PCs and 5 000 events.

### Completion criteria
- [x] Every module-1/3/4 screen is backed by real data with no placeholders.
- [ ] Accessibility checks on tables and dialogs — keyboard operation and semantics were reviewed by hand;
      no NVDA/TalkBack pass has run, so this is **partially met**.
- [x] Verified against a seeded 100-PC dataset (100 PCs / 198 devices / 100 assets, built through the
      product's own APIs; latency and browser results in `PROJECT_STATUS.md` §10.3 and §10.5).

### Git commit strategy
`feat(web): add fleet overview`, `feat(web): add PC detail and live vitals`, `feat(web): add peripheral inventory management`, `feat(web): add alert centre`.

---

## 12. Stage 09 — PC Health, Event History and Audit UI

**Status: complete (2026-12-15) with stated limitations — see `PROJECT_STATUS.md` §11.** The screens existed
as read paths without history: no vitals trend, no event search, no audit view outside `?limit=`, and no way
to take a filtered result out of the product.

### What landed

- CPU, memory and disk samples ride the existing heartbeat as an optional additive field; they are stored in
  `host_samples` keyed `(pc_id, sampled_at)` with `ON CONFLICT DO NOTHING`, so the agent's repeated offer of
  its latest sample is inert (D-047).
- The browser asks for one of seven range codes and never for a bucket size; the server picks the step and
  echoes `bucket_secs`, keeping a response between 2 and 23 KiB against a 129 601-sample history.
- A bucket with no samples carries `samples: 0` and null measurements, and the chart breaks the line there
  instead of interpolating — the gap rule now lives in `lib/healthChart.ts` and is unit-tested on both sides
  of the wire (D-047).
- The event log searches the PC name, the kind and the JSON payload, keeps keyset paging, and opens the
  agent's original payload in a drawer.
- The audit trail has its own screen, filters and paging, and requires `view_audit`; a technician does not
  see the nav entry and gets the permission refusal if they type the URL.
- `/events/export` and `/audit/export` return the **filtered result**, ignore paging, cap at 20 000 rows,
  require `export_data`, audit the action, and prefix formula-leading fields so the file cannot execute on
  the operator's machine (D-049).
- History retention is two validated environment windows (90 d samples, 365 d events) enforced by the
  maintenance sweep, and every affected response states the window and its oldest stored row (D-048).

### Objectives
Make history usable: telemetry trends, the full event log and the administrative audit trail.

### Features
- Historical CPU/RAM/disk charts with explicit time ranges.
- Event history with multi-dimensional filtering and detail drawer.
- Audit log view restricted by role.
- Export of filtered results.
- Retention indicators so operators understand what is still available.

### Architecture decisions
- Telemetry is bucketed server-side; the browser never receives raw samples larger than a bounded page.
- Charts are rendered from real series only; a gap is shown as a gap, not interpolated.

### Files and modules
`web/src/routes/{health,events,audit}`, `crates/krida-server/src/routes/history.rs`.

### Functional tests
- Filters compose correctly; date ranges are inclusive and timezone-correct.
- Export matches the on-screen filter.

### Security tests
- Audit visibility is restricted by role.
- Export cannot be used to enumerate other venues (single venue today, enforced anyway).

### Performance tests
- Query latency with 90 days of synthetic history.

### Completion criteria
- [x] Charts and history verified against real recorded data — 2.7 M samples seeded in the shape the
      heartbeat writes, 2 000 events; results in `PROJECT_STATUS.md` §11.3 and §11.5. Not verified against a
      physical agent's own samples (listed in §11.7).
- [x] Retention purge verified — `retention_removes_only_history_older_than_its_window` seeds rows on both sides
      of the boundary and sweeps once. Not exercised over real elapsed time.
- [x] Every screen reachable within the JavaScript budget — it passed at **198.8 of 200 KiB** here and
      Stage 10 reclaimed space before adding screens: the toast dependency was replaced with an in-repo
      notifier and the ceiling moved to 210 KiB with a measured justification (D-051). The current build
      measures 199.8 KiB.

### Git commit strategy
`feat(server): add historical telemetry queries`, `feat(web): add health trends`, `feat(web): add event history and audit views`.

---

## 13. Stage 10 — Session Management and Disconnection Policy

**Status: complete (2026-12-15) with stated limitations — see `PROJECT_STATUS.md` §12.** The venue had no
notion of a rental: alerts named machines, never the customer sitting at one.

### What landed

- A session is a record of a rental (`pc_id`, customer, planned end), and a **partial unique index** on
  `pc_id` where `ended_at IS NULL` makes a second live session on one PC impossible rather than merely
  unlikely; the loser of the race gets `409 pc_busy` naming the customer already there (D-050).
- Starting a session takes a **desk check** from the asset register and the current fleet: `verified`,
  `missing`, or `unverified` for a unit with no serial. Only `missing` alerts, and the alert names the unit.
- Ending a session records `customer_left` or `operator_ended` plus a note; every transition is audited and
  the board reports duration, active count and average length.
- The disconnection policy is a single `venue_settings` row (off by default), evaluated by a pure
  `krida_core::session::evaluate` in the maintenance sweep. Silence is measured from
  `max(last_seen, started_at)` and clamped at zero; the warning and the escalation are each recorded once,
  in that order. The policy **ends nothing and touches no PC**.
- The heartbeat returns an optional `session` notice so an agent can later show the customer their
  remaining time — additive, ignored by older agents, and never the basis of a server decision.
- Alerts can now name the session they happened during (`alerts.session_id`), and the session detail lists
  them with the desk check.
- Two Stage 09 gaps were closed while in these surfaces: the audit trail filters by date, and both export
  screens state the server's own 20 000-row cap, with the audit screen also saying when the current filter
  matches more rows than will be written.

### Objectives
Tie equipment to the customer who rented the PC, and make disconnection policy explicit and configurable.

### Features
- Start, extend and end customer sessions; PC allocation with conflict prevention.
- Per-session equipment verification at start and end.
- Disconnection during a session carries session context into the alert.
- Configurable policy: warning, grace period, escalation — all owner-authorised and transparent.
- Session history and duration reporting.

### Architecture decisions
- Policy is evaluated server-side only; the agent never decides whether to restrict.
- Any client-facing restriction must be an explicit, auditable, opt-in capability; the default is no restriction (DECISIONS D-010).

### Files and modules
`crates/krida-core/src/session.rs`, `crates/krida-server/src/sessions.rs`,
`crates/krida-server/src/routes/{sessions,settings}.rs`, `crates/krida-server/migrations/0008_customer_sessions.sql`,
`web/src/routes/{SessionsPage,SettingsPage}.tsx`, `web/src/components/sessions/*`, `web/src/lib/session.ts`.

### Functional tests
- Cannot start two sessions on one PC.
- Session end reconciles missing equipment and opens the right alerts.
- Session duration and end reason are recorded.

### Security tests
- A customer cannot end or extend their own session through any reachable interface.
- Policy changes are audited.

### Performance tests
- Session start/end latency.

### Completion criteria
- [x] Full session lifecycle verified — six HTTP integration tests and two engine tests cover start,
      conflict, extend, end, the equipment shortfall alert, the permission matrix, the policy default and
      the heartbeat notice; a browser run on the Stage 09 fixture exercised the same lifecycle through the
      UI and the audit trail showed `session.start`, `session.extend` and `session.end` against the operator.
- [x] Policy behaviour documented and demonstrated — `ARCHITECTURE.md` §8.4, `SECURITY.md` §12.2,
      `PROJECT_STATUS.md` §12, D-050; the sweep is covered by two engine tests.
- [x] The JavaScript budget was reclaimed rather than raised silently — the toast dependency was replaced
      with an in-repo notifier (D-051); the build measures 199.8 KiB against a ceiling moved to 210 KiB with
      the reason recorded.

### Git commit strategy
`feat(sessions): implement session lifecycle`, `feat(policy): add configurable disconnection policy`, `feat(web): add session management`.

---

## 14. Stage 11 — Security Hardening

### Objectives
Systematically attack the product and fix what is found.

### Features
- Completed threat model with mitigations traced to code.
- Authentication and authorisation matrix tests for every route.
- Agent impersonation, replay, and cross-PC write attempts.
- Rate limiting and resource-exhaustion testing.
- Dependency audit and licence review.
- Secret scanning in CI.
- TLS configuration review.
- Log-redaction verification.

### What was built, and what was not
- **Threat model traced to code** — `SECURITY.md` §5 gained the S11 rows (T-06, T-09, T-11, T-13, T-15,
  T-18) and §9.1 names the enforcement point. Twelve rows of §12.1 are the executed pass, each with method and
  result.
- **Authorisation matrix** — 45 routes declared once in `routes/catalogue.rs`, enforced inside
  `AuthUser::from_request_parts` before any body is parsed, driven against four roles plus anonymous by
  `tests/http.rs`, and held in step with the router by a drift scan in `tests/security.rs`. The matrix found
  two real defects (ordering after extraction, and axum's prefix-stripped `Uri`), both fixed (D-053).
- **Rate limiting and resource exhaustion** — a per-address token bucket with login/agent/API budgets
  (10/300/600 per minute), `429` + `Retry-After`, and a 512 KiB body cap refused `413` before the body is
  read (D-052). What an in-process limiter cannot do is stated in `SECURITY.md` §15, not implied away.
- **Secret scanning** — runs as `cargo test` (`tests/security.rs`): credential-shaped strings in every tracked
  file and credential fields in tracing calls. It scans the working tree, not the commit, and only runs when
  someone runs the suite, because **CI is still blocked** (the push token lacks `workflow` scope).
- **Dependency audit and licence review** — `cargo audit` re-run and re-triaged rather than waived: three
  entries, all reachability-verified (`SECURITY.md` §12.1, §15). No licence-checking tool has run; the tree is
  MIT / Apache-2.0 / BSD / ISC throughout, read rather than mechanically checked.
- **TLS review** — the HSTS decision is implemented and unit-tested; no TLS listener was started in this
  stage, so certificate verification against a wrong CA, an expired certificate or a hostname mismatch is
  recorded as **Not tested**.
- **Log-redaction verification** — the request span records method and path only (`redacted_path`), so a
  WebSocket ticket cannot reach a log line, and a scan fails on a tracing call whose fields mention a
  credential. A live log from the probe run was read, not merely asserted.
- **Agent impersonation and replay** — covered by Stage 05's tests (missing, malformed, revoked, cross-PC
  credentials; event-batch replay) and not re-driven end to end here, so this part is **Partially
  implemented** in this stage.

### Completion criteria
- [x] Every finding is fixed or recorded as an accepted risk with justification — four defects were found and
      fixed (§13.6), and the residual risks (in-process limiter, per-email throttle, session-row growth,
      dependency advisories) are in `SECURITY.md` §15 with a revisit stage each.
- [ ] Security test suite runs in CI — **blocked**: no workflow can be pushed with the current token, so the
      suite runs locally and from `cargo test`. This criterion is not met and is not marked as met.
- [x] Dependency audit is clean or explicitly triaged — three entries, each shown absent from the built graph
      or without a fixed release, with the exit recorded (a `sqlx` major upgrade and, for `chrono`, a migration
      that needs its own decision).

### Git commit strategy
`test(security): add authorisation matrix`, `feat(security): rate limit and cap request bodies per address`,
`fix(security): authorise before parsing the body`, `docs(security): publish the Stage 11 threat trace`.

---

## 15. Stage 12 — Performance and Reliability

### Objectives
Prove the system meets its budgets at 100 agents and survives failure.

### Features
- Multi-agent simulator (a real agent binary driven by a mock device source).
- Load test at 10/30/50/100 agents.
- Connection-recovery, server-restart and database-restart drills.
- Long-running stability soak.
- Resource measurements recorded with hardware and method.

### Completion criteria
- [x] Budgets in ARCHITECTURE §10 are met or the deviation is documented with a remediation plan.
- [x] Recovery drills pass without data loss.

Evidence: [PERFORMANCE.md](PERFORMANCE.md), `PROJECT_STATUS.md` §14. Deviations recorded at Stage 12:
the one-hour idle CPU window was still open (shorter Stage 12 window stated; post-1.0.0 §40 later measured
0.471 % over 3 600.3 s and met the budget); all load on single-host loopback; outbox high-water budget
documented without compaction. Post-1.0.0 §41 later ran a two-hour mixed + concurrent idle soak
(108 146 events, zero loss, server peak 28.70 MiB, idle-agent peak 23.76 MiB) and disclosed a small slow
post-warm-up server working-set drift; month-long stability remains open.

### Git commit strategy
`perf(server): …`, `test(soak): add stability harness`, `docs(performance): publish measured results`.

---

## 16. Stage 13 — Installer and Deployment

### Objectives
Make installation something a venue technician can complete reliably.

### Features
- Windows agent installer (MSI or WiX) with service registration, configuration and uninstall.
- Server deployment guide with PostgreSQL setup, service host and firewall rules.
- Backup, restore and upgrade procedures.
- LAN naming and certificate guidance.

### Completion criteria
- [x] Clean-machine install and uninstall verified on Windows.
- [x] Backup and restore verified.
- [x] Ports documented and verified with a firewall enumeration.

Evidence: [DEPLOYMENT.md](DEPLOYMENT.md), `PROJECT_STATUS.md` §15. The agent MSI was built warning-free with
WiX 3.14, installed and uninstalled silently on the reference Windows host as a clean machine; the server
install/uninstall verification ran elevated with `verify-ports.ps1` enumerating sockets and firewall rules;
backup and restore ran against fresh PostgreSQL databases with SHA-256, archive magic, schema and row-level
checks. `cargo deny check` now passes. Limitations are recorded in `PROJECT_STATUS.md` §15.8 (unsigned MSI,
WiX not vendored, native `pg_dump` path not exercised, no real venue LAN).

### Git commit strategy
`feat(packaging): add Windows agent installer`, `docs(deploy): add installation and LAN guide`.

---

## 17. Stage 14 — End-to-End Demonstration

### Objectives
Execute and record the five-PC acceptance scenario from the product brief, exactly as specified, with real hardware and real agents.

### Acceptance scenario
1. Start the central server.
2. Register five PCs.
3. Connect five agents.
4. Register mouse, keyboard and headset for each PC.
5. Disconnect the mouse from PC 03.
6. Verify the event reaches the server.
7. Verify the dashboard alert appears in real time.
8. Acknowledge the alert.
9. Confirm it appears in history.
10. Reconnect the mouse; verify state recovery.
11. Stop an agent; verify offline detection.
12. Restart the server; verify recovery.
13. Stop the server, generate events, restart; verify queued delivery.

### Completion criteria
- [x] Every step executed and captured with timestamps and artefact evidence.
- [x] Any deviation documented rather than papered over.

*Executed 2026-12-15 on one Windows host with five real agent runtimes and scripted mock peripherals over
TLS loopback (D-060); per-step timestamps, checks and screenshots are published in
[END_TO_END_ACCEPTANCE.md](END_TO_END_ACCEPTANCE.md) and `PROJECT_STATUS.md` §16. The physical five-PC
venue and physical USB unplug remain listed as not tested.*

### Git commit strategy
`docs(demo): publish end-to-end acceptance evidence`, `test(e2e): add reproducible acceptance harness`.

---

## 18. Stage 15 — Commercial Readiness

### Objectives
Package, document and version the product so it can be deployed and supported.

### Features
- Administrator guide, installation guide, troubleshooting guide.
- Versioning policy and upgrade/compatibility strategy.
- Release artefacts and checksums.
- Demo environment definition.
- Known limitations and support expectations.
- Documented future mobile architecture (design only — **no application is built or claimed**).

### Completion criteria
- [x] Documentation reviewed against a real deployment.
- [x] Tagged release with artefacts and checksums.

*Executed 2026-12-15 with release-bundle artefacts and checksums built from a clean committed tree
(`v1.0.0` tag). The documentation review ran against a fresh unprivileged release-bundle deployment on
Windows 11 x64 (extracted verified bundle, scratch PostgreSQL database, fresh venue PKI, release server over
loopback TLS, bootstrap owner, real agent enrolment, dashboard/API checks and Docker-transport
backup/restore); elevated service/MSI and native PostgreSQL re-review were **Blocked** and remain grounded in
Stage 13 evidence. Full results, limitations and release notes are in `PROJECT_STATUS.md` §17,
`docs/releases/v1.0.0.md` and `RELEASES.md` (D-061 to D-065).*

### Git commit strategy
`docs(release): add administrator and installation guides`, `chore(release): tag v1.0.0`.

### Post-1.0.0 dashboard UI refresh (not a new stage)

*Executed 2026-12-16.* A presentation-only refresh of the web dashboard (dark default and complete
light theme, self-hosted Manrope/JetBrains Mono variable fonts, refined shell/login/overview and shared
primitives), plus accessibility fixes: single `<main>` on login, account-menu accessible name,
controlled-dialog focus return, modal mobile drawer with focus trap and focus return, and
CSP-compatible same-origin font assets (`assetsInlineLimit: 0`). Verified with the full Rust and web
quality gates, 14 web test files / 124 tests, 17 axe-core browser runs with 0 violations and 18
keyboard/focus checks; `README.md` now carries a 23-image WebP gallery under `docs/screenshots/`.
Rationale, trade-offs and limitations are in D-066 and `PROJECT_STATUS.md` §22. No Stage 16 scope was
started and no API, authorisation or data-model change was made.

---

## 19. Definition of Done

A stage may be reported complete only when **all** of the following hold. Anything not satisfied is reported as failed, blocked or not tested.

1. Every objective in the stage is implemented, including error and empty paths.
2. Functional tests exist for normal, invalid, boundary, failure and recovery cases, and pass.
3. Security tests for the stage are executed and their results recorded.
4. Performance measurement is either executed and recorded, or explicitly marked not applicable with a reason.
5. The complete regression suite passes.
6. Formatting, linting, tests and dependency audit are clean.
7. Documentation is updated in the same commit.
8. The commit is reviewed for secrets, artefacts and temporary files.
9. The commit is pushed and local/remote are verified synchronised.
10. A stage completion report is produced with a clear passed/failed/blocked/not-tested breakdown.

---

## 20. Risk register

| Risk | Impact | Likelihood | Mitigation | Stage |
| --- | --- | --- | --- | --- |
| HID identity is ambiguous for composite and wireless devices | False attribution, alert fatigue | High | Evidence tiers, receiver suppression, owner override | 02 |
| Windows device notification behaves differently by OS build | Missed events | Medium | Test on the oldest supported build; resync fallback | 02, 03 |
| Agent service requires more privilege than expected | Security posture | Medium | Verify under `LocalService`; document any right required | 03 |
| TLS certificate provisioning is operationally difficult | Deployments fall back to plain HTTP | Medium | One-command CA bootstrap; guide with three access paths | 05, 13 |
| Event storms on hub removal or shutdown | Alert spam | Medium | Correlation and suppression rules | 06 |
| Database growth from telemetry | Disk exhaustion | Medium | Retention policy and purge worker | 04, 09 |
| Frontend scope creep | Late delivery | Medium | Server-driven tables; no client business rules | 07–09 |
| Hardware unavailable for a stage | Unverified claims | Medium | Mock adapter clearly separated; stage reported as partially verified | any |
| Windows-specific code drifting from Linux CI | Broken release | Low | Windows runner in CI | ongoing |

---

## 21. Change control

The roadmap is a living document. Changes require:

1. A recorded rationale in [DECISIONS.md](DECISIONS.md).
2. An update to this file and to [PROJECT_STATUS.md](PROJECT_STATUS.md).
3. A note in the commit message identifying the re-plan.

Stages are not merged or skipped to save time. If a stage is deferred, it is marked `Deferred` with a reason, not deleted.
