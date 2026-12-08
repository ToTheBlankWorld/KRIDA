# KRIDA — Architecture Decision Records

Each record captures a decision that is expensive to reverse, the context that forced it, and what it costs. Records are immutable once accepted; a reversal is recorded as a new entry that supersedes the old one.

| ID | Title | Status | Stage |
| --- | --- | --- | --- |
| [D-001](#d-001-rust-for-all-systems-and-server-code) | Rust for all systems and server code | Accepted | 00 |
| [D-002](#d-002-vite-spa-instead-of-nextjs-for-the-dashboard) | Vite SPA instead of Next.js | Accepted | 00 |
| [D-003](#d-003-postgresql-with-sqlx-and-tracked-migrations) | PostgreSQL with sqlx and tracked migrations | Accepted | 00 |
| [D-004](#d-004-per-agent-bearer-credentials-over-tls-instead-of-mtls) | Per-agent bearer credentials over TLS instead of mTLS | Accepted | 00 |
| [D-005](#d-005-tls-with-a-venue-local-ca-instead-of-plain-http-on-the-lan) | TLS with a venue-local CA instead of plain HTTP | Accepted | 00 |
| [D-006](#d-006-runtime-checked-sql-with-real-database-integration-tests) | Runtime-checked SQL with real-database integration tests | Accepted | 00 |
| [D-007](#d-007-server-side-sessions-instead-of-jwt-for-the-dashboard) | Server-side sessions instead of JWT | Accepted | 00 |
| [D-008](#d-008-sqlite-outbox-in-the-agent) | SQLite outbox in the agent | Accepted | 00 |
| [D-009](#d-009-lint-baseline-clippyall-not-pedantic) | Lint baseline: `clippy::all`, not pedantic | Accepted | 00 |
| [D-010](#d-010-the-agent-never-enforces-policy-on-the-customer-machine) | The agent never enforces policy | Accepted | 00 |
| [D-011](#d-011-event-driven-device-monitoring-over-polling) | Event-driven device monitoring over polling | Accepted | 00 |
| [D-012](#d-012-single-repository-workspace-layout) | Single-repository workspace layout | Accepted | 00 |
| [D-013](#d-013-rustls-instead-of-openssl) | rustls instead of OpenSSL | Accepted | 00 |

---

## D-001: Rust for all systems and server code

**Status:** Accepted · **Stage:** 00

**Context.** KRIDA runs unattended on customers' gaming machines and holds credentials and audit evidence on a server that a venue depends on. Memory-safety defects in either component are an availability and security problem, and the agent must have a small, predictable footprint on a machine the customer is using.

**Decision.** The agent, server and CLI are written in Rust (stable, edition 2024).

**Consequences.**

- *Positive*: memory safety without a garbage collector; deterministic resource use; a single native binary per component with no runtime to install; first-class Win32 FFI through the official `windows` crate.
- *Negative*: slower iteration than a scripting language; a compile time cost that grows with workspace size; contributors need Rust fluency.

**Alternatives considered.** C# (.NET) would make Windows service integration and WPF/WinUI trivial but requires the .NET runtime on every gaming PC and encourages a heavier footprint. Go has excellent Windows support but a GC-induced latency floor and weaker FFI ergonomics for the Win32 structures the device monitor requires.

---

## D-002: Vite SPA instead of Next.js for the dashboard

**Status:** Accepted · **Stage:** 00

**Context.** The dashboard is an authenticated internal operations console reached from inside the venue LAN. Pages contain no content that benefits from being individually indexable or server-rendered for first paint.

**Decision.** Build the dashboard as a React + TypeScript single-page application with Vite, served as static assets by the Rust server from the same origin as the API.

**Consequences.**

- *Positive*: no Node.js runtime in the venue; one deployable artefact; same-origin serving removes CORS and lets the session cookie be `SameSite=Strict` without exceptions.
- *Negative*: no server-side rendering; the initial bundle is the first-paint cost. Mitigated with route-level code splitting.

**Alternatives considered.** Next.js adds a server process to deploy, patch and expose in a venue that already operates one. Its strengths (SEO, streaming SSR, edge rendering) are irrelevant to an authenticated LAN console.

---

## D-003: PostgreSQL with sqlx and tracked migrations

**Status:** Accepted · **Stage:** 00

**Context.** KRIDA stores relational state with real integrity requirements: devices belong to PCs, alerts reference events, audit records must never be orphaned.

**Decision.** PostgreSQL 16 is the only persistent store. Access is through `sqlx` with an async pool. Every schema change is a numbered migration applied by `sqlx::migrate!` at startup and in CI.

**Consequences.**

- *Positive*: strong constraints (foreign keys, check constraints), JSONB for evidential payloads, mature operational tooling, straightforward backup and PITR story.
- *Negative*: PostgreSQL must be installed and backed up by the venue; SQLite would be simpler to deploy but weaker under concurrent writers and poorer at the reporting queries the alert engine needs.

**Alternatives considered.** SQLite — rejected for server-side multi-writer concurrency and operational tooling. MariaDB — rejected for weaker JSONB and constraint ergonomics.

---

## D-004: Per-agent bearer credentials over TLS instead of mTLS

**Status:** Accepted · **Stage:** 00

**Context.** Agents must authenticate individually. Client certificates (mTLS) provide strong identity but require certificate issuance, renewal and revocation infrastructure on every agent, plus CRL/OCSP distribution that must work with no internet access.

**Decision.** Each agent is issued a 256-bit random secret at enrolment. It authenticates with `Authorization: Bearer`, transmitted only over TLS. The server stores `SHA-256(secret)` and resolves the PC identity from that credential row. Rotation and revocation are first-class operations.

**Consequences.**

- *Positive*: simple, auditable, immediately revocable; no certificate distribution to gaming PCs; rotation is a single endpoint.
- *Negative*: a stolen secret can be replayed from a different host until revoked. mTLS would additionally bind the credential to a private key. Mitigations: TLS-with-pinning prevents LAN interception, anomaly detection on source address is surfaced, and revocation is immediate.

**Reversibility.** mTLS is additive: the credential row can hold a certificate fingerprint alongside the secret. The decision is revisit-able at Stage 11 without schema redesign.

---

## D-005: TLS with a venue-local CA instead of plain HTTP on the LAN

**Status:** Accepted · **Stage:** 00

**Context.** The brief requires TLS "even on the local network where practical". A venue LAN is shared with customer devices and staff Wi-Fi; ARP spoofing and passive capture are realistic without any special access.

**Decision.** The server operates a small local PKI: `krida-server init` creates a venue root CA and issues the server certificate. Agents pin that CA (or the server SPKI hash). The dashboard is served over the same certificate, and the deployment guide documents installing the venue CA on the owner's workstation.

**Consequences.**

- *Positive*: real transport confidentiality and integrity on an untrusted LAN; no dependence on a public CA or internet access; deterministic even when DNS is absent.
- *Negative*: an operator step is required to trust the CA on the admin browser; certificates expire and must be renewed, which the guide and a startup warning address.

**Alternatives considered.** Public ACME certificates — impossible without internet and a public hostname. Self-signed leaf without a CA — pinning to a leaf makes rotation painful. Plain HTTP — rejected on principle.

---

## D-006: Runtime-checked SQL with real-database integration tests

**Status:** Accepted · **Stage:** 00

**Context.** `sqlx` offers compile-time verified queries (`query!`), which require either a live database at build time or a committed offline query cache generated by `cargo sqlx prepare`.

**Decision.** Use runtime-checked queries with explicitly typed row structs (`query_as::<_, Row>`), and verify them with integration tests that execute against a real PostgreSQL instance in CI.

**Consequences.**

- *Positive*: no build-time database or cache regeneration ritual; the CI test path exercises the same SQL the product runs, including constraint behaviour, which compile-time checking does not.
- *Negative*: a column typo surfaces at test time rather than at compile time. The CI gate that runs the integration suite is mandatory, and every query has at least one test.

**Alternatives considered.** Compile-time macros with an offline cache — rejected for the regeneration friction on every schema change and because it still verifies only against a snapshot, not against real constraint behaviour.

---

## D-007: Server-side sessions instead of JWT for the dashboard

**Status:** Accepted · **Stage:** 00

**Context.** Operators must be revocable immediately — a dismissed staff member must lose access within seconds, not at token expiry.

**Decision.** Opaque 256-bit session tokens, stored hashed in `user_sessions`, delivered in a `HttpOnly`, `Secure`, `SameSite=Strict` cookie. Sessions carry idle and absolute expiry, rotate at login, and are revocable server-side.

**Consequences.**

- *Positive*: immediate revocation; no key-management ceremony; no risk of insecure JWT validation (algorithm confusion, missing audience checks).
- *Negative*: a database read per authenticated request — measured and cached if it ever becomes material; no stateless horizontal scaling, which a single-venue deployment does not need.

**Alternatives considered.** JWT in `localStorage` — rejected: not revocable and exposed to XSS. JWT in an httpOnly cookie — still not immediately revocable without a denylist, which reintroduces the database read it was meant to avoid.

---

## D-008: SQLite outbox in the agent

**Status:** Accepted · **Stage:** 00

**Context.** The agent must buffer events durably while the server is unreachable, survive an abrupt power loss, and bound its own disk use. Events are ordered and must be delivered at least once.

**Decision.** A local SQLite database (`rusqlite`, statically bundled) in `%ProgramData%\KRIDA\outbox.db`, written transactionally before network transmission.

**Consequences.**

- *Positive*: proven crash-consistent storage; transaction and index support for ordered delivery and dedupe; static bundling means no system dependency on the gaming PC.
- *Negative*: adds roughly 1 MB to the binary; a hand-rolled append-only log would avoid the dependency but would have to reimplement atomicity, compaction and corruption recovery — work that is easy to get subtly wrong in exactly the situation that matters (power loss).

**Alternatives considered.** Append-only NDJSON with periodic compaction — rejected on crash-consistency risk. In-memory queue — rejected outright: it loses the evidence the product exists to preserve.

---

## D-009: Lint baseline: `clippy::all`, not pedantic

**Status:** Accepted · **Stage:** 00

**Context.** CI treats warnings as errors. Enabling `clippy::pedantic` globally produces a large volume of opinionated lints (`must_use_candidate`, `module_name_repetitions`, `missing_errors_doc`, numeric cast lints) whose suppression comments would outnumber the code they annotate, and which do not correlate with defect rates.

**Decision.** Enable `clippy::all` (correctness, suspicious, style, complexity, performance) as warnings, plus targeted restriction lints that represent real risk: `dbg_macro`, `todo`, `unimplemented`, `print_stdout`, `print_stderr`, `mem_forget`, `await_holding_lock`. CI escalates to `-D warnings`.

**Consequences.**

- *Positive*: a signal-dense lint gate that engineers keep green without suppression sprawl.
- *Negative*: some genuinely useful pedantic lints are not enforced globally. They are enabled per-module where the module's risk profile justifies it.

---

## D-010: The agent never enforces policy on the customer machine

**Status:** Accepted · **Stage:** 00

**Context.** The brief permits configurable warning and restriction policies for customer sessions while requiring that any restriction be transparent, configurable and authorised by the venue owner.

**Decision.** The agent observes and reports. It does not lock the PC, kill processes, block input, disable USB or hide the session from the customer. Session policy is evaluated server-side; any customer-visible warning is displayed explicitly and the default policy is none.

**Consequences.**

- *Positive*: the product cannot be repurposed as covert surveillance or unauthorised remote control; the venue's legal and reputational exposure stays low; the agent's privilege requirement stays minimal.
- *Negative*: the product cannot prevent a theft in progress, only detect and attribute it. This is the honest scope of a monitoring product.

---

## D-011: Event-driven device monitoring over polling

**Status:** Accepted | **Stage:** 00

**Context.** The agent runs on a gaming PC. Polling `SetupAPI` every few seconds would consume CPU continuously and still miss brief removal windows.

**Decision.** Use `CM_Register_Notification` for interface-class arrival and removal, with a dedicated message-pump thread. Enumeration runs only on start, on an observed change, or on an explicit resync.

**Consequences.**

- *Positive*: near-zero idle CPU; lower latency to detection; no missed transient removals.
- *Negative*: requires the message-pump thread and careful shutdown; if a notification is missed (driver-level anomaly) the state could drift, so a low-frequency reconciliation (minutes, not seconds) is retained as a safety net.

---

## D-012: Single-repository workspace layout

**Status:** Accepted · **Stage:** 00

**Context.** Three deployable components share a wire contract. Keeping them apart invites contract drift.

**Decision.** One repository with a Cargo workspace (`crates/*`) and a sibling `web/` package. The contract lives in `krida-core` and both binaries depend on it by path.

**Consequences.**

- *Positive*: a contract change and its consumers change in one atomic commit, so the build proves compatibility.
- *Negative*: one CI pipeline builds everything; mitigated by crate-scoped jobs and caching.

---

## D-013: rustls instead of OpenSSL

**Status:** Accepted · **Stage:** 00

**Context.** The server must terminate TLS in a venue that may have no OpenSSL installed, and the project should not depend on a C library whose CVEs have historically been numerous.

**Decision.** Use `rustls` (memory-safe TLS) throughout, with `webpki-roots` unused — the venue CA is the trust anchor.

**Consequences.**

- *Positive*: a pure-Rust TLS stack, no system dependency, no OpenSSL patching in venues, static linking works cleanly.
- *Negative*: some legacy client behaviours (older cipher suites, renegotiation) are unsupported — irrelevant for our own agent and modern browsers.
