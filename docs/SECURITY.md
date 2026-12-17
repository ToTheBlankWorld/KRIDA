# KRIDA — Security Architecture

| Field | Value |
| --- | --- |
| Status | Baseline established at Stage 00. Controls are implemented by the stages named in §6.3. |
| Classification | Internal — engineering and customer-facing security material |
| Related | [ARCHITECTURE.md](ARCHITECTURE.md), [DECISIONS.md](DECISIONS.md), [PROJECT_ROADMAP.md](PROJECT_ROADMAP.md) |

---

## 1. Security principles

KRIDA is infrastructure software installed inside a business that employs staff, serves the public, and physically holds valuable equipment. Compromise has three distinct consequences: a customer's machine could be abused, the venue's operational data could be lost, or the theft-detection function itself could be defeated. All three are treated as real.

1. **Deny by default.** A route without an explicit authorisation requirement must not exist. A port not required must not be opened.
2. **The client is not trusted.** Every authorisation decision is made server-side. Hiding a button is a usability affordance, never a control.
3. **Identity is established, never asserted.** An agent's identity comes from its credential; a user's identity comes from a server-side session. Neither is accepted from a request body.
4. **Least privilege, everywhere.** Database roles, service accounts and user roles each get the minimum required.
5. **Secrets never live in artefacts.** No shared secret ships in a binary; no credential is committed; no secret is logged.
6. **Fail safe, not open.** Missing configuration, unknown protocol versions or malformed evidence must reject or quarantine, never silently permit.
7. **Evidence over conjecture.** Security decisions record why they were made, so an operator can audit them and a reviewer can challenge them.
8. **Security is verifiable.** A control without a test is a claim, not a control.

---

## 2. Assets and impact

| Asset | Confidentiality | Integrity | Availability | Impact of failure |
| --- | --- | --- | --- | --- |
| Agent credential | High | High | Medium | Impersonate a PC; fabricate absence of theft events |
| User credentials and sessions | High | High | High | Full venue control |
| Device identity and assignment | Medium | High | Medium | Misattribute assets; defeat theft detection |
| Event and alert history | Medium | High | Medium | Undetectable equipment loss; loss of evidence |
| Audit trail | Medium | High | Medium | Administrative abuse becomes invisible |
| Venue configuration/policy | Low | High | High | Severity manipulation, alert suppression |
| Customer session data | Medium | Medium | Medium | Privacy exposure of who used which PC |
| Server and agent binaries | Medium | High | High | Supply-chain compromise |

**Privacy note.** KRIDA deliberately does not collect customer personal data. Session records are operational (which PC, from when to when). The system does not capture keystrokes, screen contents, browsing activity, clipboard data or device file contents. This restraint is a design commitment: it reduces both the legal exposure of the venue and the attractiveness of KRIDA as an attack target.

---

## 3. Actors and capabilities

| Actor | Access | Realistic capability |
| --- | --- | --- |
| Venue customer | Physical access to one gaming PC and its peripherals | Unplug devices, plug in own USB devices, attempt software tampering if not locked down, observe the screen |
| Malicious or careless staff | Authenticated dashboard access at some role | Abuse granted permissions, share credentials, tamper with inventory |
| Network intruder on the venue LAN | Network adjacency (shared Wi-Fi, compromised PC) | ARP spoof, traffic capture, port scanning, attempt agent impersonation |
| Compromised gaming PC | Any code on one agent host | Read the DPAPI-protected secret if running as SYSTEM/LocalService-ish privilege; forge events for its own PC |
| Malicious insider with server access | OS access to the server host | Full compromise — outside the application threat model, mitigated by host hardening |
| Unauthenticated internet attacker | None — no internet exposure by design | Relevant only if the venue misconfigures port forwarding, which is documented against |

### 3.1 Deliberate exclusion verdicts

KRIDA cannot defend against an attacker with administrative access to the gaming PC: at that privilege level, any user-mode agent can be stopped or its local data read. This is an accepted limitation of all user-mode endpoint agents, and it is documented honestly rather than obscured. The product's value is that tampering with the agent is itself visible (a stopped agent becomes an immediate `agent_unresponsive` alert), so a physical theft still leaves a signal even if the software is disabled at the moment of removal.

---

## 4. Trust boundaries and attack surface

```text
  boundary A: customer → PC        boundary B: agent → server
  ┌───────────────┐                ┌──────────────────────────┐
  │ Customer      │                │ Agent (per PC)           │
  │ physical      │                │  credential · DPAPI      │
  └───────┬───────┘                └────────┬─────────────────┘
          │ A                               │ B  HTTPS/TLS
          ▼                                 ▼
  ┌───────────────┐                ┌──────────────────────────┐
  │ Gaming PC     │                │ KRIDA Server             │
  │ agent process │                │  :8443 TLS               │
  └───────────────┘                └────────┬─────────────────┘
          boundary C: browser → server      │ D
          ┌───────────────┐                  │
          │ Owner browser │                  │
          └───────┬───────┘                  │
                  │ C HTTPS + WSS            │
                  └──────────────►           ▼
                                    ┌──────────────────────┐
                                    │ PostgreSQL (loopback)│
                                    └──────────────────────┘
```

| Boundary | Exposed surface | Primary controls |
| --- | --- | --- |
| **A** Customer ↔ PC | Local Windows objects, the agent's local files | Agent runs as a low-privilege service; DPAPI protects the secret from the interactive user; no local listening socket; tamper is visible |
| **B** Agent ↔ Server | `/api/v1/agent/*` | TLS with CA pinning, per-agent bearer credential, per-PC scoping, body limits, rate limits, idempotency |
| **C** Browser ↔ Server | `/api/v1/*`, `/api/v1/ws`, static assets | Session cookie (HttpOnly, Secure, SameSite=Strict), CSRF defence, RBAC extractors, CSP, rate limits |
| **D** Server ↔ Database | TCP 5432 loopback only | Dedicated least-privilege role, parameterised queries, no dynamic SQL construction |

**Listening surfaces:** exactly one LAN-facing TCP port (8443). PostgreSQL and the health probe bind to loopback. The agent listens on no port at all.

---

## 5. Threat model

Each row states the threat, the control that mitigates it and the stage that makes it real. `Sxx` refers to the roadmap stage.

### 5.1 Agent and device trust

| ID | Threat | Control | Stage |
| --- | --- | --- | --- |
| T-01 | Attacker fabricates an agent and injects false events (for example, to mask a real theft) | Per-agent credential bound to a PC; unenrolled identities rejected; events attributed from the credential only | S05 |
| T-02 | Agent A submits events attributed to PC B | PC identity derived from credential lookup; body-supplied PC IDs are ignored | S05 |
| T-03 | A device removal is misreported as a theft, causing operator distrust | Verification window, hub correlation, shutdown awareness, evidence attached to every event | S02, S06 |
| T-04 | Customer stops the agent to hide a theft | Autostart registration plus a failure-action restart policy, and an `agent_unresponsive` alert after a heartbeat lapse (S06) | S03 — **partially implemented**: `install` sets three restart actions with widening delays and reads them back; the alert is not built until S06 |
| T-05 | Stolen agent credential replayed from another host | Credential is bearer-only; detection relies on export/revocation. Mitigation: revocation, credential rotation, server-enforced credential age ceiling (`credential_expired` forces rotation), anomaly in source IP surfaced (not enforced) | S05/D-069 · **not implemented**: the source address is recorded, no rule compares it to history |

### 5.2 Network

| ID | Threat | Control | Stage |
| --- | --- | --- | --- |
| T-06 | LAN attacker intercepts traffic | TLS 1.3 only; certificate pinning to the venue CA; HSTS sent only when the listener actually terminates TLS (S11), so a browser cannot be talked down to plaintext on a server that serves it | S05, S11 |
| T-07 | LAN attacker presents a forged certificate | Pin to a specific CA/SPKI; reject any other chain | S05 |
| T-08 | Request replay against agent endpoints | Transport-level protection from TLS; application-level idempotency by event ID makes replay inert | S05 |
| T-09 | Resource exhaustion by flooding | Body size caps (512 KiB, refused with `413` before the body is read), 20 s request timeout, per-email login throttle plus a per-address token-bucket limiter with separate login/agent/API budgets and a `429`/`Retry-After` answer (S11), bounded queues and channels | S04, S05, S11 |
| T-10 | Cross-site request forgery against the dashboard | `SameSite=Strict` cookie, `Origin`/`Referer` validation, custom header requirement on mutations | S04 |
| T-11 | Cross-site WebSocket hijacking | Single-use ticket auth on the socket, `Origin` validation. The ticket is redeemed before the upgrade is parsed, so a dashboard cookie alone answers `401` rather than opening a socket (S11) | S07, S11 |

### 5.3 Application and data

| ID | Threat | Control | Stage |
| --- | --- | --- | --- |
| T-12 | SQL injection | Parameterised queries exclusively; no string-built SQL; injection tests per filter | S04 · filter fuzzing still **Not tested**; the S11 pass did not add it |
| T-13 | Broken access control (horizontal or vertical) | Every route is declared in one catalogue with the access it needs; the catalogue is enforced in the authentication extractor, so a caller who may not use a route is refused before the body is parsed. An authorisation matrix test drives every route against every role, and a source scan fails when a route exists without a catalogue entry | S04, S11 |
| T-14 | Session hijacking | HttpOnly + Secure + SameSite cookies; server-side session records; rotation on login; absolute and idle expiry | S04 |
| T-15 | Credential stuffing / brute force | Argon2id, per-account lockout with backoff, a per-address login budget of 10 a minute, uniform error messages, constant-time verification | S04, S11 |
| T-16 | Privilege escalation through mass assignment | Explicit DTOs with allow-listed fields; no generic model binding into domain entities | S04 |
| T-17 | Audit trail tampering | Append-only grant model; application role has no UPDATE/DELETE on `audit_log` | S04 |
| T-18 | Sensitive data in logs | Structured fields with redaction allow-list; secrets never logged; verified by test. The agent logger redacts through `logging::redact` and a `RedactingWriter` (S03); the server's request span records method and path but never the query string, so a WebSocket ticket cannot reach a log line (S11); a source scan fails on a tracing call whose fields mention a credential (S11) | S03, S11 |
| T-19 | Error responses leaking internals | One JSON envelope with stable codes; internal detail logged server-side only, never returned. Body-decode failures use a custom extractor so the framework cannot name internal types (D-014) | S01, S04 — **implemented** |
| T-20 | XSS through device names, hostnames or notes | React escaping by default; `dangerouslySetInnerHTML` prohibited by lint; CSP with no `unsafe-inline` for scripts | S07 |

### 5.4 Supply chain and operations

| ID | Threat | Control | Stage |
| --- | --- | --- | --- |
| T-21 | Malicious or vulnerable dependency | Minimal dependency set; `cargo-audit` and `cargo-deny` in CI; lockfile committed; licence and advisory review | S00 onward |
| T-22 | Compromised update delivered to agents | Updates are signed and verified; architecture defined in S13, not assumed to exist before then | S13 |
| T-23 | Secrets committed to the repository | `.gitignore` coverage, pre-commit pattern scan, CI secret scan | S00 onward |
| T-24 | Unauthorised remote command execution | The command surface does not exist. Agent endpoints accept telemetry and configuration reads only | design |
| T-25 | Database exposed to the LAN | Loopback binding, firewall guidance, least-privilege role | S04, S13 |

### 5.4.1 Advisory state (current; closed by §35 and §36)

**Current state (post-1.0.0, D-079 and D-080).** `cargo audit` (cargo-audit 0.23.0, 1 651
advisories loaded, 353 crate dependencies scanned) exits 0 with **0 vulnerabilities and 0
warnings**; `chrono` is no longer in the lockfile or compiled graph after the timestamp migration
to `time` 0.3.55 in §36. The two historical lockfile advisories were cleared by the `sqlx` 0.9.1
upgrade in §35: `libsqlite3-sys` now resolves to 0.40.0 and `rsa` is no longer in `Cargo.lock`;
neither is in the compiled graph. `deny.toml` sets `ignore = []`, and `cargo deny check` exits 0
(`advisories ok, bans ok, licenses ok, sources ok`) with no advisory ignores.

**Historical Stage 02 record (superseded by §35).** `cargo audit` (cargo-audit 0.23.0, 1 641
advisories loaded, 265 locked crates scanned) reported two vulnerabilities and one warning. None
of the two vulnerable crates was in the compiled dependency graph:

| Crate | Advisory | Why it is in `Cargo.lock` | Reachable in a KRIDA build? |
| --- | --- | --- | --- |
| `libsqlite3-sys` 0.30.1 | RUSTSEC-2026-0459 (CVE-2026-119375) | Optional `sqlx-sqlite` backend; the server enables only `postgres` | **No** — `cargo tree -i libsqlite3-sys` and `cargo tree --target all` both find nothing |
| `rsa` 0.9.10 | RUSTSEC-2023-0071 (Marvin attack) | Optional `sqlx-mysql` backend | **No** — same check |
| `chrono` 0.4.45 | RUSTSEC-2026-0543, unmaintained | Timestamps throughout `krida-core` and the server | **Yes**, but no fixed release exists; moving to `time` or `jiff` is a dependency decision with its own migration |

Both vulnerabilities were present in the lockfile at commit `0ccfa73` (Stage 04) — verified with
`cargo audit --file` against that commit's lockfile — so Stage 02 neither introduced nor worsened
them; the advisory database gained the `libsqlite3-sys` entry on 2026-10-30. `sqlx` 0.9.1 would
resolve both (`libsqlite3-sys` `>=0.30.1, <0.41`, `rsa` `^0.10.0-rc.18`), but it is a breaking
upgrade of the server's data layer and therefore a Stage 04 follow-up, not a silent change inside
Stage 02. **The gate result is recorded as failed, not waived** (PROJECT_STATUS §5.2).

Stage 11 re-ran the audit (`cargo-audit 0.23.0`, 1 650 advisories, 381 locked crates) and got the
same three entries. The reachability claim was re-verified rather than copied:

```text
cargo tree -i libsqlite3-sys     -> nothing to print
cargo tree --target all -i libsqlite3-sys -> nothing to print
cargo tree -i rsa                -> nothing to print
cargo tree --target all -i rsa   -> nothing to print
```

`sqlx` was declared at that time with `default-features = false` and only `runtime-tokio-rustls`,
`postgres`, `chrono`, `uuid`, `migrate`, `macros` and `json`, so neither backend was compiled on any
target. The lockfile records optional backends that the build does not enable. `chrono` is in the
graph and stays: no fixed release exists, and the alternatives (`time`, `jiff`) are a migration of
the domain model, not a patch. The audit gate was therefore recorded as **failed** at Stage 02, as
an accepted risk with a named exit rather than silently ignored.

Post-1.0.0 §35 (D-079) upgraded `sqlx` to 0.9.1 with `runtime-tokio` and
`tls-rustls-ring-webpki`: `Cargo.lock` resolved `libsqlite3-sys` 0.40.0 and dropped `rsa`;
`cargo audit` then exited 0 with only the reviewed `chrono` warning. Post-1.0.0 §36 (D-080)
replaced `chrono` with `time` 0.3.55 across the workspace and removed the D-059 advisory ignore:
`cargo audit` now exits 0 with 0 vulnerabilities and 0 warnings, and `cargo deny check` passes
with no `advisories.ignore` entries.

---

## 6. Control catalogue

### 6.1 Required controls and where they are realised

| # | Requirement | Design | Stage |
| --- | --- | --- | --- |
| 1 | Authenticated agent registration | One-time enrollment token, bound to a PC, single-use, short TTL | S05 |
| 2 | Unique credentials per agent | 256-bit CSPRNG secret per agent, minted at enrollment | S05 |
| 3 | Secure device identity | Evidence-tiered identity keys, not instance IDs alone | S02 — **implemented**: `DeviceIdentity::resolve`, serial read from the USB instance identifier with port-derived segments rejected (D-018); unit tests cover the tier order, a port change and a placeholder serial |
| 4 | Encrypted communication | TLS 1.3 with venue CA pinning on all LAN traffic | S05 |
| 5 | Role-based access control | Four roles, permission matrix enforced by extractors | S04 |
| 6 | Secure password storage | Argon2id, per-user salt, tuned parameters recorded | S04 |
| 7 | Input validation | Typed extractors, bounded lengths, explicit validation at the boundary | S01, S04 |
| 8 | Request size limits | 512 KiB on every route, refused with `413` before the body is read; the streaming limit stays as the backstop | S11 · **Implemented**: `MAX_BODY_BYTES` and `reject_oversized` in `routes/mod.rs`; a declared over-cap body is answered, an undeclared one is cut off |
| 9 | Rate limiting | Per-address token buckets per request class, with the limits documented | S11 · **Implemented**: login 10/min, agent 300/min, API 600/min in `ratelimit.rs` (D-052). In-process and per address; the per-email lockout remains the per-account control |
| 10 | Secure session management | Server-side session records, rotation, idle and absolute expiry, revocation | S04 |
| 11 | Audit logging | Append-only administrative trail with actor, action, target, metadata | S04 |
| 12 | Replay protection | TLS plus application-level idempotency keys on ingestion | S05 |
| 13 | Anti-impersonation | Credential-derived identity; cross-PC write tests | S05 - **implemented there**; the S11 pass re-read the tests and added none |
| 14 | Secure configuration handling | Layered config, validated at startup, secrets excluded from files | S01, S03, S04 — **implemented for the agent** (S03): every value range-checked, `data_dir` required to be absolute and free of `..`, `logging.directory` required to resolve inside it, invalid reloads refused with the running configuration kept |
| 15 | Safe error responses | Stable codes, no internals in responses | S01, S04 |
| 16 | Database access control | Dedicated role, loopback binding, least privileges | S04, S13 |
| 17 | Secure secret storage | Server: file permissions + environment; Agent: DPAPI machine scope | S03, S05 |
| 18 | Dependency vulnerability auditing | `cargo-audit` and `cargo-deny` gates in CI | S00 onward |
| 19 | Secure update architecture | Signed artefacts and verification; designed in S13 | S13 |
| 20 | No unauthorised remote commands | No command surface exists; explicitly out of scope | design |

### 6.2 Cryptographic specification

| Purpose | Primitive | Implemented parameters | Status |
| --- | --- | --- | --- |
| Transport | TLS 1.3 (rustls) | Venue CA issued by `rcgen` (10-year CA, 2-year leaf, SANs from `KRIDA_TLS_NAMES`, default `localhost`); CA rollover uses a cross-signed new CA during the overlap; rustls defaults for cipher suites; agent trusts only the venue CA (`tls_certs_only`) and requires HTTPS off loopback | **Implemented** (S05; CA rollover post-1.0.0, D-078) |
| Password hashing | Argon2id | `argon2` crate defaults: version 0x13, `m = 19 456 KiB`, `t = 2`, `p = 1`, per-user random salt, PHC string encoding. OWASP's current floor at S04; not re-checked since | **Implemented** |
| Agent credential | 256-bit CSPRNG | Stored as raw SHA-256 digest, unique-indexed; resolved by a single indexed lookup rather than a comparison loop, so no timing signal exists to compare against | **Implemented** |
| Enrolment token | 256-bit CSPRNG | Stored as SHA-256 digest, single-use, 24 h default TTL (1 h – 30 d) | **Implemented** |
| Session token | 256-bit CSPRNG | SHA-256 digest, `HttpOnly`, `SameSite=Strict`, 12 h default TTL | **Implemented** |
| WebSocket ticket | 256-bit CSPRNG | 32 random bytes rendered as 64 hex characters; stored as SHA-256 digest, single-use, 30-second TTL, redeemed before the clock is checked; at most 1 024 outstanding and 64 sockets open; over-cap issuance is `503 live_ticket_capacity`, over-cap handshake is `503 live_at_capacity` | **Implemented** (S07) |
| Randomness | OS CSPRNG | `getrandom`; no user-space seedable PRNG for security values | **Implemented** |

**An earlier draft of this table described the agent credential lookup as a "constant-time
comparison". There is no comparison to time**: the digest is the index key, so the server performs
one B-tree probe and the response time does not depend on how much of the secret an attacker guessed.

**Rationale — why hash rather than Argon2 for high-entropy tokens.** A 256-bit random token has no guessable distribution; the slow hashing that protects low-entropy passwords adds nothing but latency for a token that cannot be brute-forced, and it would prevent indexed lookup. Where secrets are human-chosen (passwords), Argon2id is mandatory.

### 6.2.1 Implementation status

A catalogue of intended controls is not evidence that any of them exist. This table states where each
one actually stands, so that a reader does not have to infer it.

| Control | Status | Evidence |
| --- | --- | --- |
| Argon2id password hashing | **Implemented** | `auth::hash_password`; unit test that identical passwords hash differently |
| Per-agent 256-bit credentials, digest-only storage | **Implemented** | `generate_secret`; `pcs.credential_hash` unique index |
| Single-use enrolment tokens | **Implemented** | Integration test `enrolment_tokens_are_single_use` |
| RBAC by extractor, four roles | **Implemented** | `AuthUser::require`; test `roles_cannot_reach_beyond_their_permissions` |
| Immediate effect of deactivation | **Implemented** | Test `a_deactivated_operator_loses_access_immediately` |
| Append-only audit log | **Implemented** | Database trigger; test `the_audit_log_cannot_be_edited` |
| Cross-PC write prevention | **Implemented** | Test `an_agent_cannot_post_events_for_another_pc` |
| Uniform login errors | **Implemented** | Test `unknown_users_and_wrong_passwords_are_indistinguishable` plus a timing equaliser |
| Login throttling | **Implemented** | Per-email in-memory bucket, 5 failures per 15 minutes, then 429 + `Retry-After`; each further refused attempt doubles the wait up to 1 hour; verified by probe and unit tests |
| Session cookies `HttpOnly` + `SameSite` | **Implemented** | `Secure` defaults true and must be explicitly disabled for loopback HTTP |
| Security headers | **Implemented** (S07) | `X-Content-Type-Options`, `X-Frame-Options`, `Referrer-Policy` on every response, plus a CSP chosen by content type: `text/html` gets the application policy (`default-src 'self'`, `connect-src 'self'`, `style-src 'unsafe-inline'`, `frame-ancestors 'none'`), everything else keeps `default-src 'none'`. Tests assert both and that no response gets the wrong one |
| TLS | **Implemented** (S05) | `krida-server init` generates the venue CA and leaf; `bind_rustls` terminates TLS; `ensure_listener_is_safe` refuses a plaintext bind on a non-loopback address (unit-tested). The system store rejects the venue certificate (`SEC_E_UNTRUSTED_ROOT`) and the venue CA validates it — measured with `curl` |
| CA rollover without fleet re-enrolment | **Implemented** (post-1.0.0, D-078) | `rotate-ca` generates a new CA with a distinct subject, cross-signs its certificate with the old CA, writes the new root and leaf chain through staged temp files, and refuses a second rotation until `retire-ca`; `rotate-server` keeps the cross-signed CA during overlap; `retire-ca` validates the chain, strips the intermediate and removes `venue-ca-cross.pem`. CA/key consistency, malformed rollover state, staged-write failure, old-root/new-root/unrelated-root handshakes and post-retirement refusal are tested (`PROJECT_STATUS.md` §34) |
| Server identity pinning in the agent | **Implemented** (S05) | `Transport` builds its client from `server.ca_cert` only. Smoke phase 6: an agent pinned to an unrelated CA fails the handshake, writes no credential and enrols no PC |
| Agent credential sealed at rest | **Implemented** (S05) | DPAPI machine scope (`CRYPTPROTECT_LOCAL_MACHINE`); unit tests for round-trip and for a tampered ciphertext. Smoke phase 1: `credential.bin` is not JSON on disk and its ACL is non-inherited, holding only SYSTEM, Administrators and LOCAL SERVICE |
| Credential rotation | **Implemented** (S05) | Agent rotates when the sealed file is older than `server.rotate_after_hours`; the server replaces the digest and the old copy stops authenticating. Smoke phase 3: aged file rotated, `credential_rotated_at` recorded, restored old file rejected and deleted |
| Credential expiry enforced by the server | **Implemented** (post-1.0.0, D-069) | `KRIDA_CREDENTIAL_MAX_AGE_HOURS` (default 1440 h, range 1-8760) checks `COALESCE(credential_rotated_at, enrolled_at)` on every ordinary agent route and answers `401 credential_expired`. Extraction writes nothing, so refused requests do not refresh `last_seen_at`. Only `POST /api/v1/agent/credential/rotate` accepts an expired but unrevoked credential; revoked or replaced credentials stay `401 unauthorized`. Integration test `an_expired_agent_credential_is_refused_except_for_rotation` and agent unit test `a_server_expired_credential_is_rotated_instead_of_rejected` |
| Credential revocation | **Implemented** (S05) | `revoke_pc` sets `revoked_at` and replaces `credential_hash` with the digest of a discarded secret; every lookup filters `revoked_at IS NULL`. Smoke phase 5: the agent reports "enrolment is required", deletes the file, and `last_seen_at` stops advancing |
| Alert severity comes from server policy, never the agent | **Implemented** (S06; session-scoped post-1.0.0, D-077) | `alerts::raise` reads `alert_rules` and chooses `severity` or `session_severity` from whether a live customer session exists on the PC; the event payload's severity fields are neither parsed into the decision nor stored on the alert. The chosen severity and linked `session_id` are audited. Test `severity_comes_from_the_rule_not_the_agent_payload` sends `severity: critical` in the payload and asserts the rule value wins; `severity_follows_whether_a_customer_session_is_live_and_links_the_alert` covers the rented/idle split |
| Alert lifecycle requires an operator and a reason | **Implemented** (S06) | `POST /alerts/{id}/{acknowledge,resolve}` require `Permission::AcknowledgeAlerts`, a 3–500 character trimmed reason, and a legal transition. Duplicate or illegal moves are `409`, a missing alert is `404`. Test `alert_lifecycle_requires_a_reason_and_records_the_actor` |
| Alert transitions are append-only | **Implemented** (S06) | `alert_transitions` has no update or delete path; engine and operator transitions both go through `transition_alert_with_reason`. The audit log records `alert.created` / `alert.acknowledged` / `alert.resolved` with the actor |
| Alert rule changes are audited and privileged | **Implemented** (S06; both severities post-1.0.0, D-077) | `PATCH /alert-rules/{kind}` requires `Permission::ManageSettings` (owner only), validates both severity fields and every window against the migration's `CHECK` bounds and writes `alert_rule.updated` with the saved `severity` and `session_severity`. Test `alert_rules_are_data_and_changing_one_needs_settings_permission` |
| A filter parameter is never silently ignored | **Implemented** (S06) | `GET /alerts?state=…` and `GET /events?kind=…` return `400 invalid_state` / `400 invalid_kind` for an unknown code instead of returning the unfiltered set |
| The live socket needs a ticket, not a session cookie | **Implemented** (S07) | `POST /auth/ws-ticket` without a session is `401`; a ticket opens exactly one socket and a second attempt fails; an invented ticket fails. Test `a_live_ticket_is_required_and_single_use` |
| The socket grant is digest-only and bounded | **Implemented** (S07) | The hub keys tickets by SHA-256 digest, deletes on redemption before the clock check, caps outstanding tickets at 1 024 and open sockets at 64, answers over-cap issuance with `503 live_ticket_capacity`, answers an over-cap handshake with `503 live_at_capacity` after consuming its ticket, and releases the permit on close; both bounds and their release are driven through the real HTTP and socket paths (D-073, `PROJECT_STATUS.md` §29) |
| The SPA policy follows the content type | **Implemented** (S07) | Test `the_dashboard_is_served_from_the_same_origin_with_a_working_policy`: the shell gets `script-src 'self'` with no `unsafe-eval` and `no-store`; an asset gets `immutable`; a missing asset is a JSON 404, not the shell; an unknown API path stays JSON; a `POST /` is `405`. Zod runs with `jitless: true` so schema parsing never probes `new Function` under this policy (post-1.0.0), verified by a browser CSP probe with 0 violations |
| Password change requires the current password and revokes other sessions | **Implemented** (post-1.0.0) | `POST /api/v1/auth/password` (`Access::Session`) validates the new password (12-256, different), verifies the current password with Argon2id under the per-email login throttle, updates the hash and deletes every other session in one transaction while keeping the caller's session, and audits `user.password_change` with `revoked_sessions`. Request bodies redact both passwords in `Debug`. Integration and browser tests assert wrong-current refusal, session revocation, and old-password refusal |
| Dashboard administration is permission-split and server-authoritative | **Implemented** (post-1.0.0) | `/administration` shows the accounts card only with `manage_users` and the tokens card only with `manage_devices`; the server re-enforces the same permissions on every endpoint. Self-deactivation is hidden and refused with `409 self_deactivation`; deactivation revokes all live sessions. Browser test verifies operator creation, duplicate refusal, deactivation and session revocation, one-time token reveal and DOM discard, and audit entries |
| Static path traversal is refused | **Implemented** (S07) | `safe_relative` rejects absolute paths, `..`, prefix siblings and a doubled leading slash; unit test `traversal_is_refused_in_every_form` |
| Client-side role checks are not a control | **Implemented** (S07) | Every endpoint is re-authorised on the server; an E2E probe with the browser's cookies cleared returned `401` from `/pcs`, `/overview`, `/audit` and `/auth/ws-ticket`, and the client redirected to `/login` |
| The session token never reaches script or storage | **Implemented** (S07) | The token is an `HttpOnly` cookie; the client holds only the user object from `/auth/me`, and nothing sensitive is written to `localStorage` (only the theme choice). No `dangerouslySetInnerHTML` exists in `web/src` |
| Rate limiting (network-wide) | **Implemented** (S11) | Per-address token bucket per request class (10/300/600 per minute), `429` + `Retry-After` + `rate_limited`, 4 096 bounded entries with LRU eviction, unclassified paths unlimited, fail-open on a poisoned mutex (D-052). Tests: `a_flood_from_one_address_is_refused_while_health_still_answers` and nine limiter unit tests |
| Request size caps | **Implemented** (S11) | 512 KiB on every route. A declared over-cap body answers `413` with `Connection: close` before it is read; the streaming limit catches a body that understates its length. Test `an_oversized_body_is_refused_before_it_is_read` |
| Signed updates | **Not implemented** | Stage 13 |
| Evidence-tiered device identity | **Implemented** (S02) | `DeviceIdentity::resolve`; tests for tier order, serial across a port change, placeholder serial fallback |
| Inventory scoped to external buses | **Implemented** (S02) | `is_infrastructure`, `is_external_bus`, `assemble`; probe on the reference PC: 163–169 raw nodes → 4 peripherals, 151–157 dropped |
| Bounded notification queue with a drop counter | **Implemented** (S02) | `NOTIFICATION_CAPACITY = 512`; `dropped_notifications` carried on every snapshot and printed by the probe |
| Removal/settle state machine | **Implemented** (S02) | `PresenceTracker`, 18 unit tests: settle, debounce, silent grace, pending-removal cancellation, return after an announced removal, cascade, re-enumeration |
| Device notifications delivered on real hardware | **Implemented** (S02) | Two `CM_Register_Notification` subscriptions (device instances, device interfaces); callbacks observed on the reference machine (`scripts/smoke/device-notification-probe.ps1`) |
| Removal notification observed on real hardware | **Implemented** (S02) | `DEVICEINTERFACEREMOVAL` delivered for `Disable` and `pnputil /remove-device`; `DEVICEINSTANCEREMOVED` was never observed on this machine (`dropped_notifications` stayed 0), which is why the interface subscription exists (D-022) |
| Presence decision on hardware | **Implemented** (S02) | `removed serial:… (notified)` after `REMOVAL_SETTLE`, `arrived serial:…` after the rescan, and nothing at all for a device that was only disabled |
| Physical unplug, replug and port change classified on hardware | **Not tested** | Needs a cable on a machine with the agent running |
| Least-privilege service account | **Implemented** (S03) | `Win32_Service.StartName` is `NT AUTHORITY\LocalService`; `install` grants that SID modify on the data directory and nothing else (`icacls` output in PROJECT_STATUS §6.3) |
| Log redaction | **Implemented** (S03) | `logging::redact` covers `key=value`, `key: value` and `"key": "value"` forms for password/token/secret/credential keys; unit tests including a JSON-shaped token |
| Log files never contain a secret | **Partially tested**: the redaction unit tests pass, the generated logs were reviewed (§6.5), and Stage 11 added a source scan that fails on a tracing call whose fields mention a credential. A fuzz pass over arbitrary message content is still not run |
| Configuration cannot steer the agent | **Implemented** (S03) | `data_dir` must be absolute and free of `..`; `logging.directory` must resolve inside `data_dir`; both are unit-tested, and a reload that changes them is refused |
| Outbox restricted to the service account | **Implemented** (S03) | The data directory is granted to `LocalService` (modify) and Administrators (full); `BUILTIN\Users` keeps the inherited read-only ACE, which cannot open a redb file held by the service |
| Crash restart | **Implemented and observed** (S03) | `install` writes `sc failure`-equivalent actions through the SCM and reads them back. After `taskkill /F` the SCM restarted the service with a new process id after 5 s, and the new process logged the missing `clean-shutdown` marker (PROJECT_STATUS §6.2) |

### 6.3 Explicitly rejected shortcuts

- **A shared API key compiled into the agent.** Rejected outright: extraction of one binary would compromise the entire fleet, and revocation would be impossible without reissuing every agent.
- **Storing agent secrets recoverable on the server.** Rejected: a database disclosure would then allow agent impersonation. Only the hash is stored.
- **Trusting a `pc_id` supplied by the agent.** Rejected: identity is derived from the credential.
- **Disabling TLS "because it is only a LAN".** Rejected: a venue LAN is shared with customers and staff devices and is not a trusted medium.
- **JWT sessions with client-side role claims.** Rejected for v1 in favour of server-side sessions, which are revocable immediately — see DECISIONS D-007.
- **Keylogging, screen capture, clipboard capture or a remote shell.** Not implemented and not planned. The agent reads device metadata and host health; a capability of that kind is a product violation, not a feature (AGENTS.md §3.4).

---

## 7. Credential lifecycle

| Event | Behaviour |
| --- | --- |
| **Issuance** | Token minted; raw value shown once in the UI and never retrievable again |
| **Consumption** | Token marked used inside the same transaction that mints the agent secret |
| **Agent storage** | Sealed with DPAPI machine scope in `credential.bin`, ACL applied to the empty temporary file before any secret bytes are written, then atomically renamed into place |
| **Expiry** | Unused enrolment tokens expire after the TTL and are rejected. Agent credentials have a server-enforced maximum age of `KRIDA_CREDENTIAL_MAX_AGE_HOURS` (default 1440 h, range 1-8760) measured from `COALESCE(credential_rotated_at, enrolled_at)`: ordinary agent routes answer `401 credential_expired` once that age is reached. Only the rotation endpoint accepts an expired but unrevoked credential, and a refused request never refreshes liveness (D-069) |
| **Rotation** | Agent-requested when its sealed file is older than `server.rotate_after_hours` (default 720 h), or forced immediately by a server `credential_expired` answer. The server replaces the digest and returns the new secret once, so there is **no overlap window**: the previous secret stops working at the moment of rotation. A queued event lost in that window would be retried and refused, which is why the rotation happens before a batch is sent rather than after |
| **Revocation** | Immediate; `revoked_at` is set and the digest is replaced with one whose secret was discarded. The next request returns `401`, the agent deletes its sealed file, logs that enrolment is required, and stops calling. The PC stays in the fleet, marked revoked, with its history intact |
| **Compromise** | Revoke, re-enrol, review the audit trail and the affected PC's event history |

User credentials follow the same discipline: a signed-in operator changes their own password through
`POST /api/v1/auth/password` (requires the current password, shares the per-email login throttle, keeps
the calling session and transactionally deletes every other session for the account, and is audited as
`user.password_change`); deactivating an account deletes all of its sessions; role change invalidates
sessions so the new permissions apply immediately. There is no administrative password reset or email
recovery.

---

## 8. Network policy

Target state (and deployed state since Stage 13):

| Port | Bind | Protocol | Purpose | Exposure |
| --- | --- | --- | --- | --- |
| 8443 | LAN interface (deployment `0.0.0.0:8443`) | HTTPS + WSS | Dashboard, REST/agent API and `/healthz` | Inbound from `LocalSubnet`, restricted to `krida-server.exe` |
| 5432 | `127.0.0.1` | PostgreSQL | Database | Loopback only — no inbound rule |
| — | none | — | Agent listeners | None — outbound only |

**Current state (Stage 13).** There is one TLS listener: `/healthz` is served on the same socket as the
API and dashboard; there is no separate health port. The console default remains `127.0.0.1:8080`, the
deployed service reads `KRIDA_BIND=0.0.0.0:8443` from `%ProgramData%\KRIDA-Server\server.env`. A plaintext
bind on any non-loopback address is **refused at startup** (`ensure_listener_is_safe`), so the LAN port
cannot be opened without certificates. The agent never listens on any port.

`scripts/deploy/install-server.ps1` removes prior `KRIDA Server TCP *` rules and creates
`KRIDA Server TCP <port>`: inbound allow for TCP `<port>` from `LocalSubnet` to the installed
`krida-server.exe` only. `scripts/deploy/verify-ports.ps1` (elevated) reads live sessions and firewall
filter tables and fails on any deviation: a socket on the HTTPS port not owned solely by `krida-server`,
a PostgreSQL listener not loopback-only, a `krida-agent` listener, a server socket on another port, any
enabled inbound allow rule covering the HTTPS port or naming `krida-server.exe` without a non-Any remote
scope and the server executable, or any enabled inbound allow rule opening TCP 5432. An elevated
deployment test ran this enumerator against the installed service and passed; the caveat that rules with
`LocalPort = Any` are not attributed to the server port is documented in `DEPLOYMENT.md` §1.

`server.env` is ACL-restricted (Administrators/SYSTEM full, `LocalService` read) so the database password
is not placed in machine-wide environment variables. The service runs as `NT AUTHORITY\LocalService` and
can read the server leaf/key but not `venue-ca.key`; the PKI directory and `server.env` carry no
Users/Everyone ACE.

Certificate lifecycle is an operator procedure, not an unattended service: `krida-server init` writes
`venue-ca.pem`, `venue-ca.key`, `server.pem` and `server.key` into a directory it refuses to overwrite
(10-year CA, 2-year leaf; the printed fingerprint is over the CA certificate DER), and the agent's
`server.ca_cert` must point at the venue CA. `krida-server rotate-server` reissues the server leaf and key
under the unchanged CA for renewal or SAN changes without disturbing enrolled agents. `rotate-ca` replaces
the CA without re-enrolling the fleet: the new CA has a distinct subject and is cross-signed by the old CA
in `venue-ca-cross.pem`, `venue-ca.pem` becomes the new self-signed root, and `server.pem` carries the new
leaf plus the cross-signed CA so both old-root-pinned and new-root-pinned agents validate it. `rotate-ca`
refuses a second rotation until `retire-ca` validates the rollover certificate and server chain, rewrites
`server.pem` leaf-only and removes the cross file; restarting the server then ends old-root trust. CA and
server key material is verified to match its certificate before use (Rustls itself does not check that an
issuer key matches its certificate), malformed or unknown rollover state is refused, and every replacement
is staged in the same directory with rollback on failure. Distribution of the new `venue-ca.pem` and
restarting agents/browsers remain operator steps (D-032, D-057, D-078). The venue CA publishes no CRL or
OCSP responder, so `curl.exe` on Windows needs `--cacert` and `--ssl-no-revoke`; agent revocation is
server-side credential revocation, not certificate revocation. The deployment guide, firewall guidance and
certificate/CA custody procedure ship in [DEPLOYMENT.md](DEPLOYMENT.md).

---

## 9. Authorisation model

| Capability | Owner | Manager | Technician | Viewer |
| --- | --- | --- | --- | --- |
| View fleet, devices, events | yes | yes | yes | yes |
| View the asset register | yes | yes | yes | yes |
| View alerts | yes | yes | yes | yes |
| Acknowledge / resolve alerts | yes | yes | yes | no |
| Register / reassign devices (stock, assignment, retirement) | yes | yes | yes | no |
| Manage sessions (start, extend, end) | yes | yes | yes | no |
| Register PCs / manage agents | yes | yes | no | no |
| Manage users | yes | no | no | no |
| Change security policy and severity | yes | no | no | no |
| View audit log | yes | yes | no | no |
| Export history as CSV | yes | yes | no | no |
| Revoke agent credentials | yes | yes | no | no |

Owner is unique-role-protected: the last owner account cannot be deleted or demoted, preventing an unrecoverable lockout.

The Stage 08 register reuses those capabilities rather than inventing a new one: reads (`GET /inventory`,
`GET /inventory/{id}`) require `view_fleet`, and every mutation, the CSV import and its template require
`manage_devices`. The inventory CSV export requires `view_fleet` + `export_data`, the same separate
"take a copy" decision as the history exports. The register is therefore a viewer-visible,
technician-writable surface, whose export is manager/owner-only, which the split §12.1 asserts from both
sides. The import endpoint is gated in the route catalogue before its body is read, so an unauthorised
caller is refused with `403` before the `text/csv` content type is checked (D-081).

Stage 10 follows the same rule with one new capability. Session reads (`GET /sessions`, `GET /sessions/{id}`)
reuse `view_fleet`; starting, extending and ending a session need `manage_sessions`, which the technician
holds because starting a rental is the front desk's job, not an administrative act. Changing the
disconnection policy reuses `ManageSettings` and is therefore owner-only: a policy that raises alerts about
every rented machine is venue-wide, and Stage 10 grants no new ability to hide it.

An alert transition is a privileged **and attributable** action. The reason is mandatory because the audit
trail is the venue's forensic record: "resolved" alone cannot answer why a critical theft alert was closed.
The server, not the dashboard, enforces the reason length, the permission and the legal transition; hiding
a button in the UI would not be a control (§3.5 of `AGENTS.md`).

### 9.1 One table, enforced before the request is read

Stage 11 replaced "each handler remembers to check" with a declared table plus an enforcement point
(`crates/krida-server/src/routes/catalogue.rs`, D-053):

- every route is one entry: method, full path, and `Access` (`Anonymous`, `Session`,
  `Permissions(&[...])`, `Agent`, `Ticket`);
- `AuthUser::from_request_parts` asks the table what the route needs and refuses there, which is
  **before any handler runs and before any body is parsed**. The previous ordering let an
  unauthorised caller learn a route's body schema from a `400` about the body before the `403` it
  deserved; the matrix test caught exactly that for `POST /api/v1/users`;
- the lookup uses `OriginalUri`, because axum strips the `/api/v1` prefix inside a nested router and
  matching the stripped path would silently enforce nothing. The same matrix caught that too;
- handlers keep their own `require` call. The table can only add a refusal; a lookup that fails to
  match widens nothing, and the drift test below makes an uncatalogued route a build failure;
- `tests/security.rs` reads the `.route(...)` declarations out of the router source and fails when
  the table and the router disagree in either direction, so a new endpoint cannot ship without
  stating who may call it;
- `tests/http.rs` drives the whole table against all four roles and against no credential, asserting
  `401`/`403`/not-refused per declared access, and asserting that no catalogued method answers `405`.

---

## 10. Logging, privacy and retention

- Logs are structured (JSON) and carry a request ID that links the HTTP response to the server log entry.
- The server's request span records the method and the **path only**. The query string is dropped because
  it can carry a secret (the single-use WebSocket ticket) and because an operator's filters can name a
  customer; a span is a log line, and a ticket in a log is a ticket in a backup (S11).
- **Never logged**: passwords, agent secrets, session tokens, enrollment tokens, full request bodies containing credentials, database connection strings.
- **Logged**: actor ID, action, target ID, outcome, source IP, user agent, duration.
- **Audit actor kinds are typed**, not free text: `user`, `agent`, `system`, enforced by a `CHECK` constraint. An agent enrolment is recorded as an agent actor because no operator triggered it; attributing it to a human would be a false statement in the forensic record.
- Event evidence (device instance IDs, hardware IDs) is operational metadata, not customer personal data.
- Retention: host health samples default 90 days (`KRIDA_HEALTH_RETENTION_DAYS`), device events default 365 days (`KRIDA_EVENT_RETENTION_DAYS`), alerts and audit permanent. Both windows are validated to `1..=3650` at startup and enforced by the maintenance sweep; every history response states the window and its oldest stored row, so a short screen is distinguishable from a quiet venue (D-048). The audit trail has no retention window and no job deletes it.
- The agent's local outbox is capped and purged on a documented schedule so a gaming PC does not accumulate years of stale data.
- Health samples are machine vitals, not user activity: nothing here records which application a customer ran. The absence of a sample is preserved as an absence rather than smoothed into a plausible curve.

---

## 11. Supply chain

- `Cargo.lock` and the frontend lockfile are committed and reviewed.
- `cargo-audit` runs against the RustSec advisory database in CI.
- `cargo-deny` enforces an allow-list of licences and bans duplicate or unwanted crate versions.
- Dependency additions require justification in the commit message; unmaintained crates are rejected.
- Release artefacts are built from a clean checkout of a tagged commit, and checksums are published alongside them (S13/S15).

---

## 12. Security testing

Security testing is part of every stage (see the stage sections of the roadmap) and is consolidated into an explicit attack pass in Stage 11:

### 12.1 What has actually been run

Stage 04 executed the following against a live server plus the automated suite. Full results are in
[PROJECT_STATUS.md §4.2](PROJECT_STATUS.md).

| Test | Method | Result |
| --- | --- | --- |
| Every route refuses an unauthenticated request | Automated, all routes | **Passed** |
| A forged session cookie is rejected | Automated | **Passed** |
| Viewer/technician/manager cannot exceed their role | Automated matrix | **Passed** |
| Deactivated operator loses access immediately | Automated | **Passed** |
| Enrolment token replay | Automated + live probe | **Passed** |
| Agent cannot write for another PC | Automated + live probe | **Passed** |
| Event replay creates no duplicate rows | Automated + live probe | **Passed** |
| `audit_log` rejects `UPDATE` and `DELETE` | Automated, real database | **Passed** |
| Unknown user and wrong password are indistinguishable | Automated, including timing | **Passed** |
| Login throttle engages | Live probe, 6th attempt → 429 with `Retry-After: 899` | **Passed** |
| Lockout grows and is capped | Unit tests on `LoginThrottle` (doubling, cap, prune keeps a live lock) | **Passed** |
| A login body never renders its password | Unit test `a_login_body_never_debugs_its_password` | **Passed** |
| Cross-site POST is refused | Live probe → 401 | **Passed** |
| Security headers present | Live probe on `/healthz` | **Passed** |
| Error bodies leak no internals | Automated | **Passed** |
| SQL injection | Parameterised statements throughout; no string-built SQL exists to inject into. No automated injection sweep yet | **Not tested** |
| TLS verification (wrong CA, expiry, hostname) | Nothing to test | **Not implemented** |
| Rate-limit and size-limit enforcement beyond login | Not implemented at Stage 04 | **Implemented in Stage 11** — see the Stage 11 table below |
| Log review for leaked secrets | Not performed at Stage 04 | **Performed in Stage 11** by source scan — see below |

Stage 03 added the agent-side surface. These checks ran against the built service on the reference
machine (`PROJECT_STATUS.md` §6):

| Test | Method | Result |
| --- | --- | --- |
| The service runs with least privilege | `Win32_Service.StartName` after a real install → `NT AUTHORITY\LocalService` | **Passed** |
| The data directory is not world-writable | `icacls` after install: explicit `LocalService:(OI)(CI)(M)` and `Administrators:(OI)(CI)(F)`; no `Everyone` or `Users` write ACE was added | **Passed** |
| A forged `data_dir` cannot redirect state | Unit tests: relative path, `..` component, and a `logging.directory` that escapes `data_dir` are all rejected | **Passed** |
| A reload cannot move the data directory or the log directory | Live console run: the agent logs the refusal and keeps running (`scripts/smoke/console-lifecycle.ps1`) | **Passed** |
| An invalid configuration does not take the agent down | Live console run: the parse error is logged, the previous configuration stays in force | **Passed** |
| Logs contain no secret | Redaction unit tests plus a grep over every log file the runs produced for `password`, `token`, `secret`, `authorization`, `credential` assignments | **Passed** — see §6.5 of PROJECT_STATUS |
| A killed agent cannot lose queued events | `taskkill /F` against a running console agent, then `probe`: the outbox still holds every event | **Passed** |
| A killed service is restarted by the SCM | `taskkill /F` against the installed service: the SCM starts a new process after the configured 5 s delay | **Passed** |
| The service refuses to run on a broken data directory | Not yet exercised with a hand-damaged ACL | **Not tested** |

Stage 06 added the alert engine. These checks ran against a real database through the HTTP surface
(`PROJECT_STATUS.md` §8):

| Test | Method | Result |
| --- | --- | --- |
| A client cannot escalate severity through the payload | Automated: payload carries `severity` and `alert_severity`; the stored alert uses the rule value | **Passed** |
| A viewer cannot acknowledge or resolve | Automated: `POST /alerts/{id}/resolve` as Viewer → 403 | **Passed** |
| A technician cannot change policy | Automated: `PATCH /alert-rules/{kind}` as Technician → 403 | **Passed** |
| An acknowledgement without a reason is refused | Automated: empty and two-character reasons → 400; a valid one stores the trimmed text | **Passed** |
| An illegal transition is a conflict, not a success | Automated: second acknowledge → 409; unknown alert → 404 | **Passed** |
| Every alert action reaches the audit trail | Automated: `alert.created`, `alert.acknowledged`, `alert.resolved` rows with `actor_kind` and the reason | **Passed** |
| `audit_log` still rejects `UPDATE` and `DELETE` | Automated, real database | **Passed** |
| Event and alert history are read-only surfaces | `GET /events`, `GET /alerts/{id}` only; no write route exists. Cursor and filter input is validated (`invalid_kind`, `invalid_limit`, `invalid_since`, `invalid_range`, `invalid_cursor`) | **Passed** |
| A rule that does not exist cannot be patched | Automated: `PATCH /alert-rules/not_a_kind` → 404 | **Passed** |
| Rejected ingestion batches write nothing, including liveness | Automated: `invalid_foreign_protocol_and_oversized_batches_write_nothing` sends one malformed event, a foreign `pc_id`, protocol version 2 and 201 events after seeding stale liveness; each is refused `400`/`403`, event and device counts stay zero and `last_seen_at` is unchanged; a valid empty batch refreshes liveness once | **Passed** (post-1.0.0) |
| A database failure mid-batch rolls the whole batch back | Automated: `a_database_failure_rolls_back_the_whole_batch_and_retry_succeeds` injects a trigger failure on the second event, asserts `500 internal_error` with no event, device row or liveness change, then drops the trigger and replays the same batch to `200 accepted: 2` with one device | **Passed** (post-1.0.0) |
| Concurrent overlapping deliveries for one PC store each event once | Automated: `concurrent_batches_for_one_pc_store_each_event_once` races two three-event batches sharing IDs in opposite order; both answer `200`, `accepted` sums to 3, `duplicates` sums to 3, and exactly 3 events and 2 devices are stored (D-082) | **Passed** (post-1.0.0) |

Stage 07 added the dashboard's serving path and the live channel (`PROJECT_STATUS.md` §9):

| Test | Method | Result |
| --- | --- | --- |
| The socket cannot be opened without a session | Automated: `POST /auth/ws-ticket` with no cookie → 401 | **Passed** |
| A ticket is single-use | Automated: first handshake gets `hello`; the same ticket again fails; an invented ticket fails | **Passed** |
| A server-pushed alert matches the REST row | Automated: every key in the pushed notice exists in `GET /alerts/{id}` | **Passed** |
| The shell gets the application CSP, everything else does not | Automated: `text/html` → `default-src 'self'`, `connect-src 'self'`, no `unsafe-eval`; asset and JSON → `default-src 'none'` | **Passed** |
| A missing asset is not answered with HTML | Automated: `/assets/missing.js` → 404 JSON | **Passed** |
| Path traversal against the static handler | Automated: absolute, `..`, prefix sibling and `//` forms refused | **Passed** |
| The dashboard is not a write surface | Automated: `POST /` → 405 | **Passed** |
| Client-side routing is not authorisation | E2E browser probe with cookies cleared: API → 401, client → `/login` | **Passed** |
| WebSocket message types are additive | Unit test: an unknown `type` is ignored rather than thrown | **Passed** |
| Session token is not readable by script | Code review: `HttpOnly` cookie, no token in `localStorage`, no `dangerouslySetInnerHTML` | **Passed** |
| Concurrent socket and ticket abuse | Automated: `the_live_ticket_cap_is_enforced_and_released` fills the ticket store and races four issuance requests for the last slot (one `200`, three `503 live_ticket_capacity`), checks redemption frees one slot and replay stays `401`; `the_live_socket_cap_is_enforced_and_released` opens 64 sockets, refuses four concurrent extra handshakes with `503 live_at_capacity`, delivers `fleet.changed` to all 64, and verifies close releases a permit and count returns to zero | **Passed** (post-1.0.0, D-073) |
| CSP bypass with a real XSS payload | No XSS sink is known; not exercised | **Not tested** |

Stage 08 added the asset register and its inventory surface (`PROJECT_STATUS.md` §10):

| Test | Method | Result |
| --- | --- | --- |
| A viewer reads the register and cannot change it | Automated: `GET /inventory` as Viewer → 200 with the same total; `POST /inventory` → 403 | **Passed** |
| Register input is validated, not trusted | Automated: blank label → `label_required`, unknown category → `invalid_category`, serial `N/A` → `invalid_serial`, 81-character label → `label_too_long` | **Passed** |
| Two live units cannot claim one serial | Automated: `kb-04` after `KB-04` → 409 `serial_taken`; the unique index is on `lower(serial)` | **Passed** |
| Search text is data, not syntax | Automated: `q=%` matches the one label containing a literal `%`; `q=_` matches nothing; `q=' OR 1=1 --` returns an empty page rather than a 500. Every pattern is escaped for `ILIKE … ESCAPE '\\'` and bound as a parameter | **Passed** |
| List input is an allow-list | Automated: `sort=password` → `invalid_sort`, `dir=sideways` → `invalid_direction`, `limit=100000`/`offset=-1` → `invalid_limit`/`invalid_offset`, `state=lost` → `invalid_state`, `category=teapot` → `invalid_category`, `pc_id=not-a-uuid` → `invalid_query`. Sort codes select a constant `ORDER BY` fragment | **Passed** |
| An assigned unit cannot be retired | Automated → 409 `asset_assigned` | **Passed** |
| A retired unit cannot be assigned | Automated → 409 `asset_retired`; `unassign`/`restore` are the only ways back | **Passed** |
| A device with no serial cannot enter the register | Automated: a `topology:` device → 400 `device_has_no_serial`; a hand-catalogued unit is accepted with `serial: null` and reads `unobservable` | **Passed** |
| An agent credential cannot read the register | Automated: `GET /inventory` with `Authorization: Bearer <agent secret>` → 401 | **Passed** |
| Every register mutation is attributed | Automated: `asset.register`, `asset.update`, `asset.assign`, `asset.unassign`, `asset.retire`, `asset.restore` in the audit trail with `actor_kind=user` and the operator | **Passed** |
| Inventory reads do not raise alerts | Code review: the routes write `assets` and `audit_log` only; the alert producers are the sweep and the event pipeline, neither reachable from this surface | **Passed** |
| The `attention` predicate and the badge agree | Automated: the list filtered by `attention=true` equals the rows whose `needs_attention` is true, and the row leaves the filter once it is assigned where it actually is | **Passed** |
| Concurrency: two operators assign one unit at once | Automated: `concurrent_assignments_of_one_peripheral_are_serialised` holds the asset row lock, observes two HTTP assignments waiting on it, releases, and asserts both succeed with the audit chain `previous_pc_id` `null` → first PC → second PC and the stored assignment on the second PC (D-071) | **Passed** |
| Fleet changes reach a subscribed socket | Automated: `fleet_changes_reach_a_subscribed_dashboard_socket` opens a ticketed WebSocket, consumes `hello`, then asserts `fleet.changed` frames with scopes `assets` (register and assign), `sessions` (start), `settings` (policy change) and `pcs` (revoke); a refused duplicate registration emits no frame before the next successful mutation's `sessions` frame (D-072) | **Passed** |
| Dropped live socket and concurrent ticket redemption | Automated: `a_dropped_live_tcp_connection_frees_its_permit_and_a_fresh_ticket_reconnects` drops the TCP stream without a close frame, observes the permit return to zero and `/healthz` stay `200`, checks old-ticket replay is `401`, then reconnects with a fresh ticket and receives `hello` and `fleet.changed`; `concurrent_redemptions_of_one_live_ticket_admit_exactly_one_socket` races four handshakes on one ticket and asserts one socket and three `401`s (D-075) | **Passed** (post-1.0.0) |
| Register with a serial that the agent reports case-differently | Automated: `kb-001` matches `serial:KB-001` | **Passed** |
| Inventory export needs permission to take a copy and keeps the screen's filters | Automated: `GET /inventory/export?category=keyboard&limit=1&offset=10` as Owner ignores paging, carries the same filtered rows, returns the 8-column header and `Content-Disposition`, and records one `assets.export` audit with filter metadata; Manager gets `200`; Viewer and Technician get `403` | **Passed** (post-1.0.0) |
| Inventory export defuses spreadsheet formulas | Automated: a label `=SUM(A1)` and note `-note` are exported as `'=SUM(A1)` and `'-note`; a note with a comma and quotes stays one RFC 4180 column | **Passed** (post-1.0.0) |
| Inventory export stops at the cap and marks the file | Automated: 20 001 seeded units produce 20 000 data rows plus a `# TRUNCATED` row with 8 columns; the export audit reports `rows = 20000`, `truncated = true`; the list envelope reports `export_limit = 20000` | **Passed** (post-1.0.0) |
| Inventory import is permission-gated before the body | Automated: `GET /inventory/import-template` and `POST /inventory/import` as Viewer → `403`; Technician gets the template and can import; an `application/json` or missing content-type body is refused `400 invalid_content_type`; non-UTF-8 bytes → `400 invalid_import` | **Passed** (post-1.0.0) |
| Inventory import is validated and all-or-nothing | Automated: malformed CSV, unknown headers, header-only files, more than 1 000 rows, unknown or ambiguous PC names, live serial collisions, duplicate serials in one file and an invalid category are refused with row-numbered messages; asset count and audit head are unchanged after every rejected batch. A valid file imports all rows, normalises serials, trims and quotes fields, assigns PCs, sets `in_stock` when unassigned, attributes rows to the operator and writes exactly one `assets.import` audit | **Passed** (post-1.0.0) |
| Inventory import never updates existing stock | Code review + automated: the transaction only calls `insert_asset_tx` for new rows; a retired unit's serial becomes available for a new replacement row while the retired row is kept | **Passed** (post-1.0.0) |
| Import size and request caps | Code review: `CsvBody` validates the `text/csv` essence before reading and uses the route body cap (`512 KiB`); the parser caps data rows at `1 000` and reported row problems at `20`; no file path or external resource is opened | **Passed** (post-1.0.0) |

Stage 09 added host health history, event search and the export surface (`PROJECT_STATUS.md` §11):

| Test | Method | Result |
| --- | --- | --- |
| A viewer can read history but not export it | Automated: `GET /events` and `GET /pcs/{id}/health` as Viewer → 200; `GET /events/export` → 403 `permission_denied` | **Passed** |
| Taking a copy is separate from reading a screen | Automated: `GET /audit` and `GET /audit/export` as Technician → 403; as Manager both → 200. Browser probe: the technician's sidebar omits Audit, `/audit` renders the permission refusal, and no Export button appears on `/events` | **Passed** |
| A health series cannot be read for another venue's PC | Single venue today, but enforced: an unknown PC id → 404 `not_found`, and the query is scoped by `pc_id` before any row is returned | **Passed** |
| The range parameter is an allow-list | Automated: `range=5m` → 400 `invalid_range`; the bucket step is a constant table the caller cannot supply, and `every_range_is_a_bounded_series` keeps every code within 168 points | **Passed** |
| Export cannot be widened by paging parameters | Automated: `/events/export?limit=1` still returns the whole filtered result and `/audit/export?limit=1&offset=5` returns one row more than the first file (the extra row is the previous export's own audit entry); the cursor is forced to none and the row cap is 20 000 | **Passed** |
| Export beyond the cap is marked in the file | Automated: `an_export_past_the_cap_stops_at_the_limit_and_marks_the_file_truncated` seeds 20 001 matching events and 20 001 matching audit entries, asserts each export contains exactly 20 000 data rows plus a final `# TRUNCATED` row with the header's column count, and checks both export audit records report `rows = 20000` and `truncated = true` (D-076) | **Passed** (post-1.0.0) |
| An export cannot execute on the operator's machine | Unit tests: a field beginning `=`, `+`, `-`, `@`, tab or CR is prefixed with a quote before RFC 4180 escaping; a payload with commas, quotes and newlines stays in one column | **Passed** |
| Event and audit search text is data, not syntax | Automated: `q` is escaped for `ILIKE … ESCAPE '\\'` and bound; the audit `actor`/`q` follow the same rule | **Passed** |
| Exporting the audit trail is itself an audited action | Automated: `audit.export` row with the operator, the action and the filters used | **Passed** |
| A health sample cannot forge another PC's history | Automated: `a_health_sample_is_written_against_the_credential_not_the_body` posts a heartbeat whose body names a second PC and asserts the sample appears on the reporting PC with nothing on the named one; the handler reads `pc_id` from the credential only | **Passed** |
| Retention cannot be used to reach deleted history | Automated: rows older than the configured window are gone after a sweep; the API cannot ask for them | **Passed** |
| Export at the row cap under load | Not driven: the cap is a constant, the query is bounded, but no 20 000-row export was measured under concurrent load | **Not tested** |

Stage 10 added customer sessions, the desk check and the venue policy (`PROJECT_STATUS.md` §12):

| Test | Method | Result |
| --- | --- | --- |
| A second live session on one PC is refused | Automated: a second `POST /sessions` for the same PC → 409 `session_active`, and the envelope still reports one active session. The partial unique index is what decides, so the check cannot be raced | **Passed** |
| Session reads and writes are separate permissions | Automated matrix: a viewer reads the board and one session (`200`) but cannot start, extend or end (`403 permission_denied`); a technician can do all three; a manager can too | **Passed** |
| Only the owner can change the disconnection policy | Automated: `PATCH /settings/policy` as Manager and as Technician → 403; as Owner → 200. `GET` needs only `view_fleet`, because reading the venue's policy is not a secret | **Passed** |
| A policy change is recorded with what it replaced | Automated: one `settings.policy` audit row whose metadata carries the previous and the new values, and the browser run shows it on `/audit` as `settings.policy — Settings disconnection_policy` | **Passed** |
| Session input is validated | Automated: a blank customer → `customer_required`, 241 characters → `customer_too_long`, `minutes=7`/`0`/`1441` → `invalid_minutes`, an unknown session → 404, a second end → 409 `session_ended` | **Passed** |
| An ended session cannot be extended or ended twice | Automated → 409 `session_ended` on both | **Passed** |
| A session cannot be reopened by a crafted reason | Automated: `end` accepts only `customer_left`/`operator_ended`; `pc_offline` is the server's own conclusion and is refused as caller input | **Passed** |
| The desk check cannot be forged through the API | Code review + automated: `equipment` is derived server-side from `assets` and the fleet at start time; no route accepts a desk-check body | **Passed** |
| The policy cannot be used to reach a machine | Code review: `evaluate` returns `None`/`Warn`/`Escalate` and the sweep writes alerts and session timestamps only; there is no code path that ends a session, refuses one, or sends an instruction to an agent | **Passed** |
| Every session mutation is attributed | Automated: `session.start`, `session.extend`, `session.end` audit rows with the operator and the session id; the browser run shows all three against `tech@krida.local` | **Passed** |
| The heartbeat notice leaks nothing about other PCs | Code review: `sessions::notice` looks up the live session for the credential's own `pc_id`; a PC with no session gets `session: null` | **Passed** |
| A customer cannot end or extend their own session | Structural: no customer identity, login or endpoint exists. The only reachable interface is an authenticated operator session, and the customer has none (D-050) | **Passed** |
| Two front-desk stations starting at the same instant | Automated: `concurrent_session_starts_on_one_pc_leave_one_active_session` holds the `customer_sessions` table lock, observes two simultaneous `POST /sessions` inserts waiting on it, releases, and asserts one `200`, one `409 session_active`, one live row, one active session in the list and one `session.start` audit row (D-071) | **Passed** |
| Two front-desk stations ending one session at the same instant | Automated: `concurrent_session_ends_leave_one_winner_and_one_audit_entry` holds the session row lock, observes two simultaneous `POST /sessions/{id}/end` updates waiting on it, releases, and asserts one `200`, one `409 session_ended`, the stored reason, note and actor belonging to the winner, one verified desk snapshot and one `session.end` audit row (D-074) | **Passed** |

Stage 11 performed the consolidated attack pass. Two of these found real defects, both fixed before the
stage was closed.

| Test | Method | Result |
| --- | --- | --- |
| Every route, every role, from one table | `every_route_enforces_the_access_the_catalogue_declares`: all 49 catalogued routes × Owner/Manager/Technician/Viewer, plus no credential; expects `403` exactly when the role lacks a named permission, `401` for `Agent`/`Ticket` routes, and no `405` | **Passed** |
| Authorisation is decided before the body is parsed | Same matrix: `POST /api/v1/users` with an empty body as Technician → `403`, not the `400` the body would earn. **This test found the ordering defect**: the handler's `require` ran after extraction, so an unauthorised caller learned the body schema first | **Passed after fix** |
| The catalogue and the router cannot drift | `the_catalogue_and_the_router_declare_the_same_routes`: the test reads every `.route(...)` in `src/routes`, builds the full path, and compares both directions with `ROUTES`; a multi-line declaration fails loudly instead of being skipped | **Passed** |
| A dashboard cookie cannot open a socket | Handshake with a cookie and no ticket → `401`; a bogus ticket → `401`; a plain `GET` → `401`. **This test found the second defect**: axum's upgrade extractor rejected the plain `GET` with `400` before the ticket check, so the refusal named the wrong reason | **Passed after fix** |
| One address cannot flood the login path | `a_flood_from_one_address_is_refused_while_health_still_answers` with a 2/1/3 budget: attempt 3 → `429` + `code: rate_limited` + `Retry-After`; the API budget is separate; `/healthz` answers `200` twelve times through the flood | **Passed** |
| A spent budget does not take the venue down | Live probe (`scripts/smoke/security-probes.ps1`): 12 login attempts → `429` from attempt 4 (earlier probes had spent 6 of the 10), `/healthz` still `200` | **Passed** |
| The body cap refuses before reading | Declared 512 KiB + 1 body → `413`, `code: payload_too_large`, `Connection: close`; an undeclared over-cap body is cut off by the streaming limit (answered `400`, never reaching the handler) | **Passed** |
| HSTS is only sent where it is true | Unit tests: `harden_headers(..., tls=false)` has no `Strict-Transport-Security`; `tls=true` → `max-age=31536000`; live probe on the plaintext listener → header absent | **Passed** |
| A query string never reaches a log line | `redacted_path` unit test: `/api/v1/ws?ticket=...&since=...` → `/api/v1/ws`; `MakeSpan` uses it | **Passed** |
| No credential-shaped string is committed | `no_credential_shaped_string_is_committed`: scans every `git ls-files` entry for private-key blocks, AWS/GitHub/Slack/Google/npm/Anthropic/Stripe prefixes, JWT shapes and a Postgres connection string whose userinfo carries a password. The detector itself is unit-tested against positives and innocent look-alikes. It flagged this document once, for describing the pattern in the form the detector looks for, and flagged its own test file the moment that file became tracked; both were fixed by rewording and by assembling the needles at run time, never by exempting a path | **Passed** |
| No log field interpolates a credential | `no_log_line_interpolates_a_credential`: every `trace!/debug!/info!/warn!/error!` argument list before the message literal is scanned for `password`, `credential`, `token`, `secret`, `digest`, `ticket`, `authorization`, `cookie` | **Passed** |
| The scanners are not vacuous | `the_log_scan_understands_a_tracing_call` and `the_scan_recognises_a_credential_and_ignores_ordinary_text` prove they fire on a leak and stay quiet on a message that merely mentions the word | **Passed** |
| Dependency audit | `cargo audit` → the same three entries as Stage 02; reachability re-verified with `cargo tree -i` and `cargo tree --target all -i` (all four print nothing) | **Failed** at Stage 11 — triaged, see §5.4.1; closed post-1.0.0 in §35 |
| TLS: wrong CA, expired certificate, hostname mismatch | Stage 12 started a TLS listener with the venue PKI and verified `/healthz` → `200` with HSTS over TLS, but did not test a wrong CA, an expired certificate or a hostname mismatch | **Not tested** (wrong CA / expired / mismatch); correct-CA listener **Passed** (S12) |
| Per-address limiter under concurrent load | The bucket map is behind one mutex and bounded at 4 096 entries; correctness is unit-tested and the cost is measured (122 ns/op). A contention measurement under real parallelism was not run | **Not tested** |
| Distributed guessing across many source addresses | Out of reach of an in-process, per-address limiter by construction; the per-email throttle is what answers it today | **Not implemented** |
| WebSocket ticket replay under load | Automated: a redeemed ticket replayed while the 1 024-ticket store is saturated returns `401` rather than opening a socket or a capacity refusal; the ticket and socket caps are driven through the real HTTP/socket paths (`the_live_ticket_cap_is_enforced_and_released`, `the_live_socket_cap_is_enforced_and_released`; D-073, `PROJECT_STATUS.md` §29) | **Passed** (post-1.0.0) |

Stage 12 added the load and recovery path. Its security surface is small — the simulator drives the
existing runtime and outbound client and opens no listener — and was checked as follows.

| Test | Method | Result |
| --- | --- | --- |
| Simulator cannot bind a routable source address | Unit tests: `--local-address-base` must be loopback; a base whose last octet would pass `.254` for the requested agent count is refused before startup | **Passed** |
| Token provisioner holds no credential | `scripts/perf/provision-tokens.ps1` reads `KRIDA_OWNER_EMAIL` / `KRIDA_OWNER_PASSWORD` from the environment only; the repository credential scanner still passes after the scripts and simulator were added | **Passed** |
| Simulator token handling | Unit tests: tokens are trimmed and truncated to the agent count; too few or duplicate tokens are refused; an unknown flag is rejected before files are touched | **Passed** |
| Live TLS listener | Release server started with `krida-server init` venue PKI on `127.0.0.1:18443`; `/healthz` over TLS → `200` with `Strict-Transport-Security: max-age=31536000`; simulated agents authenticated with the single-use tokens and pinned `venue-ca.pem` | **Passed** |
| Per-address budget still applies to simulated agents | Each simulated PC bound its own `127.0.0.1 + i`; 100-agent runs produced 100.7 req/s with zero `429` responses | **Passed** (by construction and observation) |
| Dependency policy | `cargo deny check` after fixing wildcard path dependencies: `bans` and `sources` pass; `licenses` fails because `CDLA-Permissive-2.0` (`webpki-root-certs` 1.0.12, `webpki-roots` 0.26.11 and 1.0.12 via `sqlx-core`) is not on the allow-list; `advisories` fails on `chrono` RUSTSEC-2026-0543 | **Failed** - triaged and carried in `PROJECT_STATUS.md` §19; closed in Stage 13 (§12.1 Stage 13 table) |

Stage 13 added the installer and server service host. Its security surface was exercised elevated on
Windows (`PROJECT_STATUS.md` §15.4):

| Test | Method | Result |
| --- | --- | --- |
| Database password not in machine environment | Service reads `server.env`; ACL asserted Administrators/SYSTEM full, `LocalService` read, no Users/Everyone ACE | **Passed** |
| Service accounts least privilege | `sc.exe qc` / WMI confirmed `KRIDAServer` and `KRIDAAgent` run as `NT AUTHORITY\LocalService`; automatic start | **Passed** |
| CA key custody | `venue-ca.key` ACL asserted Administrators full and not readable by `LocalService` or local users; deployment copies only `venue-ca.pem` to gaming PCs | **Passed** |
| Server key ACL | `server.key` readable by `LocalService`; no Users/Everyone ACE | **Passed** |
| Firewall and ports | `verify-ports.ps1` live enumeration: 8443 owned only by `krida-server`, 5432 loopback only, no agent listener, no other server port, 8443 rules restricted to non-Any remote scope and server exe, no enabled inbound allow rule for 5432 | **Passed** |
| Plaintext and untrusted CA refused | Live probes on the service listener: plaintext HTTP on 8443 failed; HTTPS without `venue-ca.pem` failed; HTTPS with the venue CA succeeded for `localhost` and `127.0.0.1` | **Passed** |
| Agent configuration preserved | MSI seeds `agent.toml` with `NeverOverwrite`/`Permanent`; elevated uninstall left the file present | **Passed** |
| Reinstall preserves identity | CA cert/key and server leaf/key hashes unchanged across reinstall; service health after reinstall | **Passed** |
| Deployment scripts keep credentials out of transcripts | Installer takes URL from parameter/environment, never prints it; AST parse and non-elevated refusal checks passed | **Passed** |
| Dependency policy | `cargo deny check`: `advisories ok, bans ok, licenses ok, sources ok`; `CDLA-Permissive-2.0` allow-listed, `RUSTSEC-2026-0543` reviewed ignore (D-059) | **Passed** |
| Code signing of MSI | No Authenticode signature; integrity via SHA-256 sidecar only | **Not implemented** - accepted risk in `PROJECT_STATUS.md` §19 |

Stage 14's acceptance harness exercises the real server and agent security path end to end on one host
(`PROJECT_STATUS.md` §16.4, `END_TO_END_ACCEPTANCE.md`):

| Test | Method | Result |
| --- | --- | --- |
| Fresh PKI per run, TLS listener verified by clients | `krida-server init` generates a new venue CA/leaf; agents pin `venue-ca.pem`; the harness calls the API with `curl.exe --cacert venue-ca.pem` (hostname verification enabled, revocation check disabled only on loopback with an ephemeral CA) | **Passed** |
| Single-use enrolment tokens | Five tokens issued through `POST /api/v1/enrollment-tokens`; five separate agent processes enrol once each; a second use is refused by the existing token tests | **Passed** |
| Operator credentials stay out of files and command lines | Owner password generated per run, sent via stdin/environment; the browser password is passed only through `KRIDA_E2E_PASSWORD`; no password is written to evidence, logs or process command lines | **Passed** |
| Harness secrets stay out of the repository | Agent data directories, PKI keys, cookies and tickets live only in the run work directory under `%TEMP%`; `no_credential_shaped_string_is_committed` scans all tracked files including `scripts/e2e/` | **Passed** |
| Dashboard session and live channel | The browser signs in through the login form, receives the session cookie and a single-use WebSocket ticket; `alert.created`/`alert.updated` frames arrive on the open socket without reload | **Passed** |
| Browser certificate verification | The test driver launches Edge/Chrome with `--ignore-certificate-errors` because the ephemeral venue CA is not installed in the test account's trust store | **Not tested** in the browser; agent pinning and `curl --cacert` verification **Passed** (documented harness caveat, D-060) |

Stage 15 added the release packaging/verification scripts and the commercial-readiness guides. No runtime
code changed, but the release scripts and documentation are part of the security boundary because a
tampered bundle or leaked credential in shipped docs would undermine every control above
(`PROJECT_STATUS.md` §17):

| Test | Method | Result |
| --- | --- | --- |
| Release bundle is built only from the expected clean tree | `build-release.ps1` refuses a dirty working tree without `-AllowDirty`, missing/forbidden inputs and a version mismatch before staging; `test-release-scripts.ps1` drives wrong-version and dirty-tree refusal | **Passed** |
| Release artefacts are deterministic | Two builds from the same tree to the same and to different output roots produce byte-identical zip SHA-256 values; fixed entry timestamps and sorted paths | **Passed** |
| Tampered bundles are rejected | `verify-release.ps1` and negative tests reject a modified file, an unlisted file, a missing file, a corrupt manifest, a forbidden `.key` file and a corrupt `.sha256` sidecar | **Passed** |
| No credentials or forbidden artefacts in release tooling, docs or bundles | AST parse of all release/deploy/package scripts; credential-shape scan over the Stage 15 docs and scripts; verifier rejects forbidden extensions/names, `.git`, private-key markers and cert/key/database/env/log files | **Passed** |
| Release review uses least-privilege steps and validates server-side access | Fresh extracted bundle, scratch PostgreSQL database, fresh PKI, release server over loopback TLS, bootstrap owner, login via cookie jar, unauthorised user administration refused (`401` unauthenticated, `403` manager), single-use enrolment token marked `used` after one real agent enrolled, backup sidecar written and restore verified | **Passed** (34/34 checks) |
| Elevated service/MSI and native PostgreSQL paths re-reviewed in Stage 15 | Session is unprivileged, WiX is not installed and no native PostgreSQL server exists on the review host; these paths remain grounded in the Stage 13 elevated evidence | **Blocked** - not re-executed in Stage 15 |

Post-1.0.0 CA rollover added the cross-signed venue CA procedure and its security tests
(`PROJECT_STATUS.md` §34):

| Test | Method | Result |
| --- | --- | --- |
| Overlap validates under both roots | `rollover_keeps_old_root_trust_while_new_root_also_validates` starts a loopback rustls listener with the rotated `server.pem`/`server.key` and makes real HTTPS requests with clients pinned to the old root and the new root; both return `200`, while a client pinned to an unrelated CA fails | **Passed** |
| Leaf renewal during overlap preserves both roots | `rotating_the_server_during_a_rollover_preserves_both_roots` runs `rotate_server` during rollover and asserts old/new-pinned handshakes both succeed with the cross-signed CA retained in `server.pem` | **Passed** |
| Retirement removes old-root trust | `retiring_the_rollover_removes_old_root_trust_and_keeps_new_root` asserts `server.pem` is leaf-only, `venue-ca-cross.pem` is gone, the new-root client gets `200` and the old-root client fails the handshake | **Passed** |
| Negative and recovery state | `a_second_ca_rotation_is_refused_until_the_first_is_retired`, `rollover_refuses_a_ca_key_that_does_not_match_the_certificate`, `recovery_helpers_refuse_malformed_or_mismatched_rollover_state`, `retire_refuses_a_server_chain_with_an_unknown_intermediate`, `retire_recovers_when_the_server_chain_is_already_leaf_only`, `ca_commands_refuse_missing_state` and `failed_staging_leaves_existing_files_untouched` assert refusal without modifying existing files, cleanup of staged files, and recovery of a partially completed retirement | **Passed** |
| Installed service ACL regrant for `rotate-ca`/`retire-ca` | Unprivileged session; library and foreground CLI commands were exercised, but the installed `KRIDAServer` service flow and `icacls` regrant step were not run elevated | **Blocked** |

Post-1.0.0 dependency upgrade to `sqlx` 0.9.1 changed the server's dynamic-SQL boundary and the
lockfile advisory state (`PROJECT_STATUS.md` §35, D-079):

| Test | Method | Result |
| --- | --- | --- |
| Dynamic SQL is an audited assertion, not raw interpolation | sqlx 0.9 refuses an owned `String` argument; the 15 assembled statements in `store.rs` and the schema create/drop helpers in the three integration test files wrap their text in `sqlx::AssertSqlSafe`. Every interpolated fragment is a `&'static str` from a select list, fixed predicate, `ORDER BY` chosen by a closed enum, or a test schema name; every caller value remains a bind parameter | **Passed** — compiled under `-D warnings`; the full integration suite exercises every path against PostgreSQL |
| Advisory gate | `cargo audit` resolves `libsqlite3-sys` 0.40.0, drops `rsa` from `Cargo.lock`, exits 0 with 0 vulnerabilities and one allowed `chrono` warning; `cargo deny check` exits 0 | **Passed** |
| Database behaviour is preserved | Migrations, engine, HTTP, security and doctest suites run against the real PostgreSQL container with `KRIDA_TEST_DATABASE_URL`; argon2 randomness is explicitly enabled via its `std` feature | **Passed** — 433 passed, 0 failed, 3 ignored |

Post-1.0.0 timestamp migration from `chrono` to `time` 0.3.55 removed the last advisory
(`PROJECT_STATUS.md` §36, D-080):

| Test | Method | Result |
| --- | --- | --- |
| Advisory and dependency closure | Both lockfiles and the compiled graph contain no `chrono`; `cargo tree -i chrono --target all --edges all` finds no package; `cargo audit` exits 0 with 0 vulnerabilities and 0 warnings; `deny.toml` has `ignore = []` and `cargo deny check` reports `advisories ok, bans ok, licenses ok, sources ok` | **Passed** |
| Wire format and serde preservation | `krida_core::timestamp` unit tests cover whole/fractional RFC 3339 UTC formatting, offset normalisation, invalid input rejection, filename stamps, backwards-clock elapsed helpers and required/optional serde fields; existing engine/HTTP tests verify events, health, sessions, alerts, CSV exports, cursors and live frames against PostgreSQL | **Passed** — 442 passed, 0 failed, 3 ignored |
| Certificate dates and scheduling | rcgen certificate validity construction uses `OffsetDateTime`/`date_time_ymd` and `time::Duration`; PKI tests and agent scheduler/link tests pass unchanged | **Passed** |

### 12.2 Still planned, after Stage 15

- Input fuzzing of device identity parsing and of every filter parameter (Stage 12).
- Agent impersonation sweep as a single test: missing, malformed, revoked and cross-PC credentials.
- Replay of enrolment tokens and event batches under load.
- A non-loopback TLS listener test covering hostname mismatch and an expired certificate (the wrong-CA
  refusal and plaintext refusal were verified on the installed service in Stage 13; the Stage 13 listener
  used `localhost`/`127.0.0.1` SANs over loopback).
- Concurrency sweeps for the register assignment and the second-live-session race.
- Real multi-machine LAN deployment and firewall/router testing; real-LAN transport measurement.
- An automated, unattended deployment verification path (the Stage 13 scripts require UAC elevation).
- Authenticode/code signing for release binaries and the MSI, and a signed update channel.
- A CI workflow (blocked: the push token lacks the `workflow` scope), which is where
  `cargo-audit`, `cargo-deny` and the source scans belong. Until then the scans run as part of
  `cargo test`, which is strictly weaker: a developer who does not run the suite does not run them.

---

## 13. Incident response

| Scenario | Immediate action | Follow-up |
| --- | --- | --- |
| Agent credential suspected compromised | Revoke the credential in the dashboard | Re-enrol; review that PC's events and the audit trail |
| Staff account compromised | Disable the account; revoke all its sessions | Review audit trail for actions taken under the account |
| Server host compromised | Isolate the host; preserve evidence | Treat all agent credentials as compromised; replace the CA, distribute the new root (or re-enrol the fleet) and revoke affected agent credentials |
| Vulnerability discovered | Assess exposure, prepare a fix | Follow the disclosure process below |

Every administrative security action is recorded in the audit log, which is the primary forensic record for the venue.

---

## 14. Vulnerability disclosure

KRIDA v1.0.0 is the current supported release and the support window is stated in
[SUPPORT.md](SUPPORT.md). Security reports are handled on a best-effort basis with a target of
acknowledging within **five business days**; no contractual response or resolution time applies unless
separately agreed in writing.

**Do not open a public issue for a security defect.** Report privately via GitHub Security Advisories:

    https://github.com/ToTheBlankWorld/KRIDA/security/advisories/new

Include the affected component and version, reproduction steps, and your impact assessment. Do not attach
real venue credentials, database dumps, `server.env`, `agent.toml`, `credential.bin` or private keys to a
report; redact them. Public disclosure is coordinated with the maintainers after a fix or mitigation is
available. There is no bug-bounty payment programme.

---

## 15. Accepted risks (current)

These are known and explicitly accepted for the current stage.

| Risk | Rationale | Revisit |
| --- | --- | --- |
| Administrative access to a gaming PC allows stopping the agent | Inherent to user-mode endpoint agents; tampering becomes an `agent_unresponsive` signal | S03, S12 |
| Single-venue data model | Matches the product; multi-tenant isolation is not assumed | v1.0.0 - documented as unsupported in `SUPPORT.md` |
| Agent update channel not yet implemented | Nothing claims to be updatable until S13 defines signed delivery. Stage 13 delivers an unsigned MSI with a SHA-256 sidecar; signed update delivery is still outstanding | v1.0.0 - documented in `SUPPORT.md`/`VERSIONING.md` |
| Unsigned agent MSI and operator-verified checksum | SmartScreen/Defender may warn until code signing is available; operators must verify the SHA-256 sidecar before installing. Signing is a release-readiness item, not a missing control inside the package. Stage 15 extends the same accepted risk to the release bundle zip/binaries (D-062) | v1.0.0 - documented in `SUPPORT.md`; revisit when signing is available |
| No hardware-backed key storage (TPM) for the agent secret | DPAPI machine scope protects against offline disk theft and the interactive user; TPM integration is a future hardening option | S12 |
| **Plain HTTP on loopback** | Allowed for development only. The listener refuses a non-loopback plaintext bind, so the plaintext case cannot reach the LAN by configuration | S05 — **closed** for LAN use |
| **The request limiter is in-process and per address** | One server per venue is the deployment unit, so a shared counter would be infrastructure the product does not have. It stops a single address flooding any class; it cannot see a caller that rotates addresses, and it resets on restart. The per-email throttle (below) is the per-account control | S12 — re-examine if a multi-node deployment appears |
| **The login throttle is per-email and in-process** | It stops one account being brute-forced from one server process. It does not stop distributed guessing across many accounts, and it resets on restart | S12 |
| **Lockout is capped at one hour** | A constant backoff would let an attacker make one guess per window forever, so the wait doubles with each refused attempt: 15 min, 30, 60, then held at the cap. The cap exists because the counter is in memory: an operator locked out for hours would have no recovery short of waiting, and an attacker who can restart the server clears it anyway. A restart being a recovery path is why the cap costs nothing | S12 |
| **Session rows never expire from the table** | `expires_at` is enforced on every request, so an expired session cannot be used. Nothing deletes the rows yet, so the table grows without bound — a housekeeping gap, not an access-control one | S12 |
