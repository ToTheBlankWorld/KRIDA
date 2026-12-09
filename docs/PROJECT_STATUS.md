# KRIDA — Project Status

| Field | Value |
| --- | --- |
| As of | 2026-12-08 |
| Completed stages | **00, 01, 04** |
| In progress | none — Stage 04 is complete and Stage 02 is next |
| Product readiness | Not production-ready. The server works; there is no agent and no dashboard. |
| Latest commit | run `git log -1 --format="%h %s"` — this line is not kept in sync |
| Repository | https://github.com/ToTheBlankWorld/KRIDA |

---

## 1. Stage progress

| Stage | Name | Status | Notes |
| --- | --- | --- | --- |
| 00 | Repository and Engineering Foundation | **Complete** | §3 |
| 01 | Shared Foundation and Domain Contracts | **Complete** | `krida-core`: identities, devices, events, protocol, RBAC, errors |
| 02 | Windows Device Detection Engine | Not started | Highest-risk stage; next |
| 03 | Windows Client Agent Service | Not started | |
| 04 | Central Server Foundation | **Complete** | §4 |
| 05 | Secure Agent Transport and Provisioning | Partially implemented | Enrolment, credentials, heartbeat, idempotent ingestion and revocation are in and tested (§4.3). **TLS and venue PKI are not** |
| 06 | Alert and Event Engine | Partially implemented | Removal, repeat and offline rules with dedupe and auto-resolve. Remaining rules and dashboard-side notification are pending |
| 07–15 | Dashboard, health UI, sessions, hardening, performance, packaging, demonstration, readiness | Not started | |

Stages are listed by the order in the roadmap, which places the server before the agent transport
(DECISIONS, sequencing note). 04 was therefore built before 02, and 05/06 were pulled forward only as far
as the server half — the half that can be verified without an agent.

---

## 2. What exists today

| Component | State |
| --- | --- |
| `krida-core` | Complete domain contracts: UUIDv7 identifiers, device identity tiers, event taxonomy and validation, wire DTOs, RBAC permission matrix, error catalogue. 49 unit tests |
| `krida-server` | Axum + sqlx + PostgreSQL. Authentication, RBAC, audit log, fleet read APIs, agent enrolment, heartbeat, idempotent ingestion, three alert rules, offline sweep, health endpoints |
| `krida-agent` | **Does not exist.** No Windows code has been written or tested |
| `web/` | **Does not exist** |
| Database | Two migrations apply cleanly from empty to a working schema |
| Deployment | A development-compose file. No installer, no release artefact |

---

## 3. Stage 00 and 01 verification

Stage 00 established the repository, toolchain pin, lint baseline and documentation set; Stage 01 built
`krida-core`. Both gates were run locally and passed. Their detail is unchanged from the Stage 01 report
and is not repeated here.

---

## 4. Stage 04 verification results

Executed on the reference environment: Windows 11 (10.0.26300), Rust 1.100.1, `x86_64-pc-windows-msvc`,
MSVC 14.44, PostgreSQL 16-alpine in Docker on loopback.

### 4.1 Quality gate

| Check | Command | Result |
| --- | --- | --- |
| Formatting | `cargo fmt --all -- --check` | **Passed** |
| Linting | `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** |
| Tests | `cargo test --workspace --features krida-server/integration` | **Passed** — 49 core + 19 server unit + 4 engine + 10 HTTP + 1 doctest, 0 failed |
| Build (release) | `cargo build --workspace --release` | **Passed** |
| Dependency advisories | `cargo audit` | **Passed** — 0 vulnerabilities |

The 14 integration tests create and drop a real schema each; a run against a missing database would
report them as skipped, and the gate always supplies `KRIDA_TEST_DATABASE_URL` so that cannot happen
silently.

### 4.2 Functional and security tests

Beyond the automated suite, an end-to-end script (`scripts/smoke/functional-smoke.ps1`) drives a live
server through 14 steps and a second script (`security-probes.ps1`) probes the security-specific paths.

| Area | What was exercised | Status |
| --- | --- | --- |
| Auth | Login, `httponly` cookie, `/me`, logout, unknown-user vs wrong-password equality | **Passed** |
| Authorisation | Every route without a session → 401; cross-site POST → 401; viewer role cannot mutate; deactivated operator loses access immediately | **Passed** |
| Enrolment | Single-use token, replay rejected (401), expired token rejected | **Passed** |
| Agent scope | A valid credential posting events for another `pc_id` → 403 | **Passed** |
| Idempotency | Replaying a batch inserts nothing new and reports `duplicates` | **Passed** |
| Alerting | Peripheral removal → `peripheral_removed` alert; repeat removals collapse to one; reconnect resolves it | **Passed** |
| Offline | Silence past the grace period → one `pc_offline` alert per transition | **Passed** |
| Audit | Direct `UPDATE` and `DELETE` on `audit_log` rejected by the database trigger | **Passed** |
| Malformed input | Bad JSON → `malformed_payload` in the standard envelope; unsupported protocol → 400 | **Passed** |
| Login throttle | Sixth consecutive failure → 429 with `Retry-After: 899`; each further refused attempt doubles the wait to a one-hour cap | **Passed** |
| Cross-PC write | A well-formed foreign `pc_id` → 403 from the agent scope check | **Passed** |
| Headers | `X-Content-Type-Options`, `X-Frame-Options`, `Referrer-Policy` present | **Passed** |
| TLS | Not implemented — nothing to test | **Not implemented** |

### 4.3 Performance

Server-side only, release build, single machine, loopback, no TLS. Method and caveats in
[TESTING_STRATEGY.md §5.5](TESTING_STRATEGY.md). Headline: 54 000 req/s on `/healthz`, ~2 000 req/s on
authenticated read endpoints, 2 347 events/s of 50-event batches, 388 heartbeat req/s at 5 ms mean.

**The 5 ms heartbeat floor is an open item**, not a satisfied criterion: it is unexplained and does not
move with the credential index.

### 4.3.1 Defects found in the test scripts themselves

A test that passes for the wrong reason is worse than a missing test, because it asserts
coverage that does not exist. Reviewing the scripts against the server after the figures above
found four:

| Script | What it asserted | What it actually proved | Fix |
| --- | --- | --- | --- |
| `functional-smoke.ps1` step 13 | `foreign pc_id -> 400` was counted as a pass | Nothing. The foreign id was a UUIDv4, so shape validation refused it before the scope check ran. The cross-PC write check was never reached | Well-formed UUIDv7 and accept **only** 403 |
| `functional-smoke.ps1` step 13 | The id came from a single-quoted string containing `$run`, so it was literal | The batch carried a malformed `event_id`, which was rejected for shape, not scope | Build the body as a here-string and substitute explicitly |
| `security-probes.ps1` throttle | `TEST login lockout ... -> blocked_at=N` — a number, never compared to anything | Nothing. A run that printed `blocked_at=1` (already throttled from an earlier run) looked identical to a successful lockout | Fresh probe account per run; PASS/FAIL asserted |
| `security-probes.ps1` cross-site and headers | Printed the observed values as `TEST ...` | Nothing. No expectation was encoded, so any value passed | Asserted against the expected status and header set |

The throttle probe also used `owner@krida.local`, so running the security probes locked the
owner account out of the next functional run. Probing a disposable account removes that coupling
and stops the two scripts from interfering with each other.

### 4.4 Defects found by testing and fixed

Recorded because each one would have shipped silently:

1. **Repeat-removal alerting never fired.** `make_interval(mins => $2)` was bound as `f64`, so every call
   failed with `function make_interval(mins => double precision) does not exist`. The handler logged the
   error to a `warn!` line and returned success, so the API looked healthy while the rule was dead on
   arrival. Bound as `i32`.
2. **A partially invalid batch could be half-written.** Per-event validation ran inside the write loop,
   so events before the bad one were already committed. The whole batch is now validated before any
   write.
3. **Rejected requests refreshed liveness.** `AgentAuth` wrote `last_seen_at` during extraction, before
   the body was validated, so a client sending only garbage kept its PC online and every rejected request
   cost a write. The write moved into the handlers (DECISIONS D-015).
4. **Authentication did a sequential scan.** `pcs.credential_hash` had no index, and that lookup runs on
   every agent request. Migration `0002` adds it (DECISIONS D-015).

---

## 5. Known limitations

1. **No agent.** Nothing in this repository observes a real Windows machine. Every device-detection claim
   in the brief is unverified; the highest-risk stage is untouched.
2. **No dashboard.** The API is the only interface.
3. **No TLS.** The server listens on plain HTTP. Correct for loopback development, unacceptable on a LAN,
   and the reason the listener defaults to `127.0.0.1`.
4. **Heartbeat latency floor unexplained** (~5 ms; §4.3).
5. **Alert rules are incomplete** — three of the designed set. Severity escalation, repeated-offline
   suppression and notification delivery are not built.
6. **No rate limiting beyond the login throttle.** A per-IP and per-credential limiter is scheduled for
   Stage 11 and is a genuine gap for anything reachable from the LAN.
7. **No request body size cap** on the agent event endpoint beyond the framework default.
8. **Single-venue.** The schema has no venue dimension yet; multi-venue is a Stage 12+ question.
9. **CI is still not running on GitHub** — the workflow file needs the `workflow` scope to push. The gate
   has run locally and passed; that is a weaker claim than a green pipeline and is stated as such.
10. **`cargo deny` not yet run against the grown dependency tree** — see §6.

---

## 6. Open items carried forward

| Item | Severity | Target |
| --- | --- | --- |
| TLS termination and venue PKI | High — blocks LAN deployment | 05 |
| Rate limiting on agent and operator routes | High | 11 |
| Request size limits on ingestion | Medium | 11 |
| Heartbeat latency investigation | Low (capacity is sufficient) | 12 |
| Remaining alert rules | Medium | 06 |
| Agent device detection | Highest | 02 |
| CI on GitHub | Medium | as soon as credentials allow |
| `cargo deny check` after dependency growth | Medium | next gate |

---

## 7. Next recommended task

**Stage 02 — Windows Device Detection Engine.** The highest-risk, highest-value stage, and the one that
decides whether KRIDA's core promise is achievable: reliably telling a removed peripheral from a
momentary report gap, without polling CPU into the ground. Everything downstream assumes this works.

The server can now accept what the agent produces, so the agent can be tested against a real peer from
its first day.

---

## 8. How this document is maintained

Updated at the end of every stage, before the stage report is written. A claim appears here only after
the corresponding check has actually run. When a claim can no longer be reproduced, it is removed or
downgraded rather than left standing.
