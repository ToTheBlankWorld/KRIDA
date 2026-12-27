# KRIDA — Project Status

| Field | Value |
| --- | --- |
| As of | 2026-12-27 |
| Completed stages | **00, 01, 02, 03, 04, 05, 06, 07, 08, 09, 10, 11, 12, 13, 14, 15** |
| In progress | none - Stage 15 is complete except for the blocked and not-tested items listed in §17.7; the post-1.0.0 dashboard UI refresh and accessibility audit are recorded in §22, static asset compression in §23, the post-1.0.0 open-item programme through session-scoped alert severity in §33, cross-signed venue CA rollover in §34, the sqlx 0.9.1 dependency upgrade in §35, the `chrono` → `time` timestamp migration in §36, the inventory bulk CSV import/export in §37, single-transaction batch ingestion in §38, the per-batch latency distribution under load in §39, the one-hour idle agent CPU window in §40, the two-hour mixed and idle soak in §41, the "arcade after dark" dashboard restyle in §42, the "signal room" dashboard restyle in §43 and the "ledger desk" dashboard restyle in §44, the opening/loading motion system in §45, and the "floor control" dashboard identity in §46, the React + Node.js Webpack/Jest + shadcn/ui frontend toolchain migration in §47, the skeleton loading states in §48, the Glisse + Liquid Glass UI glass interface layer in §49, the complete Glisse + Liquid Glass UI component adoption in §50, the "Night Broadcast" redesign and Liquid Glass v4 integration in §51–§52 (D-095, D-096, superseded in part by D-097), and the blue palette, ASCII Field backdrop, Geist typography and universal Liquid Glass control pass in §53 (D-097), and the Aceternity-style collapsible sidebar with no horizontal rail scroll in §54 (D-098) |
| Product readiness | **v1.0.0 released under stated limitations; not fully production-ready across all claimed domains.** A venue owner can sign in, see the fleet, work the alert queue, watch alerts arrive over TLS, operate an asset register (with atomic CSV import and filtered, capped CSV export), read history (health trends, event search, the audit trail, CSV export) and run customer sessions with a configurable disconnection policy; every route states and enforces its own access, every request class has a budget and every body a cap; the real agent binary has been driven at 10-100 simulated PCs with recovery drills passing without event loss, and the release TLS loopback load path now reports a per-batch latency distribution (30 s runs at 10 / 50 / 100 agents: p50 19.2 / 13.3 / 14.3 ms, p95 48.6 / 39.9 / 63.5 ms, zero failures; 60 s 100-agent confirmation: p50 11.5 ms, p95 32.3 ms), and a full-hour idle release console agent measured 0.471 % mean of one core against the 0.5 % budget (real-LAN transport remains untested), and a two-hour 30-agent mixed soak alongside a concurrent idle agent delivered 108 146 events exactly once with 0 failures/duplicates/dropped, p95 accepted-batch round trip 42.5 ms, server peak working set 28.70 MiB and idle-agent peak working set 23.76 MiB (a small slow post-warm-up server working-set drift is disclosed; month-long stability remains untested). Stage 13 added a WiX MSI for the Windows agent and service-hosted server deployment scripts with PKI reuse, ACL-protected configuration, backup/restore and port/firewall verification, all exercised elevated on Windows. Stage 14 added a reproducible 13-step acceptance harness (`scripts/e2e/`) and executed the product-brief scenario against the release server, five separate agent runtimes with scripted peripherals, a real Edge/Chrome browser and a scratch PostgreSQL database, recording timestamps, checks and screenshots. Stage 15 added the administrator/installation/troubleshooting guides, versioning policy, demo environment, support expectations, design-only mobile architecture, deterministic release bundle with manifest and SHA-256 checksums (`scripts/release/`), and the tagged **v1.0.0** release; the documentation review ran against a fresh unprivileged release-bundle deployment, while elevated service/MSI re-review and native PostgreSQL backup/restore were **Blocked** and remain grounded in Stage 13 evidence. Release packages are unsigned, no physical five-PC venue LAN or physical USB removal has been exercised, Firefox/WebKit/NVDA/TalkBack are not installed on the reference host, and the v1.0.0 MSI was not rebuilt (WiX unavailable). |
| Latest commit | run `git log -1 --format="%h %s"` — this line is not kept in sync |
| Repository | https://github.com/ToTheBlankWorld/KRIDA |

---

## 1. Stage progress

| Stage | Name | Status | Notes |
| --- | --- | --- | --- |
| 00 | Repository and Engineering Foundation | **Complete** | §3 |
| 01 | Shared Foundation and Domain Contracts | **Complete** | `krida-core`: identities, devices, events, protocol, RBAC, errors |
| 02 | Windows Device Detection Engine | **Complete** with stated limitations | Detection engine only. §5 |
| 03 | Windows Client Agent Service | **Complete** with stated limitations | Service host, durable outbox, live reload, health sampling, redacted logs. §6 |
| 04 | Central Server Foundation | **Complete** | §4 |
| 05 | Secure Agent Transport and Provisioning | **Complete** with stated limitations | Venue PKI and TLS with pinned server identity, sealed agent credentials, rotation, revocation, heartbeat and duplicate-free offline drain, verified end to end on hardware. §7 |
| 06 | Alert and Event Engine | **Complete** with stated limitations | All six rules seeded as data in `alert_rules`, verification windows, hub correlation, repetition counting, moved-device detection, offline detection, lifecycle with a required reason, event history with keyset pagination, audit for every alert action. §8 |
| 07 | Owner Dashboard Foundation | **Complete** with stated limitations | Vite/React SPA served same-origin, login and session, shell, overview, alert queue and detail with acknowledge/resolve, fleet, PC detail, events, read-only rules, audit, ticketed live channel, CSP by content type, bundle budget. §9 |
| 08 | Fleet and Peripheral Monitoring UI | **Complete** with stated limitations | Server-driven search, filter, sort and paging for the fleet, the alert queue and a new asset register; peripheral registration, assignment, retirement and restore; PC detail lists what the register says belongs to it; ticketed `fleet.changed` refresh; the inventory serial lookup got its own partial index after the measurement caught a per-row scan. §10 |
| 09 | PC Health, Event History and Audit UI | **Complete** with stated limitations | Heartbeat-carried health samples with server-side bucketing and gap-preserving charts, event search with a payload drawer, the audit trail behind `view_audit`, CSV export gated by `export_data` and hardened against spreadsheet formulas, configurable retention asserted in every response. Bundle at 198.8 of 200 KiB. §11 |
| 10 | Session Management and Disconnection Policy | **Complete** with stated limitations | Customer sessions with a database-enforced one-live-per-PC rule, the desk check taken from the asset register, `ManageSessions`, session-aware alerts, the opt-in disconnection policy evaluated by a pure function in the sweep with the heartbeat notice, and a session board plus settings screen. The toast dependency was replaced with an in-repo notifier to reclaim bundle space (D-051). §12 |
| 11 | Security Hardening | **Complete** with stated limitations | One declared route catalogue enforced before body parsing, a per-address token-bucket limiter (login/agent/API), a 512 KiB body cap refused with `413`, HSTS only on a TLS listener, query strings kept out of logs, and two source scans (catalogue drift, credential shapes) running as tests. §13 |
| 12 | Performance and Reliability | **Complete** with stated limitations | Multi-agent simulator inside the real agent binary (D-055), load levels at 10/30/50/100 simulated PCs over TLS, server-kill and PostgreSQL-restart drills with zero event loss, lost-acknowledgement replay test, 10-minute soak and a shorter idle-agent window. §14 |
| 13 | Installer and Deployment | **Complete** with stated limitations | WiX MSI for the agent (install/uninstall preserved config verified elevated), `KRIDAServer` LocalService service host reading ACL-protected `server.env` with rolling logs, deployment/uninstall scripts and firewall/port verifier, backup/restore verified on fresh databases, LAN naming and certificate guidance. §15 |
| 14 | End-to-End Demonstration | **Complete** with stated limitations | Reproducible 13-step acceptance harness under `scripts/e2e/`; executed against release server, five real agent runtimes with scripted peripherals, Edge and Chrome browsers, and a scratch database. Evidence, timestamps and deviations in `END_TO_END_ACCEPTANCE.md` and §16 |
| 15 | Commercial Readiness | **Complete** with stated limitations | Administrator/installation/troubleshooting guides, versioning/upgrade policy, demo environment, support expectations, design-only mobile architecture; deterministic release bundle with manifest and SHA-256 checksums; v1.0.0 tag. Documentation reviewed on a fresh unprivileged release-bundle deployment (34/34 checks); elevated/MSI/native-PostgreSQL re-review **Blocked**; v1.0.0 MSI not rebuilt. §17 |

Stages are listed by the order in the roadmap, which places the server before the agent transport
(DECISIONS, sequencing note). 04 was therefore built before 02, and 05/06 were pulled forward only as far
as the server half — the half that can be verified without an agent.

---

## 2. What exists today

| Component | State |
| --- | --- |
| `krida-core` | Complete domain contracts: UUIDv7 identifiers, device identity tiers, event taxonomy and validation, wire DTOs, RBAC permission matrix, error catalogue. Stage 02 added device classification, the inventory model and the presence state machine; Stage 06 added `PeripheralMoved`, plus `code`/`from_code` round-trips for every alert kind, state, severity and event kind; Stage 08 added the asset register domain (`asset.rs`); Stage 09 added the optional `HealthSample` on the heartbeat; Stage 10 added `session.rs` (the customer session, its end reasons, the desk-check states and `evaluate`, the pure policy function), the three session alert kinds, `ManageSessions` and the heartbeat's optional session notice. Post-1.0.0 session-scoped severity added `default_session_severity` with its defaults (D-077). Post-1.0.0 timestamps moved from `chrono` to `time` 0.3.55 through the central `timestamp` helper (`format`, `parse`, `now`, `filename_stamp`, `elapsed` and serde adapters; D-080). 134 unit tests |
| `krida-server` | Axum + sqlx 0.9.1 + PostgreSQL over TLS (venue CA through `krida-server init`, `bind_rustls`, plaintext refused on a LAN address). Authentication, RBAC, audit log, fleet read APIs, agent enrolment, heartbeat, idempotent ingestion, credential rotation and revocation. Stage 06 added the rule-driven alert engine (`alerts.rs`), the maintenance sweep, alert detail and lifecycle endpoints with a required reason, rule configuration, and paged event history. Stage 07 added the ticketed live hub (`live.rs`), the dashboard-serving static handler (`routes/web.rs`) and a content-type-aware CSP. Stage 08 added shared paging (`paging.rs`), the asset register service with audit (`assets.rs`), the inventory routes, paged fleet and alert lists, and `fleet.changed` on the hub. Stage 09 added `routes/history.rs` (bucketed health series, audit trail and its export), rewrote `routes/events.rs` around one validated query shared by the page and the CSV export, added `host_samples` with `ON CONFLICT DO NOTHING` ingestion, and taught the sweep to purge history. Stage 10 added `sessions.rs` (start, extend, end, the desk check, the heartbeat notice and the policy sweep) with `routes/sessions.rs` and `routes/settings.rs`, migration `0008` (sessions, its partial unique index, `session_equipment`, one-row `venue_settings`, `alerts.session_id`), `ManageSessions`, and `export_limit` on both list envelopes. Stage 11 added `routes/catalogue.rs` (45 declared routes and the access each needs, enforced in the authentication extractor before any body is parsed), `ratelimit.rs` (per-address token buckets for login, agent and API), a 512 KiB body cap refused as `413`, the redacted request span, state-aware HSTS, and `tests/security.rs` (catalogue drift, credential and log-field scans). Stage 13 added `service_host.rs` (`service install|uninstall|start|stop|status|run`, `NT AUTHORITY\LocalService`, failure actions, `startup-error.log`), `Config::from_file` for `%ProgramData%\KRIDA-Server\server.env`, daily rolling logs via `KRIDA_LOG_DIR` (`tracing-appender`), CA-fingerprint-corrected PKI and `rotate-server`. Post-1.0.0 migration `0009` added dual rule severities, and alert creation now links the live customer session and audits it (D-077). Post-1.0.0 `rotate-ca`/`retire-ca` replace the venue CA with a cross-signed overlap and staged file replacement, and `rotate-server` preserves the rollover chain during the overlap (D-078). Post-1.0.0 the server upgraded to sqlx 0.9.1, wrapping assembled static-fragment statements in `sqlx::AssertSqlSafe` and clearing the two lockfile advisories (D-079, §35); timestamps then migrated from `chrono` to `time` 0.3.55 with no change to the UTC RFC 3339 wire format or database columns (D-080, §36). Post-1.0.0 the asset register gained a filtered, formula-guarded, 20 000-row CSV export and an atomic RFC 4180 CSV import (`inventory_csv.rs`, `CsvBody`, transaction + `assets.import` audit; D-081, §37). Post-1.0.0 ingestion persists each validated event batch in one set-based transaction (`store::ingest_event_batch`: one liveness update, one device upsert per stable key, one set-based event insert, post-commit alerts only for stored events; D-082, §38). 118 unit tests (2 ignored), 19 engine, 67 HTTP, 1 ignored ingestion measurement, 5 security and 1 migration integration test |
| `krida-agent` | Windows service with an authenticated link: `transport` (pinned-CA HTTPS client, backoff), `credential` (DPAPI-sealed file with a restricted ACL), `link` (the `Disabled`/`Unenrolled`/`Online`/`Rejected` state machine), `platform::DeviceSource` with a SetupAPI/Configuration Manager implementation and a scripted mock, `inventory::assemble`, `monitor::Monitor`, `presence`, plus `config`, `outbox` (redb), `health`, `logging` and `service`. Stage 12 added the `simulate` subcommand and `simulator` module (N real runtimes with mock devices, per-PC data directory, token, machine name and loopback source address), optional `server.machine_name` and `server.local_address` config fields, and a lost-acknowledgement replay test. Stage 13 added a WiX MSI (`deploy/windows/agent/KridaAgent.wxs`) built by `scripts/package/build-agent-msi.ps1` that installs the binary, registers `KRIDAAgent`, seeds `agent.toml` non-destructively and preserves it on uninstall. Post-1.0.0 §39 added the bounded `latency` histogram used by `link` and merged by `simulator`/`run-load.ps1`. 125 unit tests and 1 dropped-TCP integration test, 1 ignored |
| `web/` | React 19 + TypeScript SPA built with Webpack 5 (Node.js) and shadcn/ui, served by the server from `web/dist`. Login/session/logout, app shell, overview, alert queue and detail with acknowledge/resolve, fleet, PC detail, events, read-only rules, audit, 404. Stage 08 replaced the client-side tables with server-driven paging, filtering and sorting whose state lives in the URL, and added the inventory screen with register/edit/assign/retire dialogs, the PC-detail register panel and `fleet.changed` invalidation. Stage 09 added the PC-detail health panel (three SVG series with server-bucketed ranges and visible gaps), event search with a payload drawer and CSV export, and the audit screen with paging, search, export and a retention note. Stage 10 added the session board (`/sessions`: state/PC/search filters, start/extend/end dialogs, a detail drawer with the desk check and the session's alerts), the PC-detail session card, the settings screen (`/settings`: the disconnection policy and editable alert rules) and the audit screen's date range; `/rules` now redirects there. Ticketed reconnecting socket that invalidates the query cache; every response parsed through Zod. Post-1.0.0 the settings rules table and dialog expose both outside-session and in-session severities (D-077), and the inventory screen adds filtered CSV export plus a strict-UTF-8 import dialog with template download and an over-cap warning (D-081). Post-1.0.0 §49 added Glisse 1.0.2 and Liquid Glass UI surfaces (D-093), §50 completed both libraries' controls (D-094), §51 replaced them with the "Night Broadcast" system (D-095), §52 re-adopted Liquid Glass UI v4 components (D-096), and §53 delivered the final owner-directed pass: black-and-blue dark / white-and-blue light palette, **Geist Variable + Geist Mono** typography, the vendored Opensource UI **ASCII Field** backdrop on login and boot loader (replacing the CSS grid; dependency `motion`), and Liquid Glass material on every button (`Button`/`LinkButton` rebuilt on `GlassLayer`), select (`GlassSelect` in every filter and form), dropdown/menu (`GlassDropdownMenu`/`GlassMenu`), popover (`GlassPopover`), switch, toast (`GlassToaster`) and tab bar (sidebar and mobile dock travelling `GlassLens`, `GlassTabs`, `GlassTabBar`) (D-097); D-098 replaced the inset glass track with an Aceternity-style collapsible sidebar (72 px icon rail resting, 256 px on hover/focus) and removed its horizontal scrollbar. 17 Jest suites / 164 tests; gated typecheck, lint, Webpack build and bundle budget (JS 563.2 KiB / 640, CSS 25.6 KiB / 28, entry 379.5 KiB / 410 gzip) |
| Database | Nine migrations apply cleanly from empty to a working schema |
| Performance harness | `scripts/perf/`: token provisioning, load-level runner with per-second resource sampling, recovery drills (server kill, database restart) and idle-agent sampler. Results and method in [PERFORMANCE.md](PERFORMANCE.md) |
| Deployment | `docs/INSTALLATION.md`, `docs/ADMINISTRATION.md`, `docs/TROUBLESHOOTING.md`, `docs/DEPLOYMENT.md`; `deploy/windows/agent/KridaAgent.wxs` + `scripts/package/build-agent-msi.ps1` (WiX 3.14 MSI, unsigned); `scripts/deploy/` install/uninstall server, deployment test, port/firewall verifier, database backup/restore. Development compose remains for local work |
| Release | `scripts/release/build-release.ps1` (deterministic bundle/zip/manifest/SHA256SUMS/`.sha256`), `verify-release.ps1` (bundle/zip verification), `test-release-scripts.ps1` (positive/determinism/negative suite); `docs/RELEASES.md`, `docs/releases/v1.0.0.md`, `docs/VERSIONING.md`, `docs/DEMO_ENVIRONMENT.md`, `docs/SUPPORT.md`, `docs/MOBILE_ARCHITECTURE.md` (design only); `/dist/` git-ignored, bundles attached to the `v1.0.0` tag/release |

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
| Dependency advisories | `cargo audit` | **Passed at the time** — 0 vulnerabilities. The advisory database later gained two entries that reached `Cargo.lock` but not the compiled graph; both were cleared post-1.0.0 in §35 (state below and in §35) |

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

## 5. Stage 02 verification results

Executed on the reference environment: Windows 11 (10.0.26300), Rust 1.100.1, `x86_64-pc-windows-msvc`,
MSVC 14.44, Intel Xeon E-2146G, 12 logical CPUs. PostgreSQL 16-alpine in Docker on loopback for the
integration tests. The machine was administered remotely; no cable was pulled (see §5.4).

### 5.1 Quality gate

| Check | Command | Result |
| --- | --- | --- |
| Formatting | `cargo fmt --all -- --check` | **Passed** |
| Linting | `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** |
| Tests | `cargo test --workspace --features krida-server/integration` | **Passed** — 28 agent + 93 core + 27 server unit + 4 engine + 10 HTTP + 1 doctest, 0 failed |
| Build (release) | `cargo build --workspace --release` | **Passed** |
| Dependency advisories | `cargo audit` | **Failed** — 2 vulnerabilities, 1 warning; none of the two vulnerable crates is in the compiled graph (§5.2) |

### 5.2 Dependency advisories — gate failed at Stage 02, closed post-1.0.0 (§35 and §36)

*Historical record (superseded by §35 and §36).* The post-1.0.0 `sqlx` 0.9.1 upgrade cleared both
vulnerabilities, and the `chrono` → `time` migration in §36 removed the reviewed unmaintained warning:
`cargo audit` now exits 0 with 0 vulnerabilities and 0 warnings and `deny.toml` has no advisory
ignores. The original Stage 02 gate result is preserved below.

`cargo audit` (cargo-audit 0.23.0) reported two vulnerabilities and one `unmaintained` warning:

| Crate | Advisory | Why it is in `Cargo.lock` | In a KRIDA build? |
| --- | --- | --- | --- |
| `libsqlite3-sys` 0.30.1 | RUSTSEC-2026-0459 | Optional `sqlx-sqlite` backend; the server enables only `postgres` | **No** — `cargo tree -i libsqlite3-sys` and `cargo tree --target all` find nothing |
| `rsa` 0.9.10 | RUSTSEC-2023-0071 (Marvin) | Optional `sqlx-mysql` backend | **No** — same check |
| `chrono` 0.4.45 | RUSTSEC-2026-0543, unmaintained | Timestamps in `krida-core` and the server | **Yes**, no fixed release exists |

Both vulnerabilities were already in the lockfile at `0ccfa73` — confirmed by running `cargo audit --file`
against that commit's lockfile, which reports the same two — so this stage introduced neither. The
`libsqlite3-sys` entry was published to the advisory database on 2026-10-30, after the Stage 04 gate ran.

The fix path is `sqlx` 0.8.6 → 0.9.1, which resolves both (`libsqlite3-sys >=0.30.1, <0.41`,
`rsa ^0.10.0-rc.18`). That is a breaking upgrade of the server's data layer and belongs to a Stage 04
follow-up; doing it inside a device-detection stage would put an untested data-layer migration in a
commit whose report is about hardware. The gate is therefore reported as **failed**, with the
reachability analysis above, and the item is carried in §12.

`serde` was bumped 1.0.229 → 1.0.230 in this stage, which removed three `yanked` warnings.

### 5.3 Functional tests

The suite exercises the engine without Windows (mock source), and the probe exercises it on the real
machine. The split matters: a mock proves the pipeline, never the driver-facing behaviour.

| Area | What was exercised | Status |
| --- | --- | --- |
| Classification | Driver class, hardware id, compatible id, description and service signals; strongest signal wins; infrastructure enumerators, root hubs and host controllers rejected | **Passed** — 93 core tests |
| Inventory assembly | Composite families folded to one row, hub children kept separate, receiver collections suppressed, `examined`/`dropped` counts reported | **Passed** — 13 assembly tests |
| Identity | Tier order serial → topology → instance → hardware; serial read from the instance identifier; port-derived and placeholder serials rejected; key stable across a port change when a serial exists | **Passed** — unit tests for both identifier shapes |
| Presence | `ARRIVAL_SETTLE`, `REMOVAL_SETTLE`, `SILENT_DISAPPEARANCE_GRACE`; cancelling a pending removal; return after an announced removal; parent removal suppressing children; backwards clock; re-enumeration | **Passed** — 18 state-machine tests, no sleeping |
| Monitor loop | Notification batch → one enumeration; bounded batch size; drop counter carried on the snapshot; resync interval | **Passed** — mock-driven |
| Real enumeration | 163–169 raw nodes on the reference PC → 4 peripherals, 155–157 infrastructure nodes dropped | **Passed** — see §5.4 |
| Notification registration | Two subscriptions: device instances and device interfaces for all classes; `CM_Register_Notification` returns `CR_SUCCESS` for both and delivers callbacks | **Passed** — callbacks observed on the reference PC (D-022) |
| Notification → re-enumeration | A delivered notification is counted (`notifications: N`) and causes a fresh enumeration in the same iteration | **Passed** — `resync: 3 peripherals` immediately after a removal, hardware run in §5.4 |
| Removal notification | A removal is delivered and classified as `notified` | **Passed** — `DEVICEINTERFACEREMOVAL` for `Disable` and `Remove`; `DEVICEINSTANCEREMOVED` itself was never observed on this hardware (D-022) |
| Removal decision on hardware | The monitor announces the removal after `REMOVAL_SETTLE` and the return after `ARRIVAL_SETTLE` | **Passed** — `removed serial:… (notified)`, then `arrived serial:…`, §5.4 |
| A disabled device is not a loss | A device that is disabled but still enumerated produces notifications and no presence decision | **Passed** — 2 removals delivered, inventory stayed at 4, nothing announced |
| Physical unplug / replug / port change | Observed on hardware | **Not tested** — needs a cable |

### 5.4 Hardware evidence

`cargo run -p krida-agent --example probe --release` on the reference machine, watching for 120 s while
the internal card reader was deleted with `pnputil /remove-device` and restored by
`pnputil /scan-devices`. Serial numbers are truncated and the per-device `instance` lines omitted;
every other line is unedited. The four rows are the Dell mouse and keyboard, the Brio webcam and the
Realtek card reader:

```text
source: windows-setupapi
raw nodes: 169 (enumerated in 208.0 ms)
dropped notifications: 0
peripherals: 4 (infrastructure dropped: 157, assembled in 0.33 ms)
  serial:2621…B8           serial         Webcam         present=true receiver=false parent=- name=Microsoft Brio 100
  serial:2820…4000         serial         Storage        present=true receiver=false parent=- name=Realtek Semiconductor Corp. USB3.0-CRW
  topology:PCIROOT(0)#PCI(1400)#USBROOT(0)#USB(6) topology  Mouse  present=true receiver=false parent=- name=Microsoft HID-compliant mouse
  topology:PCIROOT(0)#PCI(1400)#USBROOT(0)#USB(8) topology  Keyboard  present=true receiver=false parent=- name=(Standard keyboards) HID Keyboard Device
warm enumeration: 186.3 ms (best of 3)
watching 120 s for presence decisions (plug, unplug or disable something)...
  arrived serial:2621…B8 (Webcam)
  arrived serial:2820…4000 (Storage)
  arrived topology:PCIROOT(0)#PCI(1400)#USBROOT(0)#USB(6) (Mouse)
  arrived topology:PCIROOT(0)#PCI(1400)#USBROOT(0)#USB(8) (Keyboard)
  resync: 4 peripherals
  notifications: 2
  resync: 3 peripherals
  removed serial:2820…4000 (notified)
  notifications: 4
  resync: 4 peripherals
  arrived serial:2820…4000 (Storage)
presence decisions: 5 arrived, 1 removed
```

Read line by line, that is the whole stage: the four devices are announced after `ARRIVAL_SETTLE`; the
removal notification arrives (`notifications: 2`), the enumeration that follows finds three peripherals,
the removal is announced three seconds later with reason `notified`; the rescan produces four
notifications, the inventory returns to four, and the return is announced after `ARRIVAL_SETTLE` as a new
arrival. The `resync: 4 peripherals` line before the removal is the 60 s scheduled resync, not a
reaction to the change — the elevated console took about a minute to obtain consent.

The webcam's key is its descriptor serial and the mouse's is its port path — both observed, not
predicted. The card reader demonstrates the documented limitation: it is soldered to the internal USB
bus, so bus evidence cannot distinguish it from a peripheral. The `removed`/`arrived` pair also shows
that a serial-keyed device keeps its identity across the removal, which is the whole point of the
serial tier.

`scripts/smoke/device-notification-probe.ps1` (elevated) starts the probe, waits for the initial inventory
to be announced, changes the device tree, and asserts both that the kernel delivered notifications and
that the monitor's presence decisions match what the method should produce:

| Method | What the probe observed | Verdict |
| --- | --- | --- |
| `Disable` + `Enable` | 6 notifications, 4 arrival decisions, no removal | **Passed** — the device is still enumerated, so the pending removal is cancelled and nothing is announced |
| `Restart` (`pnputil /restart-device`) | 6 notifications, 4 arrival decisions, no removal | **Passed** — same rule: a driver restart is not a loss |
| `Remove` (`pnputil /remove-device`, then `/scan-devices`) | 6 notifications, `removed serial:… (notified)`, then `arrived serial:…` | **Passed** — 1 removal and 5 arrivals; the removal was announced after `REMOVAL_SETTLE` and the return after `ARRIVAL_SETTLE` |

The first version of this script reported `FAIL: the notification did not change the assembled inventory`
for all three methods, and the second one passed `Disable` for the wrong reason. Both were defects in the
procedure, not in the engine, and both are recorded: without a removal notification the old probe never
re-enumerated, so comparing inventories proved nothing; and a change applied before `ARRIVAL_SETTLE` ran
out removes a device that was never announced, so its removal is correctly withheld. The script now waits
six seconds before the change and 25 s after it, and judges the decision rather than the diff.

`dropped_notifications` stayed 0 in every run, so what the earlier runs missed was Windows not emitting a
removal through the device-instance subscription — not the agent discarding it (D-022).

### 5.5 Security tests

| Area | Finding | Status |
| --- | --- | --- |
| Callback runs outside the agent's control | The `extern "system"` callback cannot unwind across the FFI boundary: every branch avoids `panic!`, a poisoned lock or a null pointer is counted as dropped instead of aborting, and the event data pointer is bounds-checked against `eventdatasize` before it is read | **Passed** — reviewed and covered by the queue/drop tests |
| Notification queue exhaustion | Bounded (512) with a drop counter on every snapshot; a device storm cannot grow memory without limit and the loss is visible | **Passed** |
| Privilege | Enumeration and registration need no administrator rights; the probe ran unprivileged (Medium integrity) and registered successfully | **Passed** |
| Identity forgery by port change | A port-derived identifier segment is rejected as a serial, so a device cannot be re-keyed by moving it | **Passed** — unit test |
| Inventory inflation by non-peripheral hardware | ACPI, PCI roots, software devices and RDP redirection hubs are dropped; 157 of 169 nodes on the reference machine | **Passed** |
| Device metadata used as input | Description, hardware id and service names are data: they are matched against fixed patterns, never parsed as paths or executed | **Passed** by review |
| Hidden capability | No keylogging, screen, clipboard or input paths touched; the probe reads device metadata only | **Passed** — the smoke script refuses Keyboard, Mouse, HID, Net and Display classes so it cannot remove them |
| Sensitive data in logs | Serial numbers are logged at the probe's explicit request; the agent's own logging follows the T-18 redaction rule | **Not tested** — the service logger does not exist yet (Stage 03) |

### 5.6 Performance

Release build, same machine, warm process. Method in
[TESTING_STRATEGY.md §3.4](TESTING_STRATEGY.md).

| Measurement | Value |
| --- | --- |
| Cold enumeration of the device tree | 193–204 ms across runs (169 nodes) |
| Warm enumeration, best of 3 | 179–187 ms (debug build: 358 ms) |
| Inventory assembly, 169 nodes | 0.35–0.36 ms |
| CPU over a 500 s idle window | 1.328 s — 0.27 % of one core, 0.02 % of the 12 logical CPUs |
| Working set | 6.6 MB start, 6.7 MB after 500 s, 7.1 MB peak |

188 ms per enumeration is the figure that governs the design: a notification triggers one enumeration, so
a device storm costs ~5 enumerations per second of one core, and the 60 s resync costs 0.3 %. The 500 s
window delivered 16 notifications in 8 batches, so about 1.5 s of the 1.328 s was spent enumerating and
the loop was idle between them: the agent does not poll. Sustained CPU under a continuously changing
device tree was **not tested**; the drop counter is the mechanism that keeps that case bounded, and it is
exercised only by the mock.

### 5.7 Defects found during the stage and fixed

1. **The first inventory reported 120 "peripherals" for a PC with four devices.** ACPI firmware nodes,
   the onboard audio codec, software-enumerated audio endpoints, PCI root ports, root hubs and RDP
   redirection hubs (`UMB\…`) all classified plausibly. Fixed by the external-bus rule and the
   infrastructure list (D-019) — now 4 rows from 169 nodes.
2. **One physical device produced several rows.** A composite device appeared as its USB parent plus a
   HID collection per interface. Fixed by family folding on matching VID/PID (ARCHITECTURE §6.3).
3. **A port-derived identifier segment was read as a serial.** `…\5&3B4F6E9B&0&6` has the shape of a
   serial and is not one, so identity would have changed on every replug. Fixed by rejecting the location
   form, all-zero and placeholder values (D-018).
4. **The notification probe passed for the wrong reason**, as described in §5.4.
5. **A documented limitation was wrong.** The bus-reported device description was recorded as
   unavailable through the `windows` crate. The constant exists (`DEVPKEY_Device_BusReportedDeviceDesc`)
   and the property is now read; the claim was removed rather than left in the code as an excuse.
6. **The presence machine could announce an arrival that had no removal.** A device that vanished
   without a notification and came back before the silent grace expired produced an `Arrived` action
   even though no `Removed` had ever been announced, because the "was it reported?" test compared the
   elapsed time against a ten-second window instead of asking whether a removal had actually been
   emitted. The branch was also untested. Removed the window and the branch: a return cancels the
   pending removal and announces nothing; a return after an announced removal is a new arrival.
   Two tests now cover both sequences (D-020).
7. **The removal signal never arrived, and the probe blamed Windows for it.** A diagnostic build logged
   every Configuration Manager callback for 240 s across disable, remove and driver restart: the
   device-instance subscription reported enumerations and starts only, never a removal, for the device
   that had just been deleted. The agent had one subscription, so it had no removal signal on this
   machine at all. Added a second subscription for device interfaces, which does report the departure,
   and accepted it only for external buses (D-022). The probe now watches through the monitor, so it
   prints presence decisions instead of raw callbacks (§5.4).

---

## 6. Stage 03 verification results

Everything below was run on the reference machine: Windows 11 build 10.0.26300, twelve logical CPUs,
release build (`cargo build --release`), 2026-12-14. Transcripts live in `target\` during the run and
are summarised here; they are build artefacts and are not committed.

### 6.1 Quality gate

| Gate | Command | Result |
| --- | --- | --- |
| Formatting | `cargo fmt --all -- --check` | **Passed** |
| Lints | `cargo clippy --workspace --all-targets -- -D warnings` | **Passed**, zero warnings |
| Tests | `cargo test --workspace` | **Passed** — 201 passed, 0 failed, 1 ignored |
| Tests with database | `cargo test --workspace --features krida-server/integration` | **Passed** — 215 passed, 0 failed, 1 ignored |
| Release build | `cargo build --workspace --release` | **Passed** |
| Advisories | `cargo audit` | **Failed** — `libsqlite3-sys` RUSTSEC-2026-0459 and `rsa` RUSTSEC-2023-0071, both in the server's graph (§5.2). RUSTSEC-2026-0009 against `time` is cleared by the pin recorded in D-030 |
| Frontend | — | **Not applicable** — `web/` does not exist until Stage 07 |

The single ignored test is `outbox_write_throughput`, the measurement harness in §6.6. Test counts by
crate: `krida-agent` 79, `krida-core` 94, `krida-server` 27 unit + 14 integration, `krida-core`
doc-test 1.

### 6.2 Service lifecycle (elevated)

`scripts/smoke/service-lifecycle.ps1 -ReportPath target\service-lifecycle.log`, run from an elevated
PowerShell. Exit code 0, `RESULT: all service lifecycle checks passed`.

| Check | Evidence |
| --- | --- |
| No registration before install | `Get-Service` returns nothing |
| `install` succeeds | `krida-agent install -> exit=0` |
| Registered, autostart | `StartType = Automatic`; description present |
| Runs as least privilege | WMI `StartName = NT AUTHORITY\LocalService` |
| Registration points at the agent | `PathName` ends in `krida-agent.exe` |
| Data directory ACL | see §6.3 |
| `start` succeeds and reaches RUNNING | exit 0, `RUNNING` observed 0.8 s later |
| The agent writes its files | `health.json`, `outbox.redb` and a daily log appear in `%ProgramData%\KRIDA` |
| `probe` is honest about a locked outbox | `outbox_unavailable: … Database already open. Cannot acquire lock.` while the health sample is read successfully |
| Pause reaches the SCM and the loop | `sc pause` → `STATE: 7 PAUSED`; log line `agent paused: monitoring and health sampling are suspended` within 3 s |
| Continue reaches the SCM and the loop | `sc continue` → `STATE: 4 RUNNING`; log line `agent resumed` |
| Clean stop | `stop -> exit=0`, `STOPPED`, `clean-shutdown` marker written, `probe` reports `clean_shutdown_marker: true` |
| The outbox survives a clean restart | 6 events before, 12 after (each start adds `agent_started` plus one `device_connected` per present device) |
| The service would restart after a crash | `sc qfailure`: `RESET_PERIOD 86400`, `RESTART` at 5000/30000/60000 ms |
| The SCM really restarts it | `taskkill /F` on pid 18128 → running again as pid 416 after the 5 s delay |
| The restart notices the unclean stop | new process logs `no clean-shutdown marker: the previous run did not stop in an orderly way` |
| `uninstall` | exit 0, registration gone, `status` exits 1 with "not installed" |

The restart is the T-04 evidence: stopping or killing the agent does not keep it down.

### 6.3 Least privilege and file access

`icacls C:\ProgramData\KRIDA` after install:

```text
C:\ProgramData\KRIDA BUILTIN\Administrators:(OI)(CI)(F)
                     NT AUTHORITY\LOCAL SERVICE:(OI)(CI)(M)
                     NT AUTHORITY\SYSTEM:(I)(OI)(CI)(F)
                     BUILTIN\Administrators:(I)(OI)(CI)(F)
                     CREATOR OWNER:(I)(OI)(CI)(IO)(F)
                     BUILTIN\Users:(I)(OI)(CI)(RX)
                     BUILTIN\Users:(I)(CI)(WD,AD,WEA,WA)
```

Two explicit ACEs were added by `install` — Administrators full control and LocalService modify. The
rest are inherited from `C:\ProgramData`. The inherited Users ACE that looks generous is
container-only: files created in the directory inherit `BUILTIN\Users:(I)(RX)` alone, which the
effective ACL of the outbox confirms:

```text
C:\ProgramData\KRIDA\outbox.redb BUILTIN\Administrators:(I)(F)
                                 NT AUTHORITY\LOCAL SERVICE:(I)(M)
                                 NT AUTHORITY\SYSTEM:(I)(F)
                                 NT AUTHORITY\LOCAL SERVICE:(I)(F)
                                 BUILTIN\Users:(I)(RX)
```

Measured, not inferred: an ordinary-user session opening `outbox.redb` for write is refused with
`Access to the path 'C:\ProgramData\KRIDA\outbox.redb' is denied.` The second LocalService entry is the
`CREATOR OWNER` mapping being resolved for the account that created the file.

### 6.4 Console mode and live reload

`scripts/smoke/console-lifecycle.ps1 -WorkDir target\console-test2`, run unelevated. Exit code 0, all
assertions `PASS`:

| Check | Evidence |
| --- | --- |
| The console agent starts and writes a log | log file appears within 300 ms |
| A valid change is reloaded while running | rewritten `agent.toml` picked up on the next reload |
| The new log level takes effect | `level = "debug"` produces debug records without a restart |
| A `data_dir` change is refused | `data_dir change requires a restart; ignored requested=…moved current=…` |
| An invalid file is rejected | `configuration reload rejected; the running configuration stays in force path=… error=… unclosed array, expected ']'` |
| The health sample is written | `health.json` present and parseable |
| The outbox file exists | `outbox.redb` present |
| Ctrl+C stops the agent | `GenerateConsoleCtrlEvent -> True`, process exits within 15 s |
| Ctrl+C is an orderly stop | `clean-shutdown` marker written, `agent stopped enqueued=6 dropped=0` |

### 6.5 Log redaction review

Every log file the stage produced was searched for secret-shaped assignments —
`(?i)(password|passwd|secret|token|authorization|api[_-]?key|credential)\s*[:=]\s*\S` — across the
service data directory, the console test directory and the idle-measurement directory. Result: three
files, **no matches**. The unit tests in `logging` cover the same shapes including a JSON document with
a token value. This is a lexical filter and a sample of generated logs, not a proof for arbitrary
messages; Stage 11 repeats the review including the server.

### 6.6 Performance

| Metric | Target | Measured |
| --- | --- | --- |
| Idle CPU | < 0.5 % of one core over 1 h | **0.54 %** of one core, 0.05 % of the machine, over 95 s |
| Working set | < 40 MiB | **18.6 MiB** after 3.5 min idle (private 7.8 MiB) |
| Cold start to `RUNNING` | < 2 s | **~0.8 s** to the SCM state, first sample within 12 s |
| Outbox write throughput | sustained device events | **386 events/s**, 2.59 ms per committed event |
| Outbox record size | — | **765 bytes/event** over 10 000 events |
| Outbox high-water mark at the cap | — | **≈ 38 MB** at 50 000 events; `redb` does not return freed space |

Method: `Get-Counter '\Process(krida-agent)\% Processor Time'` and `Get-Process` sampled every 5 s
during a quiet 95 s window, release build, no device changes; throughput from the ignored test
`outbox_write_throughput` (10 000 events in 25 919 ms). The one-hour CPU window required by
`TESTING_STRATEGY.md` §5.3 was **not finished** in this stage, so the idle figure is stated with its
window rather than as the required average. Post-1.0.0 §40 (D-084) later measured a full hour on the
reference host: 0.471 % mean of one core over 3 600.3 s and 17.43 MiB peak working set, meeting the
0.5 % idle CPU and 40 MiB RAM budgets (`PERFORMANCE.md` §12).

### 6.7 Kill durability

`taskkill /F` against a console agent (the Windows equivalent of `kill -9`) left the `clean-shutdown`
marker absent and the outbox intact — every committed event was still readable afterwards with
`probe`, and the next start logged the missing marker. This is also exercised through the service in
§6.2.

### 6.8 Defects found by testing and fixed

1. **Ctrl+C was ignored in console mode.** The handler was registered correctly, but a process started
   with `CREATE_NEW_PROCESS_GROUP` inherits an ignore flag that `SetConsoleCtrlHandler(NULL, TRUE)`
   sets for its children. The agent now clears the flag before registering its own handler. Found by the
   console script, not by reading the code.
2. **`install` could not set the failure actions.** `ChangeServiceConfig2` with
   `SERVICE_CONFIG_FAILURE_ACTIONS` returned `ERROR_ACCESS_DENIED` for a handle holding only
   `SERVICE_CHANGE_CONFIG`. Measurement narrowed it to `SERVICE_CHANGE_CONFIG | SERVICE_START`
   (D-031). Without the read-back added at the same time, the install would have reported success for a
   service that never restarts.
3. **`uninstall` could leave a running service.** It requested a stop and then deleted immediately;
   the SCM only marks a running service for deletion, so the agent kept running behind an
   "uninstalled" report. It now stops, polls for `STOPPED` and retries a refused stop, then deletes.
4. **The crash-recovery step destroyed its own preconditions.** The first version killed the service
   midway through the script, so every later clean-stop assertion failed for the wrong reason. The step
   is now last, restarts the service first, and waits for a *different process id* rather than for the
   word "running".
5. **The console script checked the outbox with `Get-Content -Encoding Byte`**, which does not exist in
   PowerShell 5.1 under that name; it now uses `Test-Path`.

### 6.9 Not tested or blocked in this stage

| Item | Status | Why |
| --- | --- | --- |
| One-hour idle CPU window | **Not tested** at Stage 04 | The 95 s window is recorded instead; post-1.0.0 §40 later measured 3 600.3 s at 0.471 % (Passed) |
| Physical unplug / port change on hardware | **Not tested** | Unchanged from Stage 02; needs a cable on the reference machine |
| The agent refusing to run after a hand-damaged ACL | **Not tested** | The failure path is implemented and logged, but not exercised |
| `redb` file behaviour at the 50 000-event cap | **Not tested** | Space is not reclaimed; the 38 MB figure is arithmetic from the measured record size |
| Bluetooth identity resolution | **Not tested** | Falls back to the instance tier (§12.11) |

---

## 7. Stage 05 verification results

**Scope.** The two halves were connected: venue PKI and TLS on the server, a pinned HTTPS client, a
sealed credential and a link state machine on the agent, plus rotation and revocation on both sides.
Everything below was run on the reference Windows 11 machine (10.0.26300), release binaries, against
PostgreSQL in the development container.

### 7.1 Quality gate

| Check | Command | Result |
| --- | --- | --- |
| Formatting | `cargo fmt --all -- --check` | **Passed** |
| Lints | `cargo clippy --workspace --all-targets -- -D warnings` | **Passed**, 0 warnings |
| Tests | `cargo test --workspace --features krida-server/integration` | **Passed**, 245 passed, 1 ignored, 0 failed |
| Release build | `cargo build --release -p krida-server -p krida-agent` | **Passed** |
| Dependency advisories | `cargo audit` | **Failed** — 2 vulnerabilities, 0 reachable in this build. §7.7 |

Test suites, all green in this tree:

| Suite | Tests | Result |
| --- | --- | --- |
| `krida-core` unit | 94 | **Passed** |
| `krida-agent` unit | 100 (1 ignored) | **Passed** |
| `krida-server` unit | 33 | **Passed** |
| `krida-server` `tests/engine.rs` (integration) | 4 | **Passed** |
| `krida-server` `tests/http.rs` (integration) | 13 | **Passed** |
| `krida-core` doctest | 1 | **Passed** |

The ignored test is the pre-existing hardware test that needs a physical device change; it is unchanged
by this stage and is still listed under §12.

### 7.2 What was implemented

- **Server.** `pki.rs` and the `init` subcommand issue a venue CA and a server leaf (`rcgen`); the
  listener terminates TLS through `axum-server`'s `bind_rustls`, and `ensure_listener_is_safe` refuses
  a plaintext bind on a non-loopback address, with unit tests for the refused and accepted cases.
  `POST /api/v1/agent/credential/rotate` replaces the caller's secret, authenticated by the secret it
  replaces. `POST /api/v1/pcs/{id}/revoke` sets `revoked_at`, replaces the digest with one whose secret
  was discarded, and returns the PC marked revoked. Migration `0003_pc_revocation.sql` adds
  `revoked_at` and `credential_rotated_at`. `Actor::Agent(PcId)` makes the audit trail attribute agent
  actions to the agent rather than to a human.
- **Agent.** `transport.rs` (a pinned-CA `reqwest` client, `Backoff`, endpoint paths, and an `AgentApi`
  trait so the scheduler can be tested without a socket), `credential.rs` (sealed store, ACL applied to
  the empty temporary file, atomic rename), `platform/dpapi.rs` (machine-scope seal/unseal),
  `link.rs` (the `Disabled`/`Unenrolled`/`Online`/`Rejected` state machine), `ServerConfig` with
  validation, and the `service.rs` wiring that gives each tick at most one network call.
- **Harness.** `scripts/smoke/agent-transport.ps1` — a six-phase end-to-end run against a scratch
  database it owns and drops. Nothing is mocked: the server is the release binary on a TLS listener,
  the agent is the release binary in console mode, and the delivery proof is a row count in PostgreSQL.

### 7.3 End-to-end verification

`scripts/smoke/agent-transport.ps1`: **47 checks passed, 0 failed**, exit code 0, one run, this tree.

| Phase | What it proves | Checks | Result |
| --- | --- | --- | --- |
| Setup | Scratch database, two independent PKIs, bootstrap owner, TLS listener. The operating system rejects the venue certificate and the venue CA validates the same endpoint | 8 | **Passed** |
| 1. Provisioning | A one-time token enrols a PC; the credential is written sealed, with a non-inherited ACL holding only SYSTEM, Administrators and LOCAL SERVICE; the fleet lists the PC with a heartbeat; the queued startup event is delivered; exactly one `pcs` row exists | 9 | **Passed** |
| 2. Token hygiene | A token works once and is refused the second time with `invalid_enrollment_token`; an expired token is refused; neither refusal creates a PC | 5 | **Passed** |
| 3. Rotation | An aged credential is rotated at the first poll; the file is replaced; the server records `credential_rotated_at`; a restored pre-rotation copy is rejected, deleted from disk, and the rotated credential then authenticates | 6 | **Passed** |
| 4. Offline drain | With the server down, 5 events queue; `probe` still reads the credential; after restart the queue drains to 0, and replaying the same outbox adds exactly `delivered − duplicates` rows (measured: 6 delivered, 5 duplicates, 1 stored) | 10 | **Passed** |
| 5. Revocation | The operator revokes the PC; the agent reports "enrolment is required" instead of retrying, deletes the credential, and `last_seen_at` stops advancing | 5 | **Passed** |
| 6. Pinning | An agent pinned to an unrelated CA fails the handshake, enrols no PC and writes no credential | 4 | **Passed** |

Two facts from the run are worth recording because they are what makes the pinning claim non-trivial:

- The system trust store **rejects** the venue certificate (`curl` exit non-zero) while the same request
  with `--cacert venue-ca.pem` returns `200`. Pinning is therefore doing work, not shadowing a
  certificate the machine already trusted.
- The unrelated PKI was generated by the same binary with the same code path, so phase 6 fails for the
  right reason — a different root — and not because a certificate was malformed.

### 7.4 Security tests

| Test | Method | Result |
| --- | --- | --- |
| Enrolment token replay | Second `register` with the same token → `401 invalid_enrollment_token` | **Passed** |
| Expired token | `expires_at` moved into the past → `401`, no PC created | **Passed** |
| Agent A cannot write as PC B | `an_agent_cannot_post_events_for_another_pc` (integration) | **Passed** |
| Absent / forged credential | `unauthenticated_requests_are_refused`, `forged_session_cookie_is_rejected` (integration), plus smoke phase 5 | **Passed** |
| Revoked credential on every agent route | `a_revoked_pc_cannot_authenticate_and_the_revocation_is_audited`: heartbeat, rotation and ingest all `401`, and the fleet records `revoked_at` | **Passed** |
| Revocation is not repeatable | Same test: a second revoke returns `409 already_revoked` rather than a silent success or a misleading `404` | **Passed** |
| Credential sealed at rest | `credential.bin` contains no JSON; DPAPI round-trip and tamper tests | **Passed** |
| Credential file ACL | `Get-Acl` by SID: `S-1-3-4`, `S-1-5-18`, `S-1-5-19`, `S-1-5-32-544`, inheritance off | **Passed** |
| Certificate from another CA | Smoke phase 6: handshake fails, no credential, no PC | **Passed** |
| Plaintext on a LAN address | `ensure_listener_is_safe` unit tests | **Passed** |
| Event replay duplicate-free | Smoke phase 4 replay; `ON CONFLICT (id) DO NOTHING` plus row-count arithmetic | **Passed** |
| Rotation invalidates the old secret | `an_agent_can_rotate_its_credential_and_the_old_one_stops_working` (integration) and smoke phase 3 | **Passed** |
| Viewer cannot revoke | `a_viewer_cannot_revoke_a_pc` (integration) | **Passed** |

### 7.5 Performance

Measured in the last complete run of `scripts/smoke/agent-transport.ps1` on this tree, from the
agent's own request timer (`server call`, `elapsed_ms`), which was added to `Transport` during this
stage so the number is measured at the call site rather than inferred from log timestamps.

| Operation | Samples | Measured |
| --- | --- | --- |
| Enrolment (`/agent/register`, includes the cold TLS handshake and credential issue) | 1 | 408 ms |
| Credential rotation | 1 | 391 ms |
| Heartbeat (`/agent/heartbeat`) | 2 | 12 ms, 16 ms |
| Event batch (`/agent/events`), answered | 7 | 16–508 ms, median 382 ms |
| Request timeout while the server is down | 3 | 2000, 2006, 2009 ms (the configured 2 s timeout, as intended) |
| Offline drain of a 5-event backlog | 1 | 524 ms from agent start to the first delivery |

The event-batch figure is not explained, and it is an order of magnitude slower than the Stage 04
server-side measurement of ~2 300 events/s for 50-event batches (§5.5), so a per-event statement cannot
account for it. The spread does not track batch size or duplicate count across either of the two runs
examined: a 4-event batch answered in 90 ms, a 6-event batch that was five-sixths duplicates in 452 ms,
and the 6-event drain in 535 ms. That points at the insert and the alert engine rather than at the
transport or the duplicate check. TLS adds no visible cost — heartbeat and event delivery share one
pooled client, and the heartbeat is ~12 ms.

Recording it as unexplained is deliberate. The obvious next step is to time the handler's stages
separately, which is Stage 12 work; inventing a cause here would be the kind of claim this document
exists to prevent (§12.20).

### 7.6 Defects found during the stage and fixed

1. **`reqwest` errors were unusable.** `error.to_string()` returned only "error sending request", which
   is true of a DNS failure, a refused connection and an untrusted certificate alike — the three cases
   an operator must tell apart. `Transport::describe` now walks the `source()` chain, so the log names
   the cause (the pinning phase logs the certificate error itself).
2. **Anonymous API calls erased the operator session.** The harness wrote the cookie jar on every call,
   so an agent `register` (anonymous) overwrote the operator's session cookie and the next token
   creation failed with `401`. Only a call that can produce a session writes the jar now.
3. **The running agent's log was unreadable.** `File.ReadAllText` fails while the agent holds the file,
   which made every wait in the harness time out even when the agent had logged the line. The reader now
   opens with an explicit share mode. This is also an operational limitation for anyone tailing the file
   (§12).
4. **The replay assertion read one batch.** When a replay is delivered as two calls, summing only the
   first line under-counted and the arithmetic check failed on a correct run. It now sums every delivery
   line in the run.
5. **The harness left a listener behind.** An interrupted run held the port and the log handles, so the
   next run either shadowed the old server or failed to clear its work directory. It now refuses to
   start when the port is busy, retries the directory removal, and terminates child processes from a
   `trap`.
6. **The ingest comment overstated atomicity.** A batch is validated before any write, but a database
   failure part-way through leaves real rows and returns a 500; the agent's retry completes the batch
   because identifiers make re-delivery a duplicate. The code did that already; the comment said
   something stronger and was corrected rather than left as a false claim.
7. **A second revocation answered `404`.** The handler maps "the update matched no row" to not-found,
   which is right for a PC that does not exist and wrong for one that exists and is already revoked; the
   integration test asserted the wrong status too, so nothing caught it. Found while reviewing the diff
   against §7.4: a repeat revoke now returns `409 already_revoked`, and the test asserts it.

### 7.7 Not tested or blocked in this stage

- **`cargo audit` fails the gate** with `libsqlite3-sys` (RUSTSEC-2026-0459) and `rsa`
  (RUSTSEC-2023-0071). Both are in `Cargo.lock` but not in the dependency graph for this target:
  `cargo tree -i <crate>` reports "nothing to print" for each, so neither is linked into the shipped
  binaries. They are not waived; the `sqlx` upgrade remains a tracked item.
- **No real LAN.** Every measurement above is loopback. A switch, a gaming PC's NIC and a venue
  firewall are not represented, and the heartbeat interval was 5 s rather than the default cadence.
- **CA replacement is untested.** Rotating the server leaf while keeping the CA is the ordinary path and
  was not exercised; replacing the CA re-enrols the fleet and was not exercised either.
- **DPAPI is verified on one machine.** Unsealing on a different machine is expected to fail (machine
  scope) but was not observed failing, because that requires a second machine.
- **Certificate expiry handling is untested.** The generated leaf is valid for a year and no run waited
  for an expiry or rotated one.
- **Server-side credential expiry does not exist** (D-034), so there is no test for it.

---

## 8. Stage 06 verification results

**Scope.** Turn the events the agent already delivers into governed alerts: rules as data, a verification
window, hub correlation, repetition counting, moved-device detection, heartbeat-lapse detection, a
lifecycle that requires a reason, and a paged event history. Everything below ran on the reference
Windows 11 machine against PostgreSQL 16 in the development container; the integration suites create and
drop their own schema per test.

### 8.1 Quality gate

| Check | Command | Result |
| --- | --- | --- |
| Formatting | `cargo fmt --all -- --check` | **Passed** |
| Lints | `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed**, 0 warnings |
| Tests | `cargo test --workspace --features krida-server/integration` | **Passed**, 261 passed, 1 ignored, 0 failed |
| Release build | `cargo build --release -p krida-server` | **Passed** |
| Dependency advisories | `cargo audit` | **Failed** — unchanged from §7.7; no new advisory was introduced by this stage |

Test suites, all green in this tree:

| Suite | Tests | Result |
| --- | --- | --- |
| `krida-core` unit | 96 | **Passed** |
| `krida-agent` unit | 100 (1 ignored) | **Passed** |
| `krida-server` unit | 33 | **Passed** |
| `krida-server` `tests/engine.rs` (integration) | 15 | **Passed** |
| `krida-server` `tests/http.rs` (integration) | 16 | **Passed** |
| `krida-core` doctest | 1 | **Passed** |

The ignored test is still the physical-device-change test of Stage 02; it is unchanged by this stage.

### 8.2 What was implemented

- **Schema.** Migration `0004_alert_engine.sql`: `alert_rules` seeded with all six kinds and their
  defaults, `devices.absent_since` with a partial index, `alerts.event_id` (FK to `device_events`),
  `alert_transitions` (append-only, `CHECK` on reason length and actor kind), and the two keyset cursor
  indexes `device_events_cursor_idx` / `device_events_pc_cursor_idx`.
- **Engine.** `crates/krida-server/src/alerts.rs`: `on_event`, `on_disconnect`, `on_connect`,
  `on_unknown_device`, `on_pc_offline`, `reconcile`, `reconcile_removals`,
  `reconcile_repeated_removals`, `raise`, `audit_alert_action`, `audit_resolved`,
  `removal_is_alertable`. `engine.rs` was reduced to the loop and the sweep that calls it.
- **Store.** One write path for alerts: `create_alert_with_evidence`, `transition_alert_with_reason`
  (row-locked, returns `TransitionOutcome`), `auto_resolve_by_dedupe`, `resolve_offline_alerts`,
  `list_alert_rules`/`alert_rule`/`update_alert_rule`, `devices_absent_for` with hub correlation,
  `previous_holder`, `alert_raised_within`, `alert_transitions`, `list_events`/`event_by_id` with a
  `(occurred_at, id)` cursor. The older `create_alert`, `transition_alert` and `resolve_alert_by_dedupe`
  helpers were **deleted** so that no second write path can bypass the audit trail.
- **API.** `GET /api/v1/alerts/{id}` returns the alert, its transitions and the linked event with the
  agent's original payload. `POST /alerts/{id}/{acknowledge,resolve}` require a 3–500 character reason and
  map `TransitionOutcome` to 200/404/409. `GET /alert-rules` and `PATCH /alert-rules/{kind}` expose and
  change policy (owner only, audited). `GET /api/v1/events` filters by `pc_id`, `kind`, `since`, `until`
  and pages by `cursor`/`limit` with a `next_cursor` returned only when the page is full.
- **Core.** `AlertKind::PeripheralMoved` and `code`/`from_code` round-trips for `AlertKind`, `AlertState`,
  `Severity` and `EventKind`, with unit tests. The typed enums are now the only source of wire codes.

### 8.3 Functional tests

`tests/engine.rs` (15 tests, real PostgreSQL, real sweep) and `tests/http.rs` (16 tests, real router):

| Test | What it proves | Result |
| --- | --- | --- |
| `a_removal_alerts_only_after_the_verification_window` | A 3600 s window suppresses; a 0 s window raises; the alert references the disconnect event and is audited as `system` | **Passed** |
| `a_device_that_returns_before_the_window_raises_nothing` | A device back before the sweep is never a candidate, and `absent_since` is cleared | **Passed** |
| `a_hub_removal_raises_one_alert_and_suppresses_its_children` | Hub plus two children → one alert naming the hub | **Passed** |
| `a_flapping_hub_is_reported_as_repeated_removals` | Three hub disconnects → one `repeated_removals` alert naming the hub, so a hub is not exempt from the repetition rule | **Passed** |
| `a_registered_peripheral_on_a_new_pc_is_reported_as_moved` | `peripheral_moved` naming the source PC, with the connect event as evidence | **Passed** |
| `repeated_removals_alert_closes_when_the_pattern_ends` | Threshold raises once; the count keeps it open; ageing the evidence resolves it with a reason naming the measurement, and the resolution is audited | **Passed** |
| `cooldown_suppresses_a_repeat_of_the_same_cause` | A second cause inside a 600 s cooldown adds no row | **Passed** |
| `a_disabled_rule_raises_nothing` | `enabled = false` is a real off switch | **Passed** |
| `an_offline_pc_alerts_and_the_alert_clears_when_it_returns` | Raised once, not twice, and resolved by a heartbeat | **Passed** |
| `acknowledgement_records_actor_and_reason_and_cannot_repeat` | Reason trimmed and stored, second ack is `Illegal`, unknown id is `Missing`, resolve moves the row | **Passed** |
| `event_history_pages_without_skipping_or_repeating` | Five events in the same millisecond are paged two at a time with no skip or repeat | **Passed** |
| `event_history_filters_pages_and_rejects_bad_input` (HTTP) | Cursor round-trip, `kind` filter, original payload present, and five invalid inputs rejected with distinct codes | **Passed** |
| `alert_lifecycle_requires_a_reason_and_records_the_actor` (HTTP) | 400 for empty/short reasons, 200 with `from`, 409 on repeat, 403 for a viewer, 404 for an unknown alert, two audit rows carrying the reason | **Passed** |
| `alert_rules_are_data_and_changing_one_needs_settings_permission` (HTTP) | Six rules listed with defaults, 403 for a technician, 200 with the new values for the owner, four invalid bodies rejected by code, 404 for an unknown kind, one audit row | **Passed** |
| `removing_a_protected_peripheral_raises_an_alert` (HTTP) | End-to-end: agent batch → sweep → alert with `event_id` | **Passed** |

### 8.4 Security tests

| Test | Method | Result |
| --- | --- | --- |
| A client cannot escalate severity | `severity_comes_from_the_rule_not_the_agent_payload`: payload carries `severity: critical` for an `unknown_device`, the stored alert is `warning` | **Passed** |
| A viewer cannot act on an alert | `POST /alerts/{id}/resolve` as Viewer → 403 | **Passed** |
| A technician cannot change policy | `PATCH /alert-rules/{kind}` as Technician → 403 | **Passed** |
| Alert actions require a reason | Two-character and empty reasons → 400; the stored reason is the trimmed text | **Passed** |
| Illegal transitions are conflicts | Repeat acknowledge → 409; unknown id → 404 | **Passed** |
| Every alert action is audited | `alert.created`, `alert.acknowledged`, `alert.resolved` with `actor_kind` and metadata reason | **Passed** |
| Audit remains append-only | `the_audit_log_cannot_be_edited` still passes against the grown schema | **Passed** |
| Unknown filter codes are refused, not ignored | `invalid_state`, `invalid_kind`, `invalid_limit`, `invalid_since`, `invalid_range`, `invalid_cursor` | **Passed** |

### 8.5 Performance

Method and hardware in `TESTING_STRATEGY.md` §5.6: numbers measured in-process inside the integration
test binary (debug profile), loopback PostgreSQL, one machine.

| Scenario | Result |
| --- | --- |
| Alert latency, ingestion → row (50 samples) | median **26 ms**, p95 **42 ms**, max 44 ms |
| 200-event burst on one flapping device | 200 events stored, **1** `repeated_removals` alert, 4 140 ms (20.7 ms/event) |

An earlier run of the same tests on the same machine gave median 21 ms, p95 22 ms and 3 671 ms for the
burst, so the run-to-run spread is roughly 20 %, which is larger than any difference the code changed
between the two runs. The numbers are reported rather than smoothed.

The roadmap's metric is "ingestion → WebSocket delivery". There is no WebSocket until Stage 07, so that
measurement is **not tested**; what was measured is the server-side path up to the alert row.

### 8.6 Defects found during the stage and fixed

1. **`store::EventRecord` collided with the existing per-PC row of the same name.** Two types with one
   name in one module is an invitation to import the wrong one; the compile failed and the new type is
   `HistoryEvent`.
2. **The integration tests' `enrol` helper used a constant credential hash,** which the unique index
   rejected as soon as a test enrolled two PCs. The failure looked like an engine bug — two tests failed
   on the second enrolment — and the cause was in the test. The hash is now derived from the identifier.
3. **The repetition rule skipped hubs.** `on_disconnect` gated on `is_protected_peripheral`, so a hub
   dropping three times raised nothing even though losing a hub is alertable under the removal rule. It
   now uses `removal_is_alertable`, the same predicate as the sweep, and
   `a_flapping_hub_is_reported_as_repeated_removals` covers it. Found while reviewing the module against
   its own documentation, not by a failing test.
4. **An unused `severity_from_code` wrapper survived the route rewrite.** It duplicated
   `Severity::from_code` without a caller; deleted rather than left as a second way to parse a severity.
5. **Three older store helpers were still exported.** `create_alert`, `transition_alert` and
   `resolve_alert_by_dedupe` had no reason column and no audit entry. They were deleted so that one write
   path exists; two of them were still called by `tests/engine.rs`, which is how they were noticed.

### 8.7 Not tested or blocked in this stage

- **Session-scoped severity was not implemented at this stage (resolved post-1.0.0, D-077, §33).**
  The roadmap asked for "removal in session" to be a high-severity alert and "outside a session" a
  lower one. At Stage 06 there was no gaming-session domain — no session entity, no start/end, no
  attribution to a customer — so there was nothing to compare an event against; it was recorded as
  blocked rather than faked. Stage 10 added customer sessions, and post-1.0.0 every rule gained an
  in-session severity chosen from the PC's live session.
- **`cargo audit` still fails the gate** for the two advisories described in §7.7. Neither is reachable
  from this stage's code, and neither is waived.
- **The 200-event burst is single-threaded.** It proves deduplication under repetition, not throughput;
  the concurrent figure remains the Stage 04 measurement.
- **Hub correlation is time-based and untested against real hardware.** It is exercised by detaching a
  hub and its children in one sequence, which is what Windows does, but no physical hub was unplugged as
  part of this stage.
- **`tamper_suspected` has a rule row and no producer.** It is seeded so the settings surface is complete;
  the inventory rules that would raise it belong to a later stage, and the row is inert.

---

## 9. Stage 07 verification results

**Scope.** Give the venue owner a real dashboard: an authenticated React SPA served by the same server,
screens for the alert queue, a single alert, the fleet, one PC, events, read-only rules and the audit
trail, and a live channel that makes a new alert appear without a reload. Everything below ran on the
reference Windows 11 machine against PostgreSQL 16 in the development container; the browser runs were
headless Chrome driven over CDP, against the debug server on `127.0.0.1:18080` and the fixture schema
`e2e_stage07`.

### 9.1 Quality gate

| Check | Command | Result |
| --- | --- | --- |
| Formatting | `cargo fmt --all -- --check` | **Passed** |
| Lints | `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed**, 0 warnings |
| Rust tests | `cargo test --workspace --features krida-server/integration` | **Passed**, 275 passed, 1 ignored, 0 failed |
| Release build | `cargo build --release -p krida-server` | **Passed** |
| Dependency advisories | `cargo audit` | **Failed** — unchanged from §7.7; no new advisory introduced |
| Frontend typecheck | `pnpm typecheck` | **Passed**, 0 errors |
| Frontend lint | `pnpm lint` | **Passed**, 0 problems |
| Frontend tests | `pnpm test` | **Passed**, 7 files / 68 tests |
| Frontend build | `pnpm build` | **Passed** |
| Bundle budget | `pnpm bundle:check` | **Passed** — JS 184.7 KiB (200), CSS 6.8 KiB (20), entry 166.7 KiB (180) |

Test suites, all green in this tree:

| Suite | Tests | Result |
| --- | --- | --- |
| `krida-core` unit | 100 | **Passed** |
| `krida-agent` unit | 96 (1 ignored) | **Passed** |
| `krida-server` unit | 43 | **Passed** |
| `krida-server` `tests/engine.rs` (integration) | 15 | **Passed** |
| `krida-server` `tests/http.rs` (integration) | 20 | **Passed** |
| `krida-core` doctest | 1 | **Passed** |
| `web` Vitest | 68 | **Passed** |

The ignored test is still the physical-device-change test of Stage 02; this stage does not change it.

### 9.2 What was implemented

**Server — live channel (`live.rs`, `routes/live.rs`).**

- `POST /api/v1/auth/ws-ticket` issues a 256-bit ticket (64 hex characters), stores only its SHA-256
  digest, and lives 30 s. Redemption removes the entry before checking the clock, so a replay is dead
  whether or not the real client connected (D-039). Issuing beyond 1 024 outstanding tickets answers
  `503 live_ticket_capacity`; a handshake beyond 64 open sockets answers `503 live_at_capacity` and
  still consumes its ticket (D-073).
- `GET /api/v1/ws?ticket=…` upgrades, sends `hello`, then broadcasts `alert.created`, `alert.updated` and
  `resync`. Caps: 1 024 outstanding tickets, 64 open sockets, 256-message broadcast buffer; a lagging
  subscriber is told to resync rather than replayed.
- Alerts publish from the engine (`alerts.rs`) and from the acknowledge/resolve routes, so a change made
  by an operator and a change made by the sweep reach the dashboard the same way.
- `engine::sweep` prunes expired tickets.

**Server — same-origin SPA (`routes/web.rs`, `Config.web_dir`).**

- `KRIDA_WEB_DIR` (default `web/dist`) is served by the same router. `assets/*` is `immutable`,
  `index.html` is `no-store`, a page-like path receives the shell, a missing file with an extension is a
  JSON 404, a `POST` to the shell is 405, and an absent build is `503 dashboard_not_built`.
- CSP is chosen by content type: `text/html` gets the application policy, everything else keeps
  `default-src 'none'` (D-040). Path handling rejects absolute, parent, prefix-sibling and doubled-slash
  traversal.

**Dashboard (`web/`).**

- Vite 8 + React 19 + TypeScript 5.9 + Tailwind 4 + React Router + TanStack Query + Zod, with the
  deliberate pins of D-041.
- Session restore on load, login, logout, expiry handling, redirect to `/login` on 401; the shell never
  renders a screen for a session the server has not confirmed.
- Screens: overview, alert queue, alert detail with acknowledge/resolve and transition history, fleet, PC
  detail, events, read-only rules, audit trail, 404. Each is a lazy route; a shared error boundary and
  toast host sit above them.
- Wire contract in `src/lib/api/schemas.ts`; every response is parsed before use. `contract.test.ts` pins
  every client method to its path and verb, and `live.test.ts` pins the live message shapes.
- Theme: stored choice, else `prefers-color-scheme`, else dark; both palettes are contrast-checked by a
  unit test. Accessible by construction: labels, skip link, focus order, keyboard operation, visible
  focus, `scope="col"` on every table header.
- Bundle budget gate: `scripts/check-bundle.mjs` gzips the emitted bundles and fails above 200/20/180 KiB
  (D-042).

### 9.3 Functional tests

Browser runs against the real server and real database. The fixture was created through the product's own
APIs — bootstrap binary, login, enrolment token, `POST /agent/register`, heartbeat, event ingestion — not
by inserting rows by hand.

| Test | Method | Result |
| --- | --- | --- |
| Sign in with the bootstrapped owner | Real form, real session cookie | **Passed** |
| An unauthenticated visit redirects to `/login` | Fresh browser context, `/alerts` | **Passed** |
| Direct API calls without a session are refused | `fetch` for `/pcs`, `/overview`, `/audit`, `/auth/ws-ticket` with cookies cleared → 401 | **Passed** |
| Overview shows real aggregates | 1 PC online, 1 peripheral, 1 open alert, 2 events | **Passed** |
| Fleet lists the seeded PC | `PC-SEED-01` with location and last-seen | **Passed** |
| PC detail shows vitals, devices and events | Real rows from the fixture | **Passed** |
| Alert queue lists the raised alert | `unknown_device`, warning, open | **Passed** |
| Alert detail shows history and evidence | Transition chain and the agent payload | **Passed** |
| Acknowledge with a reason | State → acknowledged; history row with actor, reason, timestamp; toast | **Passed** |
| Audit trail shows the actions taken | bootstrap, logins, token create, enrol, `alert.created`, `alert.acknowledged` | **Passed** |
| Events screen lists ingested events | Two rows, real kinds and timestamps | **Passed** |
| Rules are readable and not editable | Values with built-in defaults and no `PATCH` control | **Passed** |
| Deep link survives a reload | `/pcs/{id}` loaded directly → shell + screen | **Passed** |
| Unknown route shows the 404 screen | `/nope` | **Passed** |
| A new alert appears without a reload | Socket open on `/alerts`; ingest → `alert.created` received → cache invalidated → row listed | **Passed** |
| Live message parsing matches the server | Browser fixture added; server test asserts every notice key exists in the REST row | **Passed** |
| Theme toggle | Dark applied, choice stored, `theme-color` updated | **Passed** |
| Layout at 1024 and 1366 px | No table overflow at 1366; the queue scrolls horizontally at 1024 rather than clipping a column | **Passed** |
| No console errors during the run | Console read after each screen | **Passed** after the fixes in §9.6 |

### 9.4 Security tests

The full matrix is in `SECURITY.md` §12.1, Stage 07 block. Summary:

| Test | Result |
| --- | --- |
| The socket cannot be opened without a session | **Passed** |
| A ticket is single-use; an invented ticket fails | **Passed** |
| The pushed alert and the REST alert agree on every key | **Passed** |
| The shell gets the application CSP and no other response does | **Passed** |
| Traversal against the static handler is refused in every form | **Passed** |
| A missing asset is JSON, not the shell; `POST /` is 405 | **Passed** |
| Client-side routing is not the authorisation | **Passed** |
| No token in `localStorage`, no `dangerouslySetInnerHTML` | **Passed** (review) |
| Ticket/socket caps under concurrent abuse | **Passed** (post-1.0.0: 1 024-ticket race, 503 refusals, redemption release and replay refusal; 64-socket cap, concurrent refusals, delivery to all 64 sockets and permit release; D-073, §29) |
| Dropped live socket and concurrent ticket redemption | **Passed** (post-1.0.0: TCP stream dropped without a close frame returns the permit to zero while `/healthz` stays `200`, old-ticket replay is `401`, a fresh ticket reconnects and receives `hello` and `fleet.changed`; four concurrent redemptions of one ticket admit one socket and three `401`s; D-075, §31) |

### 9.5 Performance

Method and hardware in `TESTING_STRATEGY.md` §5.7.

| Metric | Result |
| --- | --- |
| Ingestion → `alert.created` frame (20 samples) | median **41 ms**, p95 **56 ms**, max 57 ms (budget 2 s) |
| Cold first contentful paint, built bundle, loopback | **84 ms** (first paint 48 ms, load 66 ms) |
| Cold transfer | 583 KiB uncompressed (10 resources) |
| Bundle, gzipped | 184.7 KiB JS, 6.8 KiB CSS, 166.7 KiB entry |

The 84 ms is a loopback figure against an uncompressed debug server. It is not a venue Wi-Fi claim, and
the stage does not make one. Static dashboard assets now negotiate gzip post-1.0.0 (D-067); the current
compressed transfer measurement is recorded in §23 while the Stage 07 baseline above stays historical.

### 9.6 Defects found during the stage and fixed

1. **The dashboard fetched the audit trail from `/admin/audit`.** The server mounts `/audit` at the API
   root. The screen rendered an error state rather than failing silently, which is how it was caught in
   the browser run. Fixed, and `contract.test.ts` now pins every client path to its real one.
2. **Every pushed alert was silently discarded.** The client validated the socket's `AlertNotice` against
   the full alert-row schema; `event_id` is present on the row and absent on the notice, so parsing threw
   and the catch treated it as a malformed message. The socket looked healthy and the list never moved.
   Fixed by splitting `alertNoticeSchema` from `alertSchema`, adding the browser fixture and a server test
   that compares the two shapes key by key.
3. **Hard-coded plurals** in the overview and events screens produced "1 alerts" and "1 events". Replaced
   with the shared `plural` helper; both screens read the real count.
4. **`safe_relative` accepted a doubled leading slash**, so `//etc/passwd` resolved inside the web root
   only by accident of how `Path::join` treats it. It is now refused explicitly and unit-tested.
5. **The alert table overflowed its container at 1024 px** because the header widths and nowrap cells
   disagreed. Column widths were tightened, headers given `whitespace-nowrap`, and the container's
   horizontal scroll verified as intended behaviour rather than clipping.
6. **The live-message type union rejected an unknown `type`.** The server's contract is additive; the
   client now ignores what it does not know instead of tearing down the channel.

### 9.7 Not tested or blocked in this stage

- **Static assets were not compressed in Stage 07.** A cold load moved 583 KiB where the gzipped bundle
  was 173 KiB. On loopback that is invisible; on venue Wi-Fi it is not (D-040). Recorded as a limitation
  in §12 rather than fixed here, because it was a serving optimisation outside the stage's scope.
  **Resolved post-1.0.0:** dashboard assets now negotiate gzip (D-067, §23).
- **The ticket and socket caps were code, not measurements (resolved post-1.0.0).** The bounds are still
  a `Mutex`-guarded map and an atomic counter, not a throughput claim; the 1 024-ticket and 64-socket
  bounds, their 503 refusals and slot/permit release are now driven through the real HTTP and socket
  paths (D-073, §29).
- **First paint is measured on loopback only**, in headless Chromium, against the debug server. No venue
  laptop, no Wi-Fi, no five-year-old hardware.
- **Chromium only.** Firefox and Safari/WebKit were not exercised; the app uses no browser-specific API,
  but that is an argument, not a test.
- **No assistive-technology pass.** Semantics, focus order and keyboard operation were built and reviewed;
  NVDA/TalkBack were not run against the screens.
- **Narrower than 1024 px is untested.** The shell is designed for a console, not a phone.
- **The CI workflow is still blocked.** The token lacks `workflow` scope, so `.github/` cannot be pushed;
  every gate above was run locally and is reported as such.
- **`cargo audit` still fails the gate** for the two advisories in §7.7 and the unmaintained `chrono`
  warning. Neither is waived and neither is reachable from this stage's code.
- **Rules are read-only in the dashboard.** Editing belongs to the settings stage; the `PATCH` endpoint
  exists and is tested on the server, but no screen calls it yet.

---

## 10. Stage 08 verification results

**Objective.** Turn the Stage 07 read-only screens into the layer the venue owner *operates*: server-driven
search, filtering, sorting and paging for the fleet and the alert queue; an asset register with registration,
assignment, retirement and restore; and PC detail that shows what the register believes belongs to that PC.

### 10.1 Quality gate

| Check | Command | Result |
| --- | --- | --- |
| Formatting | `cargo fmt --all -- --check` | **Passed** |
| Lints | `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed**, 0 warnings |
| Rust tests | `cargo test --workspace --features krida-server/integration` | **Passed**, 304 passed, 1 ignored, 0 failed |
| Release build | `cargo build --release -p krida-server` | **Passed** |
| Dependency advisories | `cargo audit` | **Failed** — unchanged from §7.7: `libsqlite3-sys` RUSTSEC-2026-0459 and `rsa` RUSTSEC-2023-0071 are in the lockfile but not in the built graph, and `chrono` RUSTSEC-2026-0543 is an unmaintained warning with no fixed release. No new advisory was introduced by this stage and none is waived |
| Frontend typecheck | `pnpm typecheck` | **Passed**, 0 errors |
| Frontend lint | `pnpm lint` | **Passed**, 0 problems |
| Frontend tests | `pnpm test` | **Passed**, 7 files / 79 tests |
| Frontend build | `pnpm build` | **Passed** |
| Bundle budget | `pnpm bundle:check` | **Passed** — JS 195.6 KiB (200), CSS 6.9 KiB (20), entry 167.7 KiB (180) |

Test suites, all green in this tree:

| Suite | Tests | Result |
| --- | --- | --- |
| `krida-core` unit | 107 | **Passed** |
| `krida-agent` unit | 100 (1 ignored) | **Passed** |
| `krida-server` unit | 54 | **Passed** |
| `krida-server` engine | 15 | **Passed** |
| `krida-server` HTTP integration | 27 | **Passed** |
| `krida-core` doctest | 1 | **Passed** |

The ignored test is the pre-existing hardware test that needs a physical device change; it is unchanged by
this stage and is still listed under §12.

The budget check is close on JavaScript — 195.6 of 200 KiB after adding the inventory screen, the dialogs and
the shared table and pager primitives. It passes, and the next stage that adds a screen should expect to
reclaim space rather than spend the 4 KiB that remains.

### 10.2 What was implemented

**Domain (`krida-core`).** `asset.rs` holds what the register is allowed to say: `AssetState`
(`in_stock` / `assigned` / `retired`), the seven observations, and `observe()` — a pure function of the
register row and where the fleet reports the serial. `normalise_serial` lives in `device.rs` beside the
identity tier it has to agree with, and rejects the placeholders agents emit (`N/A`, `none`, `unknown`,
`default string`) rather than storing a serial that will match half the venue.

**Schema.** `0005_asset_register.sql` adds `assets` with `CHECK` constraints on category, state and the
assigned/`pc_id` pairing (an assigned row always names its PC, and no other state does), a partial unique
index on `lower(serial)` for live rows, and `ON DELETE RESTRICT` on the PC so a PC with a unit assigned to
it cannot be deleted out from under the register. `0006_inventory_lookup.sql` adds
`devices_stable_key_lower_idx` (§10.5).

**Server.** `paging.rs` owns page size, offset and direction for every list and refuses bad input rather than
clamping it; `assets.rs` owns register policy (validation, the state machine, the audit entry, the
`fleet.changed` publication) and `routes/assets.rs` translates HTTP. `store.rs` gained the asset queries with
their lateral serial lookup and the shared `attention` predicate, and the fleet and alert lists moved onto the
same paging rules. `extract.rs` gained `QueryParams<T>` so a malformed query string is a named `400` rather
than a framework rejection with no code.

**Dashboard.** The tables became server-driven: the fleet and inventory screens send `q`, their own
filters, `sort`, `dir`, `limit` and `offset`, the alert queue sends its filter set and paging, and every
screen keeps that state in the URL so a view can be shared, bookmarked and reloaded. New primitives: a sortable `Th`, a pager that reports `total`, a toolbar and
a `Textarea`. New screens and dialogs: `InventoryPage` (register, edit, assign, unassign, retire, restore),
`AssetDialog` and `AssignDialog`, the observation badges, and the "Registered to this PC" panel on PC detail.
The fleet screen's device table gained a "Register" action that the server may refuse with
`device_has_no_serial`, which the dialog explains instead of hiding the button.

### 10.3 Functional tests

| Test | Method | Result |
| --- | --- | --- |
| The fleet list searches, filters, sorts and pages | Automated: unpaged default reports `total`; `q=brav` is a case-insensitive substring, not a prefix; status filter; each sort code; `limit`/`offset` boundaries; the last page is not short by accident | **Passed** |
| The alert queue combines filters and pages | Automated: `state` + `severity` + `kind` + `pc_id` + `q` compose, the count matches the rows, and an unrecognised value is a `400` | **Passed** |
| A peripheral can be registered, edited, assigned, unassigned, retired and restored | Automated: `the_asset_register_is_audited_conflict_aware_and_permission_gated` drives the whole lifecycle and asserts the state and observation after each step | **Passed** |
| The register matches what the agents report | Automated: two PCs, one `serial:KB-001` device; registering `kb-001` reads `plugged_in`, assigning it to the reporting PC reads `in_place`, assigning it elsewhere reads `moved` | **Passed** |
| A device with a serial can pre-fill the register | Automated: the PC detail device is registered through `device_id`, the serial and category arrive filled, and a second registration of the same unit is 409 `serial_taken` | **Passed** |
| Empty, loading and error states | The screens render a named empty state with a clear-filters action and an error state with a retry, but no browser run drove either: the fixture always had rows and the server never failed on purpose | **Partially implemented** |
| A filtered view is a URL | Browser run: `/inventory?pc_id=…` narrowed to one row; the address bar carried every filter. That a manual reload reproduces the view follows from the filters being read from the URL, but the reload itself was not performed | **Partially implemented** |
| Inventory renders at 100 units | Browser run (100-PC, 198-device, 100-asset fixture): 100 units across two pages at the 50-row default, "Plugged in, unassigned" badges on the registered-and-reported rows, and a pager that reports 100 | **Passed** |
| "Needs attention" selects the disagreement | Browser run: the filter narrowed 100 → 98 — the two units above PC-098 are in stock and reported by nobody, which is not a disagreement — and dropped to 97 after one assignment in the UI | **Passed** |
| An assignment made in the UI updates both screens | Browser run: assigning `PERF-001` to `PC-PERF-001` toasted the PC name, changed the badge to "In place", and the PC detail showed the unit under "Registered to this PC" with "Assigned" and "In place" | **Passed** |
| `fleet.changed` refreshes without a manual reload | Automated: `fleet_changes_reach_a_subscribed_dashboard_socket` drives a subscribed WebSocket through an asset registration, assignment, session start, policy change and PC revocation, asserting `fleet.changed` frames for `assets`, `sessions`, `settings` and `pcs`, and that a refused duplicate registration emits no frame before the next successful mutation. The client invalidates the fleet and inventory queries on receipt (`live.test.ts` pins the message shape). A second browser tab was not watched | **Passed** |
| The live channel still delivers alerts | Automated: `an_alert_reaches_the_dashboard_as_it_is_raised_and_changed` is unchanged and still asserts frame ↔ REST shape agreement | **Passed** |

### 10.4 Security tests

The full matrix is in `SECURITY.md` §12.1, Stage 08 block. Summary: register reads need `view_fleet` and
mutations need `manage_devices`, so a viewer can see the register and cannot change it (both asserted); every
mutation is attributed in `audit_log` with `actor_kind=user`; `q` is escaped for `ILIKE … ESCAPE` and bound, so
`%`, `_` and `' OR 1=1 --` are data; `sort` is a lookup, never interpolation; `limit`/`offset`/`dir`/`state`/
`category`/`pc_id` are refused when unrecognised; an agent credential cannot reach the inventory surface
(401); and the routes raise no alerts of their own.

### 10.5 Performance

Measured on a fixture built **through the product's own APIs** — 98 PCs enrolled, 198 device events and
heartbeats, 100 peripherals registered — then timed with a real session over loopback, nine samples per
endpoint, whole-HTTP-call wall clock. 2026-12-15, Windows 11 x64, **debug** build, Xeon E-2146G, 31.8 GiB,
PostgreSQL 16 in Docker. Full method in `TESTING_STRATEGY.md` §5.8.

| Endpoint | Median | p90 | Max |
| --- | --- | --- | --- |
| `GET /pcs?limit=50` | 31 ms | 40 ms | 52 ms |
| `GET /pcs?limit=50&sort=last_seen&dir=desc` | 21 ms | 28 ms | 30 ms |
| `GET /inventory?limit=50` | 42 ms | 52 ms | 53 ms |
| `GET /inventory?limit=50&attention=true` | 39 ms | 52 ms | 58 ms |
| `GET /inventory?limit=50&category=keyboard` | 25 ms | 27 ms | 27 ms |
| `GET /alerts?limit=50&state=open` | 23 ms | 27 ms | 39 ms |
| `GET /overview` | 5 ms | 16 ms | 19 ms |

Every list is inside the 250 ms budget with margin — the worst sample of the set is 58 ms. The measurement
also found a real defect: the unfiltered inventory page was **93 ms** before the index, because the per-row
serial lookup was a sequential scan of `devices` and the page cost grew as assets × devices. With index and
bitmap scans unavailable to the planner, `EXPLAIN (ANALYZE, BUFFERS)` shows `Seq Scan on devices` with
`Rows Removed by Filter: 197` on each of 100 loops (35 ms of SQL); with `0006`'s index it is an index scan,
one row per loop (19 ms of SQL). D-046 records the fix and the 42 ms it produced. These are debug-build,
single-machine numbers for 100 assets; nothing here is a capacity claim for a venue with 500 assets.

### 10.6 Defects found during the stage and fixed

1. **The pager and the rows disagreed.** `count_assets` counted the filtered set but the page query applied
   the serial join, so `attention=true` reported a total of 100 while rendering 97 rows. Both now share
   `ASSET_SEEN_JOIN` and the same predicate.
2. **The inventory page grew with the dataset.** 93 ms for the unfiltered page against 31 ms for the same
   page filtered by category was the shape of a per-row scan; the index in `0006` fixed it (§10.5).
3. **A unit with no serial is not "in stock and fine".** The first version of the test expected `in_stock`;
   the domain rule returns `unobservable`, because a catalogue row that the fleet can never confirm is not
   an observation about presence. The test was corrected to the rule, not the rule to the test.
4. **Dialogs that "open" with props needed `setState` in an effect**, which the lint rule
   `react-hooks/set-state-in-effect` correctly rejects. They are now mounted only while open and take their
   initial state from props, so there is no effect to synchronise.
5. **`assert_eq!(…, bool)` in a paging test** and a doc comment followed by a blank line both failed
   `clippy -D warnings`. Fixed in place; no lint is allowed to be silenced for a test.

### 10.7 Not tested or blocked in this stage

- **Concurrent assignment was not exercised in Stage 08 (closed post-1.0.0).** `assign_asset` takes
  `SELECT … FOR UPDATE` inside a transaction; the concurrent HTTP race is now driven against real
  PostgreSQL by `concurrent_assignments_of_one_peripheral_are_serialised` (D-071, §27).
- **Serial matching against real Windows serials is untested.** The fixtures use synthetic serials minted by
  the seeding scripts, and the hardware run of Stage 02/03 has no register behind it. A real `USB\VID…`
  serial string goes through `normalise_serial` in unit tests only.
- **500-asset and 1 000-device scale is unmeasured.** 100 assets is the fixture; the query plan should
  hold, and that is an expectation, not a measurement.
- **No assistive-technology pass on the new dialogs.** The register and assign dialogs are built with Radix
  primitives and keyboard operation was checked by hand, but NVDA/TalkBack have not run against them. The
  Stage 07 gap is not closed.
- **Chromium only**, and nothing narrower than 1024 px. The inventory table adds a third wide table; its
  horizontal behaviour at 1024 px was checked visually, not at other widths.
- **The inventory has no import/export (resolved post-1.0.0).** Stage 09 added event and audit
  CSV export; neither imports, and neither touches the register. Post-1.0.0 (D-081, §37) the register
  gained a filtered CSV export and an atomic CSV import with template; see §37 for limits.
- **`attention` raises no alert.** The predicate is a view, not a producer: `peripheral_moved` and
  `tamper_suspected` still have rules whose producer is a later stage, and an operator who ignores the
  filter is not reminded (§12.6).
- **The CI workflow is still blocked** — the token lacks `workflow` scope, so every gate above was run
  locally and is reported as such.

---

## 11. Stage 09 verification results

**Objective.** Make history usable: sampled CPU/memory/disk trends with explicit ranges, a searchable event
log with a detail drawer, the administrative audit trail behind its own permission, CSV export of the
filtered result, and retention indicators so an operator can tell an empty screen from a quiet venue.

### 11.1 Quality gate

| Check | Command | Result |
| --- | --- | --- |
| Formatting | `cargo fmt --all -- --check` | **Passed** |
| Lints | `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed**, 0 warnings |
| Rust tests | `cargo test --workspace --features krida-server/integration` | **Passed**, 323 passed, 1 ignored, 0 failed |
| Release build | `cargo build --release -p krida-server` | **Passed** |
| Dependency advisories | `cargo audit` | **Failed** — unchanged from §10.1: `libsqlite3-sys` RUSTSEC-2026-0459 and `rsa` RUSTSEC-2023-0071 are in the lockfile but not in the built graph, and `chrono` RUSTSEC-2026-0543 is an unmaintained warning. No new advisory was introduced by this stage and none is waived |
| Frontend typecheck | `pnpm typecheck` | **Passed**, 0 errors |
| Frontend lint | `pnpm lint` | **Passed**, 0 problems |
| Frontend tests | `pnpm test` | **Passed**, 8 files / 91 tests |
| Frontend build | `pnpm build` | **Passed** |
| Bundle budget | `pnpm bundle:check` | **Passed** — JS 198.8 KiB (200), CSS 6.9 KiB (20), entry 168.0 KiB (180) |

Test suites, all green in this tree:

| Suite | Tests | Result |
| --- | --- | --- |
| `krida-agent` unit | 101 (1 ignored) | **Passed** |
| `krida-core` unit | 111 | **Passed** |
| `krida-server` unit | 60 | **Passed** |
| `krida-server` engine | 16 | **Passed** |
| `krida-server` HTTP integration | 34 | **Passed** |
| `krida-core` doctest | 1 | **Passed** |

The ignored test is the pre-existing hardware test that needs a physical device change; it is unchanged by
this stage and is still listed under §12.

The JavaScript budget is now the binding constraint: **198.8 of 200 KiB**, with 1.2 KiB left. It passes,
and Stage 10 has to reclaim space before it adds a screen. The component itself is not the cost — the chart
is 60 lines of SVG with no dependency — the cost is the shared schema and query layer growing.

### 11.2 What was implemented

**Protocol (`krida-core`).** `HeartbeatRequest` gained an optional `health: HealthSample`, serialised only
when present, so an older agent's heartbeat is byte-identical to what it sent before. `HealthSample::validate`
applies the same `field_out_of_range` bounds as the rest of the protocol (percentages 0–100, used ≤ total,
available ≤ total) and computes `memory_used_percent` / `disk_free_percent` server-side, because a ratio is
the server's claim and not the agent's.

**Agent.** `HealthSnapshot::to_wire_sample()` converts the collector's reading to the wire type, and
`link::poll` now takes the last sample so the heartbeat can carry it. The sampler's interval (60 s) is
independent of the heartbeat (15 s), so the agent offers the same sample up to four times and the server
deduplicates it.

**Schema.** `0007_health_history.sql` creates `host_samples` keyed `(pc_id, sampled_at)` with `CHECK`
constraints on every measurement and `ON DELETE CASCADE` from `pcs`. That primary key does double duty:
it is the `ON CONFLICT` target for a repeated heartbeat and the index the series query uses, so the only
extra index in the migration is `host_samples_sampled_idx` for the retention purge.

**Server.** `routes/history.rs` owns the health series and the audit trail; `routes/events.rs` was rewritten
around a shared `ParsedQuery` so the page and the export validate filters the same way; `store.rs` gained
`host_series`, `host_sample_range`, `insert_host_sample`, `list_audit`, `count_audit`, `audit_range`,
`event_range`, `purge_events` and `purge_host_samples`. The maintenance sweep now purges events and samples
after closing alerts. Every history response carries its retention envelope.

**Dashboard.** A `HealthCard` on PC detail (three SVG polylines, range selector, gap-aware, retention in the
caption), `EventsPage` with free-text search, kind/PC filters, a detail drawer showing the agent's payload
verbatim, keyset paging and an export link, and `AuditPage` with search, paging, an export link and the
never-purged note. The chart maths lives in `lib/healthChart.ts` so the gap rule is testable without a
renderer.

### 11.3 Functional tests

| Test | Method | Result |
| --- | --- | --- |
| A repeated heartbeat stores one sample per timestamp | Automated: the same `sampled_at` posted twice; `count(*) = 1` asserted in the database | **Passed** |
| Percentages are computed, not echoed | Automated: 4 GiB of 8 GiB reads 50 %, 25 GiB free of 100 GiB reads 25 %, within `1e-6` | **Passed** |
| An outage is a gap, not a zero | Automated (HTTP + web): buckets with no samples carry `samples: 0` and null measurements; the chart splits the path there instead of interpolating | **Passed** |
| Every range maps to its bucket step | Automated: `every_range_is_a_bounded_series` asserts each allow-list code divides into whole buckets and stays within 168 points; `range=5m` is `invalid_range`; an unknown PC is 404 | **Passed** |
| Events search and filter | Automated: `q` matches the payload text, the event kind and the PC name (all three asserted), `q=no-such-device` is empty, `kind` narrows to one event and an unknown kind is `invalid_kind`; keyset paging and its invalid-input matrix are in the same suite | **Passed** |
| The export is the filtered result | Automated: `q=test keyboard` yields the header plus exactly the matching row; `limit=1` on the export still returns the whole filtered result; the audit export carries its columns and ignores `limit`/`offset`; both send `Content-Disposition: attachment` | **Passed** |
| The audit trail filters | Automated: by action, by actor (every returned row is that operator's), and by free text; total and page agree; an unknown action returns an empty page, not an error | **Passed** |
| Retention is enforced | Automated: one event and one sample written on each side of the configured 365-day and 90-day boundaries, one sweep, out-of-window rows gone and in-window rows kept; every response reports the window and its oldest row | **Passed** |
| A health series renders in the browser | Browser run on the 2.7 M-sample fixture: the dense PC at `24h` shows 96 buckets, three series and "All 96 buckets carry a reading" before the deliberate outage | **Passed** |
| A recorded outage renders as a gap | Browser run: after deleting a three-hour block the caption reads "85 of 96 buckets carry a reading; the gaps are outages, not zeroes", and every series has a visible break | **Passed** |
| The event drawer shows the agent's payload | Browser run: `Inspect` opens the report with the event id, PC, receipt time and the payload JSON verbatim | **Passed** |
| Export downloads a real file | Live probe: `200`, `text/csv`, `attachment; filename="krida-events-…csv"`, 2 001 lines for the 2 000 filtered events; the audit export returns its two matching sign-ins | **Passed** |
| Empty and error states on the new screens | The components render named empty states with the retention sentence; no browser run forced a server failure on these three screens | **Partially implemented** |
| A technician sees none of the admin surface | Browser run as technician: no Export button on `/events`, no Audit entry in the sidebar, `/audit` renders the permission refusal without fetching | **Passed** |
| Saved views are URLs | The filters live in `useSearchParams` with `replace: true`, so a typed query does not push history entries; a manual reload of a filtered URL was not performed on these screens | **Partially implemented** |

### 11.4 Security tests

The full matrix is in `SECURITY.md` §12.1, Stage 09 block. Summary: reading history needs `view_fleet`,
exporting it needs `export_data`, and reading the audit trail needs `view_audit` — three separate decisions,
each asserted for viewer, technician, manager and owner; both exports write an audit entry naming the
filters; the range is an allow-list and the bucket size is the server's; the event search and the audit
`q`/`actor` filters are escaped for `ILIKE … ESCAPE` and bound, with `target` an exact match; a heartbeat
that names another PC in its body still writes the sample against the credential; the export row cap is
20 000 and paging parameters are ignored, so a filter cannot be used to pull the table; and every CSV field
is RFC 4180 escaped with a leading-formula guard, which is the one new code path this stage added
specifically because the file leaves the building.

### 11.5 Performance

Measured against a **synthetic** 2.7 M-row history (90 days for 101 PCs; one PC at one-minute density) seeded
with SQL in the shape the heartbeat writes, five samples per request over loopback with a real session.
2026-12-15, Windows 11 x64, **debug** build, Xeon E-2146G, 31.8 GiB, PostgreSQL 16 in Docker. Full method
in `TESTING_STRATEGY.md` §5.9.

| Request | Median | Max | Payload |
| --- | --- | --- | --- |
| `GET /pcs/{dense}/health?range=15m` | 29 ms | 31 ms | 2.1 KiB |
| `GET /pcs/{dense}/health?range=1h` | 34 ms | 54 ms | 8.1 KiB |
| `GET /pcs/{dense}/health?range=24h` | 39 ms | 52 ms | 13.1 KiB |
| `GET /pcs/{dense}/health?range=7d` | 44 ms | 59 ms | 22.8 KiB |
| `GET /pcs/{dense}/health?range=90d` | 95 ms | 124 ms | 12.5 KiB |
| `GET /pcs/{sparse}/health?range=90d` | 42 ms | 61 ms | — |
| `GET /events?limit=50` | 26 ms | 33 ms | — |
| `GET /events/export?q=Synthetic` (2 000 rows) | 231 ms | — | 560 KB |

The worst sample is 124 ms, inside the 250 ms budget, and the payload never exceeds 23 KiB because the
server buckets the series. `90d` is the slowest request because its buckets aggregate the whole 129 601-row
history for that PC even though it returns 90 points — that is a deliberate trade for a trend chart, not a
regression. The export is a single 231 ms response for 2 000 rows; the 20 000-row cap and truncation
marker are correctness-tested post-1.0.0 (D-076, §32), while latency at the cap under concurrent load
remains **Not tested**.

### 11.6 Defects found during the stage and fixed

1. **The event table pushed its own last column off the screen.** At 920 px the fixed widths summed to more
   than the content area, so the PC column collapsed to three-line wrapping and `Inspect` was clipped. The
   `Received` column was removed — the drawer already shows it — and the remaining widths were rebalanced;
   the table now fits at the browser's default width.
2. **`segments` exported from a component file failed `react-refresh/only-export-components`.** The chart
   maths moved to `lib/healthChart.ts`, which is also where it belongs: the gap rule is now testable
   without mounting React.
3. **The export link carried `limit=50`.** The audit link dropped paging parameters and the events link did
   not, so the URL implied a page it was not exporting. Both now drop `cursor`/`limit`/`offset`, and the
   contract test asserts it.
4. **A raw CSV field can execute in a spreadsheet.** An RFC 4180 escape is not enough: a cell beginning `=`,
   `+`, `-` or `@` is a formula to Excel, and both PC names and agent-reported device names reach these
   files. `csv_field` now prefixes those bytes with a quote, with unit tests for each character.
5. **The health caption claimed outages that did not exist.** It always read "96 of 96 buckets carry a
   reading; the rest are outages", which is nonsense when the rest is zero. It now reads "All 96 buckets
   carry a reading" when nothing is missing.
6. **`SECURITY.md` said managers cannot view the audit trail.** `rbac.rs` grants `view_audit` and
   `export_data` to managers and its own tests assert it. The documentation was wrong, not the code; the
   table was corrected.

### 11.7 Not tested or blocked in this stage

- **No release-build measurement.** Every number above is a debug build, which bounds nothing except
  relative comparisons.
- **The 20 000-row export cap was untested (resolved post-1.0.0).** Both exports now seed 20 001 matching
  rows and assert exactly 20 000 data rows plus a final `# TRUNCATED` marker row, with the audit entries
  recording `rows = 20000` and `truncated = true` (D-076, §32). Latency at the cap under concurrent load
  remains **Not tested**.
- **Concurrent history readers are unmeasured.** One client issued the requests; throughput is unknown.
- **Retention was not exercised over real elapsed time.** The purge is covered by a test that writes rows on
  both sides of the boundary and sweeps once; no server ran for 90 days.
- **No agent on real hardware sent a health sample.** The wire type, conversion and ingestion are covered by
  tests, and the fixture writes rows the heartbeat would write, but no physical PC reported its own vitals to
  a running server in this stage. The Stage 02/03 hardware machine is not enrolled in a live venue.
- **No assistive-technology pass on the new screens.** The chart exposes `role="img"` with a text summary
  per series and the drawer is a Radix dialog, but NVDA/TalkBack have not run against them.
- **Chromium only**, at the default 920×600 viewport. The chart at narrow widths and the drawer at 1024 px
  were checked visually only.
- **The audit trail is not searchable by date in the UI.** The server accepts `since`/`until`; the screen
  exposes free text and paging only.
- **The CI workflow is still blocked** — the token lacks `workflow` scope, so every gate above was run
  locally and is reported as such.

---

## 12. Stage 10 verification results

**Objective.** Tie equipment to the customer who rented the PC, and make the disconnection policy explicit,
opt-in and observable — without giving the server a way to restrict a gaming machine.

### 12.1 Quality gate

| Check | Command | Result |
| --- | --- | --- |
| Formatting | `cargo fmt --all -- --check` | **Passed** |
| Lints | `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed**, 0 warnings. Two pre-commit failures were fixed, not silenced: an orphaned doc comment and two elidable lifetimes |
| Rust tests | `cargo test --workspace --features krida-server/integration` | **Passed**, 344 passed, 1 ignored, 0 failed |
| Release build | `cargo build --workspace --release` | **Passed** (3 m 32 s) |
| Dependency advisories | `cargo audit` | **Failed** — unchanged from §10.1/§11.1: `libsqlite3-sys` RUSTSEC-2026-0459 and `rsa` RUSTSEC-2023-0071 are in the lockfile but not in the built graph, and `chrono` RUSTSEC-2026-0543 is an unmaintained warning. Stage 10 added no dependency (it removed one) |
| Frontend typecheck | `pnpm typecheck` | **Passed**, 0 errors |
| Frontend lint | `pnpm lint` | **Passed**, 0 problems |
| Frontend tests | `pnpm test` | **Passed**, 12 files / 119 tests |
| Frontend build | `pnpm build` | **Passed** |
| Bundle budget | `pnpm bundle:check` | **Passed** — JS 199.8 KiB (210), CSS 7.2 KiB (20), entry 160.2 KiB (180) |

Test suites, all green in this tree:

| Suite | Tests | Result |
| --- | --- | --- |
| `krida-core` unit | 124 | **Passed** |
| `krida-agent` unit | 101 (1 ignored) | **Passed** |
| `krida-server` unit | 60 | **Passed** |
| `krida-server` engine | 18 | **Passed** |
| `krida-server` HTTP integration | 40 | **Passed** |
| `krida-core` doctest | 1 | **Passed** |

### 12.2 The bundle question, answered by measurement

Stage 09 closed at 198.8 of 200 KiB with a stage's worth of screens to add. The entry chunk was attributed
with a sourcemap build before anything was changed: `zod` 361 KiB of raw sources, `react-dom` 620,
`react-router` 365, `@tanstack/query-core` 148, Radix menu/tooltip/dialog + floating-ui ~200, `src` 277.

- **Reclaimed:** `sonner` was removed. Two functions and a host do not justify a dependency; `lib/toast.ts`
  (module store, `useSyncExternalStore`) plus `components/Toaster.tsx` replace it with 11 tests, and the
  four call sites now import `../lib/toast`.
- **Rejected after measuring:** binding Zod's constructors by name instead of importing the `z` namespace,
  to shed the JSON-Schema converters. The measurement was byte-identical — the converters stay reachable
  through `v4/classic/external.js` and the package exposes no `./v4/classic/*` subpath — so the change was
  reverted rather than kept for appearance.
- **Then, and only then:** the total ceiling moved 200 → 210 KiB with the numbers as the reason (D-051). The
  entry (180) and CSS (20) ceilings are untouched.

### 12.3 What was implemented

**Domain (`krida-core`).** `session.rs` holds `CustomerSession`, `SessionEndReason`
(`customer_left`/`operator_ended`/`pc_offline`), `SessionEquipmentState` (`verified`/`missing`/`unverified`),
`DisconnectionPolicy` with its derived `escalate_after_secs()`, the pure `evaluate(now, policy, session,
last_seen)`, and validators for the customer label and the extension minutes. Three alert kinds were added
(`SessionInterrupted` warning, `SessionDisconnected` critical, `SessionEquipmentMissing` warning) with
`AlertKind::ALL` so completeness can be asserted rather than counted; `Permission::ManageSessions` joined the
matrix; `HeartbeatResponse` gained an optional `session: SessionNotice`.

**Schema (`0008_customer_sessions.sql`).** `customer_sessions` with `CHECK` constraints on the end reason and
a **partial unique index** on `pc_id` where `ended_at IS NULL`; `session_equipment` keyed
`(session_id, asset_id)`; a single-row `venue_settings` (`CHECK (id)`) whose `updated_at`/`updated_by` stay
null until someone actually changes the policy; `alerts.session_id` with a partial index; and three rule
seeds, one per new kind.

**Server.** `sessions.rs` is the service layer — start (which takes the desk check inside the same
transaction), extend, end, `equipment_check`, `notice` and `reconcile_policy`. `routes/sessions.rs` exposes
the five endpoints and computes `duration_secs`/`overdue` server-side; `routes/settings.rs` owns
`/settings/policy` (read: `view_fleet`; write: owner, audited as `settings.policy` with the previous values
in metadata); `routes/agent.rs` answers the heartbeat with `sessions::notice(…)`; `engine.rs` calls
`reconcile_policy` in the sweep. `store.rs` gained the customer-session section, `create_session_alert`,
`alerts_for_session` and `venue_policy`.

**Dashboard.** `SessionsPage` (board with state/PC/search filters in the URL, row menus, start/extend/end
dialogs, a detail drawer showing the desk check and the session's alerts, duration/average in the header),
`SettingsPage` (the policy card and the editable alert-rule table), `PcSessionCard` on PC detail,
`lib/session.ts` for the timing rules (`sessionTiming`, `EXTENSION_MINUTES`), `lib/dateRange.ts` for the new
audit date range, and a `DateInput` control. `live.tsx` invalidates sessions/policy on `fleet.changed`.
`/rules` is now a redirect and `RulesPage.tsx` was deleted.

### 12.4 Functional tests

| Test | Method | Result |
| --- | --- | --- |
| One live session per PC | Automated: a second `POST /sessions` on the same PC → 409 `pc_busy`, and the board still reports one active session | **Passed** |
| Start → extend → end, with durations | Automated: the session moves 60 → 90 minutes, `duration_secs` matches, the end records `customer_left` and the row is immutable afterwards | **Passed** |
| The desk check finds missing equipment | Automated: a desk missing `KB-02` raises one `session_equipment_missing` alert naming the unit, and the detail's `equipment[]` carries all three states | **Passed** |
| A desk with no serial is `unverified`, not `missing` | Automated (contract) + schema `CHECK`: the state parses and stores, and raises no alert | **Passed** |
| Illegal transitions | Automated: second end → 409 `session_ended`; extend after end → 409; unknown session → 404; `end_reason=pc_offline` from a caller → 400 | **Passed** |
| The policy does nothing while disabled | Engine test `a_disabled_policy_reports_nothing_about_a_silent_session`: a silent live session produces no alert and no timestamps | **Passed** |
| The policy warns, then escalates, once each | Engine test `the_policy_warns_then_escalates_once_and_never_touches_the_machine`: warning at the threshold, escalation after the grace, one alert each, the session still open and the PC untouched | **Passed** |
| The heartbeat carries the notice | Automated: a live session yields `session.state=running` with the customer and the planned end; after the warning it reads `warned`; a PC with no session gets `null` | **Passed** |
| The whole lifecycle through the UI | Browser run on the Stage 09 fixture: start on an offline PC, extend by 30 minutes, end as `customer_left`, then filter the board to `ended` and see the row with its duration | **Passed** |
| Every transition reaches the audit trail | Browser run on `/audit`: `session.start`, `session.extend`, `session.end` against `tech@krida.local` with the session id | **Passed** |
| The policy saves and is recorded | Browser run: enable the policy with a 3-minute warning and 4-minute grace → toast "Disconnection policy enabled", `/audit` shows `settings.policy — Settings disconnection_policy`, and the restarted server then raised `session_interrupted` for three seeded offline sessions on its first sweep | **Passed** |
| The audit trail filters by date | The server already accepted `since`/`until`; the screen gained a From/To pair that expands a local calendar day to UTC instants (`lib/dateRange.ts`, 4 unit tests). No browser run selected a date | **Partially implemented** |
| Both exports state their row cap | `export_limit` now rides both list envelopes; the audit screen names the shortfall when `total > export_limit`. Not exercised with a filter matching 20 000+ rows | **Partially implemented** |
| An alert rule edits and persists | The rule dialog moved to `/settings`; the browser run read the seeded rules and the save path is covered by the Stage 06 tests. No rule was edited in this run | **Partially implemented** |

### 12.5 Security tests

The full matrix is in `SECURITY.md` §12.1, Stage 10 block. Summary: session reads reuse `view_fleet` while
start/extend/end need `manage_sessions` (owner, manager, technician) and a viewer gets 403 from all three;
the policy is owner-only to write, readable by anyone who can see the fleet, and audited with what it
replaced; the desk check cannot be posted by a caller because it is derived from the register and the fleet;
the end reason is a closed set and `pc_offline` — the server's own conclusion — is not accepted from a
client; the customer cannot end their own session because no customer identity or endpoint exists; and the
policy has no code path that ends a session or reaches a machine. Of the two session races, concurrent
starts are driven against real PostgreSQL by
`concurrent_session_starts_on_one_pc_leave_one_active_session` (D-071, §27), and two operators ending
one session at once are driven by `concurrent_session_ends_leave_one_winner_and_one_audit_entry`
(D-074, §30).

### 12.6 Performance

Measured on the Stage 09 fixture plus 506 seeded sessions: 2026-12-15, Windows 11 x64, **debug** build,
Xeon E-2146G, 31.8 GiB, PostgreSQL 16 in Docker, loopback. Method in `TESTING_STRATEGY.md` §5.10.

| Request | Median | Max | Payload |
| --- | --- | --- | --- |
| `GET /sessions?state=active` | 24.5 ms | 28.4 ms | 1.8 KiB |
| `GET /sessions` (every session, first page) | 44.4 ms | 45.3 ms | 22.0 KiB |
| `GET /sessions/{id}` | 24.8 ms | 27.8 ms | 0.4 KiB |
| `GET /settings/policy` | 22.6 ms | 25.8 ms | 0.2 KiB |
| `POST /sessions` (start, with desk check) | 33.6 ms | 39.4 ms | — |
| `POST /sessions/{id}/extend` | 32.1 ms | 33.0 ms | — |
| `POST /sessions/{id}/end` | 38.4 ms | — | — |

Every figure sits on a ~22 ms floor that a single-row read also pays, so the request path — not the new
queries — dominates. The unfiltered board is the only request that grows with data and it stays well inside
the 250 ms list budget.

### 12.7 Defects found during the stage and fixed

1. **`alert_rules_are_data…` asserted a literal rule count.** `assert_eq!(rules.len(), 6)` failed the moment
   three alert kinds were added. The test now checks both directions against `AlertKind::ALL`: every kind has
   a rule, and no rule exists for a kind that does not.
2. **A policy test asserted the wrong behaviour for a future heartbeat.** The code clamps a future
   `last_seen` to zero silence — the machine *did* report — and the test expected a warning. The code was
   right; the test's expectation and its name were wrong, and both were rewritten with the trade-off stated.
3. **`venue_settings.updated_at` claimed a change nobody made.** It was `NOT NULL DEFAULT now()`, so the
   settings screen rendered "changed at migrate time". The column keeps its default and `policy_updated_at`
   reports `null` until `updated_by` is set, which only a real write does.
4. **The session board's footer counted the wrong thing.** It read "N active sessions" where `N` was the
   page total, so an `ended` filter claimed live sessions that did not exist. It now reports total, active and
   average separately and hides itself when the board is empty.
5. **Clippy failures were real, not noise.** An orphaned doc comment (a constant described but never
   declared) and two elidable lifetimes were fixed at the cause.

### 12.8 Not tested or blocked in this stage

- **No release-build measurement.** Every latency above is a debug build.
- **Concurrent front-desk operators were not exercised in Stage 10 (closed post-1.0.0).** Two starts on
  one PC are settled by a partial unique index; the simultaneous insert race, winner/loser responses and
  single audit row are now driven by `concurrent_session_starts_on_one_pc_leave_one_active_session`
  (D-071, §27). Two operators ending one session at once are driven by
  `concurrent_session_ends_leave_one_winner_and_one_audit_entry` (D-074, §30).
- **No physical PC in a session.** The desk check ran against the fixture fleet (seeded devices), not against
  an agent reporting a real keyboard being unplugged during a rental.
- **The heartbeat notice was never rendered by an agent.** The wire type, the server's notice and its states
  are covered by tests; no agent UI displays the session because none exists yet.
- **The audit date range and the export-cap warning were not driven in a browser.** Both are unit- and
  contract-tested; the browser run did not type a date or page to a filter matching more than 20 000 rows.
- **No assistive-technology pass on the new screens.** The dialogs are Radix, the board is a table with row
  menus; NVDA/TalkBack have not run against them.
- **Chromium only**, at the default viewport.
- **The CI workflow is still blocked** — the token lacks `workflow` scope, so every gate above ran locally.

---

## 13. Stage 11 verification results

**Objective.** Close the gaps five stages deferred: one authorisation matrix instead of a permission test per
stage, request limiting that is not limited to the login path, a body cap on every route, and a pass over the
things a security pass should have caught already — logging, dependencies, transport defaults and the
attack surface itself.

### 13.1 Quality gate

| Check | Command | Result |
| --- | --- | --- |
| Formatting | `cargo fmt --all -- --check` | **Passed**, 0 differences |
| Lints | `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed**, 0 warnings. Two `clippy::print_stdout` denials in the new measurement tests were answered with a documented `#[allow]` on the measurement (printing is the result) rather than by deleting the measurement |
| Rust tests | `cargo test --workspace --features krida-server/integration` | **Passed**, 375 passed, 3 ignored, 0 failed |
| Release build | `cargo build --release -p krida-server --bin krida-server` | **Passed** (1 m 12 s) |
| Dependency advisories | `cargo audit` | **Failed** — unchanged from §10.1/§11.1: `libsqlite3-sys` RUSTSEC-2026-0459 and `rsa` RUSTSEC-2023-0071 are in the lockfile and not in the built graph; `chrono` RUSTSEC-2026-0543 is unmaintained. Reachability re-verified, not copied (§4.2 of `SECURITY.md`) |
| Frontend typecheck | `cmd /c "pnpm typecheck"` | **Passed**, 0 errors |
| Frontend lint | `cmd /c "pnpm lint"` | **Passed**, 0 warnings |
| Frontend tests | `cmd /c "pnpm test"` | **Passed**, 119 tests across 12 files |
| Frontend build | `cmd /c "pnpm build"` | **Passed** |
| Bundle budget | `cmd /c "pnpm bundle:check"` | **Passed** — 199.8 (210) KiB JS, 7.2 (20) KiB CSS, 160.2 (180) KiB entry |

The three ignored tests are the two Stage 11 cost measurements plus the pre-existing hardware-gated agent
test. They are ignored because a timing assertion fails on a loaded machine for reasons unrelated to the code,
so the numbers live in `TESTING_STRATEGY.md` §5.11 with the command that produced them.

### 13.2 What was implemented

**One table that says who may call what** (`crates/krida-server/src/routes/catalogue.rs`, D-053). 45 routes,
each with its method, full path and `Access`: anonymous, session, named permissions, agent credential or
WebSocket ticket. The table is enforced inside `AuthUser::from_request_parts`, so the decision happens before
any handler and before any body is parsed. Handlers keep their `require` call as a second local statement; the
table can only add a refusal.

**A per-address token-bucket limiter** (`crates/krida-server/src/ratelimit.rs`, D-052). Three classes —
login 10/min, agent 300/min, API 600/min — checked in middleware before the router. 4 096 tracked addresses
with LRU eviction, continuous refill, `429` + `Retry-After` + `rate_limited`, unclassified paths (`/healthz`,
the static assets) unlimited, and it fails open if its mutex is poisoned.

**A hard body cap.** `MAX_BODY_BYTES` is 512 KiB. A declared `Content-Length` over the cap is refused `413`
with `Connection: close` by middleware before the body is read; the streaming limit stays as the backstop for a
body that lies about its length.

**State-aware response headers.** HSTS is sent only when the listener terminates TLS (D-054); everything else
is unchanged, and the request span now records the method and the path but never the query string, so the
WebSocket ticket cannot reach a log line.

**A ticket check that precedes the upgrade.** `/api/v1/ws` redeems its ticket before any upgrade parsing; a
dashboard cookie alone answers `401`.

**Two scans that run as tests** (`crates/krida-server/tests/security.rs`, because CI is still blocked): the
catalogue and the router must declare the same routes in both directions, no tracked file may contain a
credential-shaped string, and no tracing call may put a credential in a structured field.

### 13.3 Functional tests

| Test | Method | Result |
| --- | --- | --- |
| Every catalogued route answers the access it declares | 45 routes × 4 roles × no credential | **Passed** |
| A permitted request still succeeds through every layer | Login, fleet read, session board, policy read/write, exports | **Passed** |
| `429` does not disturb unrelated traffic | 2/1/3 budget under test; `/healthz` answered 12 times through a spent login budget | **Passed** |
| The limiter refills | Unit tests: capacity, refill across time, separate classes, separate addresses | **Passed** |
| An oversized body is refused | Declared 512 KiB + 1 → `413`; undeclared over-cap body cut off | **Passed** |
| The live socket accepts a real ticket | Stage 07 test suite still green after the reordering | **Passed** |
| The SPA still serves and routes | Web build + `pnpm test` 119 green; server static handler unchanged | **Passed** |
| Manual probe against a release server | `scripts/smoke/security-probes.ps1` extended with the five Stage 11 checks: all 8 probes **Passed** | **Passed** |

### 13.4 Security tests

The consolidated attack pass lives in `SECURITY.md` §12.1 with method and result per row. Two of its cases found
real defects (§13.6). Summary: authorisation matrix **Passed**; catalogue/router drift **Passed**; cookie-only
socket **Passed**; per-address flood and `Retry-After` **Passed**; body cap **Passed**; HSTS scope **Passed**;
query-string redaction **Passed**; credential and tracing scans **Passed**; TLS listener verification
**Not tested** (no listener was started); limiter under real concurrency **Not tested**; distributed guessing
**Not implemented** (out of reach of an in-process limiter by construction).

### 13.5 Performance

Release profile, measured with two ignored unit tests (`TESTING_STRATEGY.md` §5.11), 2026-12-15, Windows 11
x64, Xeon E-2146G, 31.8 GiB:

| Operation | Cost |
| --- | --- |
| `catalogue::access_for("/api/v1/pcs")` | 279 ns/op |
| `catalogue::access_for("/api/v1/events")` | 788 ns/op |
| `catalogue::access_for("/api/v1/sessions/{id}")` (worst case) | 861 ns/op |
| `RequestLimiter::check` | 122 ns/op |

Both additions together cost under a microsecond on the worst path, against a request floor dominated by a
session `SELECT` and a SHA-256 digest (22 ms in §12.6). No index structure was added to the table because a
linear scan in the hundreds of nanoseconds does not need one.

### 13.6 Defects found during the stage and fixed

1. **Authorisation ran after body parsing.** The matrix sent `{}` to `POST /api/v1/users` as a technician and
   got `400 malformed_payload` instead of `403`: the handler's `require` runs after the extractors, so an
   unauthorised caller learned the body schema before being refused. The catalogue check now runs in the
   authentication extractor, which is the first thing every authenticated route touches. Regression-tested.
2. **The catalogue looked up a path that had already been rewritten.** axum's nested router strips `/api/v1`
   from `Uri`, so the match silently found nothing and enforced nothing for every route in the nest. The lookup
   now reads `OriginalUri`. The same matrix caught it.
3. **A plain `GET /api/v1/ws` answered `400`, not `401`.** axum's upgrade extractor ran before the ticket check
   and complained about the missing upgrade headers, so the refusal named the wrong reason and the ticket was
   never consulted. The upgrade is now extracted manually after the ticket is redeemed.
4. **The credential scan flagged its own sources.** The scanner fired on the sentence in `SECURITY.md` that described
   the pattern it looks for, and then on its own test fixtures the moment that test file became tracked (the
   scan reads `git ls-files`, so an untracked file is invisible to it). The sentence was reworded and the
   needles are now assembled at run time; the rule was not weakened and no path was allow-listed.
5. **The measurement tests broke the lint gate.** `-D warnings` plus the workspace's `print_stdout` denial
   rejected the two ignored measurement tests. They kept their output and gained a documented `#[allow]`, the
   same arrangement `tests/http.rs` already uses for a skipped test's message.

### 13.7 Not tested or blocked in this stage

- **No TLS listener was started.** The HSTS branch is unit-tested and its absence was probed on a plaintext
  listener; certificate verification against a wrong CA, an expired certificate or a hostname mismatch has not
  run. That is S05/S13 work and stays `Not tested`.
- **The limiter was never measured under real concurrency.** Its map is behind one mutex; correctness is
  unit-tested and cost is measured single-threaded (122 ns/op), but a contention run was not performed.
- **Distributed guessing is not addressed.** An in-process, per-address limiter cannot see a caller that rotates
  addresses. The per-email throttle remains the per-account control; the risk is recorded as accepted.
- **No assistive-technology or cross-browser pass.** Still Chromium only, still no screen reader, as in §12.8.
- **The CI workflow is still blocked** — the push token lacks `workflow` scope, so every gate above ran locally
  and the new scans run only when someone runs `cargo test`.
- **`cargo deny check` has still not run** against the grown dependency tree.
- **The live channel's caps were not driven in Stage 11 (resolved post-1.0.0).** The 1 024-ticket and
  64-socket caps are now exercised through the real HTTP and socket paths (D-073, §29).
- **A rewritten exported CSV is still not driven in a browser**, unchanged from §12.8.

---

## 14. Stage 12 verification results

### 14.1 Quality gate

| Check | Result |
| --- | --- |
| `cargo fmt --all -- --check` | **Passed** |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** |
| `cargo test --workspace --features krida-server/integration` | **Passed** — 387 passed, 3 ignored, 0 failed (krida-agent 113 passed / 1 ignored, krida-core 124, krida-server 82 / 2 ignored, security scans 18, integration 44, CLI 5, doctest 1) |
| `cargo build --workspace --release` | **Passed** |
| Web gates (`typecheck`, `lint`, `test`, `build`, `bundle:check`) | **Passed** — 12 files / 119 tests, bundle 199.8 KiB JS (budget 210), 7.2 KiB CSS (budget 20), 160.2 KiB entry (budget 180) |
| `cargo audit` | **Failed** — unchanged triage: `libsqlite3-sys` RUSTSEC-2026-0459 and `rsa` RUSTSEC-2023-0071 are absent from the built graph; `chrono` RUSTSEC-2026-0543 unmaintained with no fixed release (§5.4.1) |
| `cargo deny check` | **Failed** — two findings: three `CDLA-Permissive-2.0` crates (`webpki-root-certs` 1.0.12, `webpki-roots` 0.26.11 and 1.0.12, pulled by `sqlx-core`) are not on the licence allow-list, and `chrono` triggers the unmaintained advisory. The wildcard path-dependency errors (`krida-agent`, `krida-server` depending on `krida-core` without a version) were fixed in this stage by adding `version = "0.1.0"`; `bans` and `sources` now pass, with duplicate-version warnings only |

No licence allow-list or advisory ignore was added in this stage because each is a supply-chain policy decision, not a
performance change; both findings are carried in §19.

### 14.2 What was implemented

- **Simulator (D-055).** `krida-agent simulate` runs N real `Runtime<MockDeviceSource>` instances in one
  process, one OS thread, data directory, configuration, sealed credential, single-use enrolment token,
  machine name and optional loopback source address per simulated PC. `--toggle-ms 0` measures heartbeats
  alone; `--summary-file` writes the run accounting; `--reset` clears prior sim directories; a watchdog
  bounds shutdown.
- **Agent configuration.** `ServerConfig.machine_name` (optional fleet label, defaulting to the host name)
  and `ServerConfig.local_address` (optional source IP, validated as `IpAddr`, applied via reqwest's
  `ClientBuilder::local_address`). The link uses `machine_name` before falling back to the host name.
  `agent.toml.example` documents both fields.
- **Lost-acknowledgement test.** `link.rs` gained a mock mode that commits a batch then fails its response;
  the test asserts the outbox replays it, the mock reports duplicates and the batch settles.
- **Harness scripts** under `scripts/perf/`: `provision-tokens.ps1` (owner credentials from environment
  only), `run-load.ps1` (load level with one-second CPU/memory sampling and optional CSV),
  `recovery-drill.ps1` (server-kill or PostgreSQL-stop outage with DB row-delta loss assertion) and
  `measure-idle.ps1` (idle agent sampler).
- **Documentation.** New [PERFORMANCE.md](PERFORMANCE.md); updates to [ARCHITECTURE.md](ARCHITECTURE.md),
  [TESTING_STRATEGY.md](TESTING_STRATEGY.md), [DECISIONS.md](DECISIONS.md) (D-055),
  [DEVELOPMENT.md](DEVELOPMENT.md), [SECURITY.md](SECURITY.md) and [README.md](../README.md).

### 14.3 Functional tests

| Test | Result |
| --- | --- |
| `cargo test -p krida-agent simulator` — address allocation, loopback-only refusal, last-octet overflow refusal, token trim/truncate, too-few/duplicate tokens, unknown flag before file access, machine names, agent bounds (9 tests) | **Passed** |
| `cargo test -p krida-agent config` — malformed/valid `local_address`, `machine_name` round trip (2 new tests) | **Passed** |
| `a_lost_acknowledgement_replays_the_batch_and_reports_duplicates` in `link.rs` | **Passed** |
| 10 / 30 / 50 / 100 simulated PCs, mixed event workload, 30 s each over pinned TLS | **Passed** — 0 failures, 0 duplicates, 0 dropped, exact `enqueued = delivered + outbox_depth` |
| 100 simulated PCs, heartbeats only, 45 s | **Passed** — 200 heartbeats accepted, 0 failures |
| Server process killed and restarted mid-run (20 agents, 8.3 s outage) | **Passed** — 1 182 / 1 182 events in `device_events`, 0 unexplained loss |
| PostgreSQL container stopped and restarted mid-run (20 agents, 10.3 s outage) | **Passed** — 1 182 / 1 182 events in `device_events`, 0 unexplained loss |
| 30-agent mixed soak, 600 s | **Passed** — 9 146 delivered + 30 outbox = 9 176 enqueued, 0 failures/duplicates/dropped, DB +9 146 rows, server memory flat |
| Idle agent window, 808.5 s (13.5 min) | **Partially implemented** at S12 - 0.52 % of one core (above 0.5 % budget), 19.23 MiB WS; required one-hour window not run then (§18.17). Post-1.0.0 §40 later completed 3 600.3 s at 0.471 % mean (Passed) |
| 30-agent mixed soak, 7 200 s + concurrent idle agent (post-1.0.0 §41) | **Passed** with drift disclosed - 108 146 delivered + 30 outbox = 108 176 enqueued, 0 failures/duplicates/dropped, DB +108 146 rows, server peak WS 28.70 MiB, idle agent 0.485 % from total CPU time and 23.76 MiB peak WS; post-warm-up server WS drifted +0.58 MiB between halves (month-long stability remains open) |

Details, hardware and method are in [PERFORMANCE.md](PERFORMANCE.md) §3–§5 and §13.

### 14.4 Security tests

| Test | Result |
| --- | --- |
| Simulator cannot bind a routable address: non-loopback base and last-octet overflow past `.254` are refused before startup | **Passed** (unit tests) |
| Tokens file handling: one token per line, trimmed, truncated to agent count; too few or duplicate tokens refused; unknown flag rejected before touching files | **Passed** (unit tests) |
| Owner credentials in `provision-tokens.ps1` come only from `KRIDA_OWNER_EMAIL` / `KRIDA_OWNER_PASSWORD`; no credential is committed | **Passed** — the repository secret scanner still passes |
| TLS listener live check: release server with venue PKI over `127.0.0.1:18443`; `/healthz` → `200`, `Strict-Transport-Security` present | **Passed** |
| TLS wrong CA, expired certificate and hostname mismatch | **Not tested** — unchanged; the load runs used the correct venue CA |
| Source-address binding cannot bypass the Stage 11 per-address limiter: each simulated PC used a distinct `127.0.0.1 + i`, and no load run received `429` | **Passed** (by construction and observation) |
| `cargo audit` / `cargo deny check` | **Failed** - triaged and carried; see §14.1 and §19 (`cargo deny check` passed in Stage 13, §15.1) |

No hidden capability was added: the simulator only drives the existing runtime, mock device source and
outbound client; it opens no listener.

### 14.5 Performance

Summarised in [PERFORMANCE.md](PERFORMANCE.md) §3–§6. The headline results under release build, pinned TLS
and single-host loopback: 100 simulated PCs sustained 100.7 req/s and 107.0 events/s at 27.7 % of one core
and 21.6 MiB peak working set (server); heartbeat-only 100-agent load cost 5.7 % of one core and 21.7 MiB;
both recovery drills delivered every event with zero duplicates and zero unexplained loss; the 10-minute
30-agent soak produced 9 146 events with flat server memory (16.4–18.7 MiB). The idle agent window measured
0.52 % of one core over 808.5 s and 19.23 MiB working set. At Stage 12 the one-hour idle CPU budget
remained open and was recorded as a deviation with remediation in PERFORMANCE.md §6.1; post-1.0.0 §40
(D-084) later completed the full hour at 0.471 % mean of one core, meeting the 0.5 % budget. Post-1.0.0
§41 (D-085) added a 2-hour (7 201.23 s) 30-agent mixed soak with a concurrent idle agent: 108 146 events
delivered exactly once, p50/p95/p99 accepted-batch latency 20.735/42.495/53.247 ms, server 4.2 % of one
core and 28.70 MiB peak WS, idle agent 0.485 % from total CPU time and 23.76 MiB peak WS; a small slow
post-warm-up server working-set drift (+0.58 MiB between halves) is disclosed and month-long stability
remains open.

### 14.6 Defects found during the stage and fixed

- **Address allocation narrowing.** The simulator's `address_for` was rewritten to satisfy clippy's cast
  lints; the unit test `addresses_are_allocated_one_per_agent` failed (the last-octet handling did not
  produce the expected address). It now computes the octet in `u32`, rejects values above 254 before
  narrowing, and both the allocation and overflow tests pass.
- **Clippy cast and range-loop lints** in `simulator.rs` — fixed with checked conversions and an iterator
  over tokens.
- **Script process exit code** — `run-load.ps1` initially read a blank `ExitCode`; caching the process
  handle fixed it, and all load runs report `exit_code: 0` from the simulator summary.

### 14.7 Not tested or blocked in this stage

- **The one-hour idle CPU window (resolved post-1.0.0)** — at Stage 12 only 808.5 s ran, giving 0.52 % of
  one core, slightly above budget. Post-1.0.0 §40 (D-084) ran 3 600.3 s (719 5-second samples, release
  console agent, 4 devices, no server) and measured 0.471 % mean of one core (max 5-second sample 14.885 %
  at startup) with 17.43 MiB peak working set; the 0.5 % budget is met.
- **Any real-LAN run** — all load and recovery tests were single-host loopback; a real 100-PC LAN/Wi-Fi
  load remains for Stage 13/14.
- **Per-batch latency distribution under load (resolved post-1.0.0)** — the Stage 12 load runs proved
  completion and zero loss only. The agent link now records a bounded histogram of accepted batch round
  trips and §39 (D-083) measured the release-build TLS loopback distribution: 30 s runs at 10 / 50 / 100
  simulated PCs gave p50 19.2 / 13.3 / 14.3 ms and p95 48.6 / 39.9 / 63.5 ms, and a 60 s 100-agent
  confirmation run gave p50 11.5 ms, p95 32.3 ms, p99 151.6 ms, max 207.5 ms with zero failures. The
  earlier Stage 05 range (16–508 ms) remains a historical smoke measurement, not a capacity figure; the
  100-agent 30 s p99/max are sensitive to transient host and startup contention.
- **Dropped TCP and WebSocket reconnect were not driven in Stage 12 (protocol boundary resolved post-1.0.0).**
  A real agent transport now retries after a healthy listener closes the connection before any response,
  a dropped live TCP stream releases its permit and reconnects on a fresh ticket, and concurrent
  redemptions of one ticket admit exactly one socket (D-075, §31). A release-binary, multi-agent
  dropped-TCP drill with database row deltas remains **Not tested**, as does a socket reconnect racing a
  ticket redemption in a real browser; the dashboard client's generation guard is covered by a fake-socket
  test.
- **Database failure during a maintenance sweep** — only stop/restart during active ingestion ran.
- **Live-channel caps were not driven in Stage 12 (resolved post-1.0.0)** — the 1 024-ticket and
  64-socket bounds are exercised by integration tests (D-073, §29), though not together with simulated
  agent ingestion.
- **Dashboard list/alert latency under concurrent Stage 12 load** — earlier single-client debug figures
  remain the only measurements.
- **Physical device unplug/replug** — mock source only, unchanged from Stage 02.
- **`cargo audit` and `cargo deny check` are not green** — the known advisories and the two deny findings
  above are open.
- **CI workflow** remains blocked by the push token's missing `workflow` scope.

---

## 15. Stage 13 verification results

### 15.1 Quality gate

| Check | Result |
| --- | --- |
| `cargo fmt --all -- --check` | **Passed** |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** |
| `cargo test --workspace --features krida-server/integration` | **Passed** — 393 passed, 3 ignored, 0 failed (krida-agent 113 passed / 1 ignored, krida-core 124, krida-server 88 / 2 ignored, engine 18, HTTP 44, security 5, CLI 5, doctest 1) |
| `cargo build --workspace --release` | **Passed** |
| Web gates (`typecheck`, `lint`, `test`, `build`, `bundle:check`) | **Passed** — 12 files / 119 tests, bundle 199.8 KiB JS (budget 210), 7.2 KiB CSS (budget 20), 160.2 KiB entry (budget 180) |
| `cargo audit` | **Failed** — unchanged triage from Stage 02: `libsqlite3-sys` RUSTSEC-2026-0459 and `rsa` RUSTSEC-2023-0071 are absent from the built graph; `chrono` RUSTSEC-2026-0543 unmaintained with no fixed release (§5.4.1) |
| `cargo deny check` | **Passed** — `advisories`, `bans`, `licenses` and `sources` all ok; `CDLA-Permissive-2.0` allowed and `RUSTSEC-2026-0543` explicitly ignored with rationale (D-059, `deny.toml`) |

The six new `krida-server` unit tests cover `Config::from_file` (parsing, malformed lines, shared
validation) and the PKI fingerprint/rotation behaviour. No frontend source changed; the web gates were
re-run to confirm the unchanged dashboard still builds within budget.

### 15.2 What was implemented

| Area | Delivered |
| --- | --- |
| Agent installer | `deploy/windows/agent/KridaAgent.wxs` (WiX 3.14, x64 MSI): installs `C:\Program Files\KRIDA Agent\krida-agent.exe`, registers `KRIDAAgent` as automatic `NT AUTHORITY\LocalService` with restart-on-failure actions (5 s, three restarts, 24 h reset via `util:ServiceConfig`), starts the service, seeds `C:\ProgramData\KRIDA\agent.toml` non-destructively (`NeverOverwrite`/`Permanent`), sets the data-directory ACL (`LocalService` modify, `Administrators` full), removes service and binary on uninstall while preserving configuration. `scripts/package/build-agent-msi.ps1` compiles and links it with a SHA-256 sidecar; `scripts/package/test-agent-msi.ps1` drives the elevated lifecycle checks |
| Server service host | `crates/krida-server/src/service_host.rs`: `krida-server service install|uninstall|start|stop|status|run`; `KRIDAServer` automatic `NT AUTHORITY\LocalService`, launch arguments `service run`, failure actions 5 s / 30 s / 60 s and 24 h reset; configuration from ACL-protected `%ProgramData%\KRIDA-Server\server.env` via `Config::from_file`; daily rolling logs via `KRIDA_LOG_DIR`; `logs\startup-error.log` fallback for failures before logging starts; `unsafe` opted in only in this file (D-058) |
| PKI | `pki.rs` reports the SHA-256 fingerprint of the CA certificate DER; `rotate_server(directory, names)` issues a new server leaf/key under the existing CA without touching CA files; `krida-server rotate-server [directory]` CLI; unit tests for CA-preservation and refusal when no CA exists |
| Server deployment | `scripts/deploy/install-server.ps1` (stop/uninstall prior service and wait, copy binaries/web, reuse or create PKI, apply ACLs, write `server.env`, replace `KRIDA Server TCP *` rule with a `LocalSubnet` rule naming the exe, register/start, report transcript), `uninstall-server.ps1` (preserves data unless `-RemoveData`), `verify-ports.ps1` (live socket and firewall enumeration), `test-server-deployment.ps1` (full elevated install/reinstall/uninstall verification) |
| Backup / restore | `scripts/deploy/backup-database.ps1` (`pg_dump -Fc` custom format, atomic temp rename, SHA-256 sidecar, ACL hardening), `restore-database.ps1` (sidecar and `PGDMP` magic checks, `--no-owner --no-privileges --exit-on-error`, `-RecreateDatabase`/`-Clean`, refuses populated target without a mode) |
| Documentation | `docs/DEPLOYMENT.md` (ports and topology, PostgreSQL setup, server install/upgrade/uninstall, MSI build/install/enrol/uninstall, LAN naming and certificate/CA custody guidance, backup/restore/upgrade runbooks, automated verification), ADRs D-056–D-059, updated `AGENTS.md`, `DEVELOPMENT.md`, `ARCHITECTURE.md`, `SECURITY.md`, `TESTING_STRATEGY.md`, `PROJECT_STATUS.md`, `PROJECT_ROADMAP.md` |
| Dependency policy | `deny.toml`: `CDLA-Permissive-2.0` allow-listed with a review note; `RUSTSEC-2026-0543` ignored with a review note (D-059) |

### 15.3 Functional verification (elevated, Windows 11 10.0.26300 x64)

**Agent MSI — build and elevated lifecycle (`scripts/package/test-agent-msi.ps1`).** Built with WiX
3.14.1 warning-free; `KridaAgent-0.1.0-x64.msi` is 4,018,176 bytes with SHA-256
`0f866a76720837da1208e1a9e286e26ee57eab0a5e7a301d3dee67046de7c881`; its embedded executable and seed
config hashes match the release `krida-agent.exe` and `agent.toml.example`. The elevated test log ended
`RESULT PASSED`:

| Check | Result |
| --- | --- |
| MSI matches its SHA-256 sidecar; `msiexec /i /qn` exits 0 | **Passed** |
| `krida-agent.exe` installed under Program Files; `KRIDAAgent` registered, automatic, not disabled, visible through WMI, runs as `LocalService`, points at the installed binary | **Passed** |
| `sc qfailure`: `RESTART -- Delay = 5000 milliseconds`, reset period 24 h | **Passed** |
| `agent.toml` seeded in `C:\ProgramData\KRIDA`; `LocalService` modify and `Administrators` full on the data directory | **Passed** |
| Service reaches `Running`; writes `health.json`, opens its outbox, writes a log file; `probe` exits 0 while running and reports the installed service's health sample | **Passed** |
| `msiexec /x /qn` exits 0; service, binary and install directory removed; `agent.toml` preserved across uninstall; product removed from Add/Remove Programs | **Passed** |
| In-place `-UpgradeMsiPath` major upgrade | **Not tested** (documented limitation) |

**Server deployment — elevated end-to-end (`scripts/deploy/test-server-deployment.ps1`).** The script
drove `install-server.ps1`, `verify-ports.ps1` and `uninstall-server.ps1 -RemoveData` against the release
package, built `web/dist` and the development PostgreSQL container reachable on loopback. Log ended
`RESULT PASSED`:

| Check | Result |
| --- | --- |
| Install: binaries and dashboard copied; venue CA, server certificate and key generated; `LocalService` granted read on server key and write on logs; `server.env` written with restricted ACL; `KRIDAServer` registered automatic, runs as `LocalService`, launches `service run`, reaches `Running` | **Passed** |
| `sc qfailure`: restart actions present with delays 5 s / 30 s / 60 s | **Passed** |
| Directory/file ACLs: Administrators/SYSTEM full on data dir, `LocalService` traverse; no Users/Everyone ACE on data dir, log dir, `server.env` or keys; `LocalService` can write logs and read `server.env` and server key; CA key not readable by `LocalService` or local users | **Passed** |
| TLS `/healthz` succeeds with `--cacert venue-ca.pem` for `localhost` and `127.0.0.1`; HTTPS without the venue CA is refused; plaintext HTTP on 8443 fails | **Passed** |
| Service wrote its startup line to the daily log file | **Passed** |
| `verify-ports.ps1`: TCP 8443 listening and owned only by `krida-server`; TCP 5432 listening on loopback only; `krida-agent` has no listening socket; `krida-server` opens only the HTTPS port; enabled inbound allow rule exists for 8443, every TCP 8443 / `krida-server` rule is limited to a non-Any remote scope and names the installed server exe; no enabled inbound allow rule opens 5432 | **Passed** |
| Re-running `install-server.ps1`: new process runs; `venue-ca.pem`, `venue-ca.key`, `server.pem` and `server.key` hashes unchanged; HTTPS health still succeeds after reinstall | **Passed** |
| Uninstall with `-RemoveData`: service removed, `KRIDA Server TCP *` firewall rules removed, install directory and data directory removed, TCP 8443 no longer listening | **Passed** |

After the tests the machine was clean: no `KRIDAAgent`/`KRIDAServer` services, no
`C:\Program Files\KRIDA *` directories, no `C:\ProgramData\KRIDA-Server`, zero KRIDA firewall rules
(`C:\ProgramData\KRIDA` remains by design from the MSI test, which preserves configuration).

**Backup and restore.** Verified against two dedicated fresh PostgreSQL databases
(`krida_stage13_src` / `krida_stage13_dst`) in the development container:

| Check | Result |
| --- | --- |
| `backup-database.ps1` custom-format dump: 46,124 bytes, SHA-256 `60f47cd7299162588efa3f727da9fadb90063dc11fb3e447d4f825c1fdce495f`, sidecar written | **Passed** |
| `restore-database.ps1 -RecreateDatabase` restores marker row, 16 tables present, SHA-256 sidecar verified | **Passed** |
| `restore-database.ps1 -Clean` in-place restore restores marker row | **Passed** |
| Negative cases: corrupted sidecar, non-archive file, missing restore mode exit non-zero | **Passed** |
| A release server started against the restored database answers `/healthz` with JSON | **Passed** |
| Temporary verification databases dropped afterwards | **Passed** |
| Native `pg_dump.exe` / `pg_restore.exe` / `psql.exe` path (`-DatabaseUrl`) | **Not tested** (no native client on the host; Docker transport used) |

**Script robustness.** All eight new PowerShell scripts passed AST parsing; non-elevated invocation
is refused with a clear message and non-zero exit; argument validation rejects invalid inputs (bad
version, missing WiX tools, missing binary). `install-server.ps1` and `uninstall-server.ps1` transcripts
never printed the database URL.

### 15.4 Security verification

| Aspect | Method | Result |
| --- | --- | --- |
| Database password not in machine environment/registry | Service reads `%ProgramData%\KRIDA-Server\server.env`; ACL is Administrators/SYSTEM full and `LocalService` read only; test asserted `server.env` has no Users/Everyone ACE | **Passed** |
| Least-privilege service accounts | `KRIDAServer` and `KRIDAAgent` both run as `NT AUTHORITY\LocalService`; verified through SCM/WMI | **Passed** |
| CA key custody | `venue-ca.key` ACL asserted: Administrators full, not readable by `LocalService` or local users | **Passed** |
| Server key exposure limited | `server.key` readable by `LocalService` and Administrators; no Users/Everyone ACE; not distributed to agents (deployment guide separates `venue-ca.pem` only) | **Passed** |
| Firewall scope | `verify-ports.ps1` asserts every rule covering 8443 or naming `krida-server.exe` has non-Any remote scope and names the executable; no inbound allow for 5432; no other owned listening ports | **Passed** |
| Plaintext and untrusted CA refused | Live elevated probes: plaintext HTTP on 8443 failed; HTTPS without the venue CA failed; HTTPS with the pinned CA succeeded | **Passed** |
| Agent config preserved against tampering/by uninstall | MSI `agent.toml` `NeverOverwrite`/`Permanent`; elevated uninstall left the file in place | **Passed** |
| No secrets in the repository | `tests/security.rs` credential scan still passes; deployment scripts take the database URL from parameter/environment and keep it out of transcripts | **Passed** |
| Dependency policy | `cargo deny check` → `advisories ok, bans ok, licenses ok, sources ok`; `cargo audit` triage unchanged | **Passed** (`cargo deny`), **Failed** triaged (`cargo audit`, §5.4.1) |
| Unsigned package | MSI has no Authenticode signature; SHA-256 sidecar is the integrity check | **Accepted risk**, documented in `DEPLOYMENT.md` and §19 |

### 15.5 Performance

**Not applicable** for this stage: the installer and service-host changes add no request-path work,
and no performance measurement was repeated. Stage 12 figures remain the reference (`PERFORMANCE.md`);
the deployed-installation real-LAN transport remains open (§19), while the one-hour idle CPU window was
measured post-1.0.0 (§40, D-084).

### 15.6 Regression

The complete workspace suite, release build, frontend gates and `cargo deny check` were re-run after
the final edits: **Passed** (table in §15.1). No existing test was weakened; the three ignored tests
are unchanged from Stage 12.

### 15.7 Defects found during the stage and fixed

| Defect | Fix |
| --- | --- |
| MSI install failed with Windows Installer Error 1923 (`CreateService` rejected `LocalService`) | Changed the WiX `ServiceInstall` account to `NT AUTHORITY\LocalService`; rebuilt and re-verified |
| WiX warning CNDL1150 from deprecated `ServiceConfigFailureActions` usage | Replaced with `util:ServiceConfig ServiceName="KRIDAAgent"` setting restart actions/reset; build warning-free |
| Server `ca_fingerprint` was computed from the wrong certificate material | `pki.rs` now computes it over the CA certificate DER and a unit test asserts it differs from the server leaf fingerprint |
| Reinstall could overwrite a running server executable or leave stale firewall rules | `install-server.ps1` stops/uninstalls the prior service and waits until absent; removes all prior `KRIDA Server TCP *` rules before adding the restricted one; preserves existing PKI |
| Deployment verification TLS calls failed on Windows Schannel with "revocation status is unknown" (LAN CA has no CRL/OCSP) | Added `--ssl-no-revoke` to `curl.exe` probes while keeping `--cacert` chain and hostname verification; documented for operators |
| `cargo deny check` failed on `CDLA-Permissive-2.0` and `chrono` advisory | Allowed the licence and recorded the reviewed advisory ignore in `deny.toml` (D-059) |

### 15.8 What is not tested or only partially covered

- **The agent MSI is unsigned and WiX is not vendored.** Rebuilding requires a developer-supplied WiX
  3.14 binary directory; the in-place major-upgrade path (`-UpgradeMsiPath`) was not run, and code
  signing/SmartScreen behaviour is untested. Operators must verify the SHA-256 sidecar.
- **No native PostgreSQL client path was exercised.** Backup and restore ran through the Docker
  container's `pg_dump`/`pg_restore` on loopback; the `-DatabaseUrl` native path, a native PostgreSQL 16
  installation, the dedicated `krida_app` role creation, and a scheduled backup job were not run.
  Backup/restore was not measured on a production-sized database or to a network share.
- **No real multi-machine venue LAN deployment.** Server verification ran on one host over loopback
  with `localhost`/`127.0.0.1` SANs; DNS/hosts name resolution, a routable client, switch/firewall
  interaction, hostname-mismatch and expired-certificate rejection were not driven on a real LAN. The
  real-LAN transport measurement remains open.
- **`rotate-server` was unit-tested, not exercised through the installed service CLI.** The CA custody
  and leaf-rotation procedure is documented and tested at the library level; its ACL regrant flow is
  documented but was not run end to end.
- **Elevated deployment scripts are not in CI.** They require UAC elevation, a clean machine and a
  running PostgreSQL container; they were run manually on the reference host, and UAC prompts make them
  unsuitable for unattended CI as written.
- **`cargo audit` is still not green** (unchanged triage); `chrono` is suppressed via a reviewed
  `deny.toml` ignore, not migrated. The one-hour idle CPU run was completed post-1.0.0 (§40, D-084); all
  other Stage 12/13 carry-overs remain as listed in §19.

---

## 16. Stage 14 verification results

### 16.1 Quality gate

| Check | Result |
| --- | --- |
| `cargo fmt --all -- --check` | **Passed** |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** |
| `cargo test --workspace --features krida-server/integration` | **Passed** — 393 passed, 3 ignored, 0 failed (krida-agent 113 passed / 1 ignored, krida-core 124, krida-server 88 / 2 ignored, engine 18, HTTP 44, security 5, CLI 5, doctest 1) |
| `cargo build --workspace --release` | **Passed** |
| Web gates (`typecheck`, `lint`, `test`, `build`, `bundle:check`) | **Passed** — 12 files / 119 tests, bundle 199.8 KiB JS (budget 210), 7.2 KiB CSS (budget 20), 160.2 KiB entry (budget 180) |
| `cargo deny check` | **Passed** — `advisories`, `bans`, `licenses`, `sources` all ok |
| `cargo audit` | **Failed** — unchanged triage from Stage 02: `libsqlite3-sys` RUSTSEC-2026-0459 and `rsa` RUSTSEC-2023-0071 absent from the built graph; `chrono` RUSTSEC-2026-0543 unmaintained with no fixed release (§5.4.1) |
| Harness crate (`cargo fmt --check`, `cargo clippy --release --target-dir target/e2e -- -D warnings`, `cargo build --release`) | **Passed** — format clean, clippy clean with `-D warnings`, release build succeeded |
| Harness scripts syntax (`PowerShell` parser on `run-acceptance.ps1`, `node --check browser-acceptance.mjs`) | **Passed** |
| Acceptance run (release binaries, Edge) | **Passed** — 155 checks passed, 0 failed; 13/13 steps Passed; carry-overs **Not tested** |

### 16.2 What was implemented

- **Reproducible harness under `scripts/e2e/`**, outside the Cargo workspace and not packaged into any
  product artefact (D-060):
  - `scripts/e2e/agent/` (`krida-e2e-agent`, own workspace and lockfile): one process per simulated PC
    running the real `Runtime<MockDeviceSource>` with a mouse, keyboard and headset (`serial:` keys) and
    a loopback TCP control channel (`unplug`, `plug`, `state`, `shutdown`). Real enrolment, TLS pinning,
    sealed credential, outbox, heartbeat and presence state machine; only the device source is scripted.
  - `scripts/e2e/browser-acceptance.mjs`: zero-dependency Node 22+ CDP driver for installed Edge/Chrome.
    Signs in through the login form (`KRIDA_E2E_PASSWORD` from the environment), holds `/alerts` open,
    captures navigation/marker/WebSocket evidence, acknowledges through the alert detail dialog, verifies
    history, resolved alert, PC detail screens and the `Live` badge, and exposes a loopback HTTP control
    API. Launched with `--ignore-certificate-errors` for the ephemeral venue CA (documented caveat).
  - `scripts/e2e/run-acceptance.ps1`: 13-step orchestrator that recreates a scratch database
    (`krida_s14_e2e`), generates fresh venue PKI, bootstraps an owner, starts the release server over TLS,
    runs steps 1–13 with timestamps and assertions, writes `acceptance-evidence.json`, `report.txt`,
    logs and screenshots, and cleans up processes and generated environment variables.
- **No product code changed** in Stage 14. No hidden capability was added: the harness drives the
  existing runtime, device source and REST/WebSocket API only.
- **Documentation.** New [END_TO_END_ACCEPTANCE.md](END_TO_END_ACCEPTANCE.md); updates to this document,
  [DECISIONS.md](DECISIONS.md) (D-060), [TESTING_STRATEGY.md](TESTING_STRATEGY.md) §3.13,
  [ARCHITECTURE.md](ARCHITECTURE.md) §13, [SECURITY.md](SECURITY.md) §12.1, [PERFORMANCE.md](PERFORMANCE.md),
  [DEVELOPMENT.md](DEVELOPMENT.md) §3.2, [PROJECT_ROADMAP.md](PROJECT_ROADMAP.md) §17 and [README.md](../README.md).

### 16.3 Functional verification

The full scenario was executed on 2026-12-15 against the release server, five separate `krida-e2e-agent`
processes, PostgreSQL 16 (Docker, loopback) and Edge `Edg/159.0.4402.55` over pinned loopback TLS. The
primary run started 17:11:46.784Z and finished 17:13:26.826Z: **155 checks passed, 0 failed, 13/13 steps
Passed**. A supplementary run with Chrome `Chrome/158.0.8127.108` (separate work directory, port and
scratch database) passed 153 checks with 0 failures across all 13 steps. Per-step timestamps, check counts
and key evidence are in [END_TO_END_ACCEPTANCE.md](END_TO_END_ACCEPTANCE.md) §4.

| Step | Scenario action | Status | Evidence summary |
| --- | --- | --- | --- |
| 1 | Start the central server | **Passed** (10 checks) | Scratch DB + fresh PKI + owner + TLS server; `/healthz` 200 with venue CA; login 200 |
| 2 | Register five PCs | **Passed** (7 checks) | 5 single-use enrolment tokens issued (product registration workflow; D-060) |
| 3 | Connect five agents | **Passed** (10 checks) | PC-01..PC-05 enrolled and online, 15 serial-bearing peripherals reported |
| 4 | Register mouse/keyboard/headset per PC | **Passed** (19 checks) | 15/15 assets registered via `POST /api/v1/inventory`; PC detail verified in browser |
| 5 | Disconnect mouse from PC 03 | **Passed** (4 checks) | PC-03 mouse unplugged through harness control channel while Alerts screen armed |
| 6 | Verify event reaches server | **Passed** (4 checks) | `device_disconnected` stored (occurrence→received 22 ms), mouse reported absent |
| 7 | Verify dashboard alert in real time | **Passed** (11 checks) | Alert created after the 20 s verification window; WebSocket `alert.created`; row visible 62 ms after alert creation, no reload |
| 8 | Acknowledge alert | **Passed** (8 checks) | Acknowledged in dashboard dialog with reason; server transition `open → acknowledged` by Owner |
| 9 | Confirm alert appears in history | **Passed** (8 checks) | History card shows transition and reason; acknowledged list total 1 |
| 10 | Reconnect mouse, verify recovery | **Passed** (11 checks) | Mouse present and alert auto-resolved by system ("the device was reattached") within 537 ms |
| 11 | Stop an agent, verify offline detection | **Passed** (12 checks) | PC-05 stopped; offline at 12,237 ms with `pc_offline` alert, pushed live without reload |
| 12 | Restart server, verify recovery | **Passed** (14 checks) | Same DB/PKI; 5 PCs (4 online, PC-05 offline); existing alert survived; fresh WebSocket/Live badge; session valid; peripherals present |
| 13 | Stop server, generate events, restart, verify queued delivery | **Passed** (36 checks) | 6 events queued across 3 agents; 0 reached DB while down; all outboxes drained in 2,560 ms after restart; exactly one disconnect + one connect per device; 0 duplicate IDs |
| Carry-overs | Firefox, WebKit, NVDA, TalkBack, real-LAN transport, one-hour idle CPU (later measured in §40) | **Not tested** at Stage 14 (6 checks) | Documented reasons: not installed / no device / single-host loopback / separate long-running measurement |

Deviations (all recorded in the evidence JSON `interpretations` and `configuration`): scripted mock
peripherals on one host, single-use token registration for step 2, inventory API for step 4, shortened
presence settle times (150/150/1000 ms) and 5 s/10 s heartbeat/offline configuration with the built-in
20 s `peripheral_removed` rule unchanged, loopback TLS, browser `--ignore-certificate-errors`.

### 16.4 Security verification

| Aspect | Method | Result |
| --- | --- | --- |
| Fresh PKI and TLS verification | `krida-server init` per run; agents pin `venue-ca.pem`; harness API calls use `curl.exe --cacert venue-ca.pem` | **Passed** |
| Single-use enrolment tokens | Five tokens issued, five separate agents enrolled once each | **Passed** |
| Operator credentials and harness secrets | Owner password generated per run, passed via stdin/environment; browser password only through `KRIDA_E2E_PASSWORD`; agent data, PKI keys, cookies and tickets only under `%TEMP%` run directory; repository credential scan passes | **Passed** |
| Dashboard session and live channel | Login form session cookie; single-use WebSocket ticket; `alert.created`/`alert.updated` frames; session remains valid across server restart; `navEntries=1` proves no reload | **Passed** |
| Browser certificate validation | Driver launches Edge/Chrome with `--ignore-certificate-errors` for the ephemeral venue CA | **Not tested** in browser (documented caveat); agent pinning and `curl --cacert` **Passed** |
| Dependency audit / policy | `cargo audit` unchanged triage; `cargo deny check` passed (see §16.1) | **Failed** triaged (`cargo audit`); **Passed** (`cargo deny check`) |

### 16.5 Performance

Measured timings on a single host over loopback (not a capacity or real-LAN claim):

| Measurement | Result |
| --- | --- |
| Unplug request → server event observed via API | 674 ms |
| Event `occurred_at` → `received_at` | 22 ms |
| Event occurrence → alert created | 33,047 ms (20 s verification rule + 15 s sweep alignment + rule processing) |
| Alert created → row visible in dashboard | 62 ms (WebSocket push + React refetch) |
| Reconnect request → present + alert resolved | 537 ms |
| Agent stop → offline detected and alert created | 12,237 ms (10 s threshold + sweep alignment) |
| Server restart ready → agents reconnected / PC-01 heartbeat advanced | 220 ms |
| Server restart ready → dashboard live WebSocket re-established | ~1.4 s |
| Server restart ready → all three outboxes drained (6 events) | 2,560 ms, 0 duplicates |

At Stage 14 the one-hour idle CPU run and real-LAN transport measurement remained **Not tested**;
Stage 12's 808.5 s idle result (0.52 % of one core) and loopback load measurements were the only capacity
figures then. Post-1.0.0 §40 later completed the one-hour idle CPU window (§40, D-084); real-LAN transport
remains **Not tested**. Details in [END_TO_END_ACCEPTANCE.md](END_TO_END_ACCEPTANCE.md) §4.1 and
[PERFORMANCE.md](PERFORMANCE.md) §8.

### 16.6 Regression and defects

The full workspace suite, release build, web gates, `cargo deny check` and harness checks were re-run on
the final tree; results are in §16.1. No existing test was weakened. The harness defects found and fixed
during the stage are listed in [END_TO_END_ACCEPTANCE.md](END_TO_END_ACCEPTANCE.md) §8. One committed-tree
run failed a single assertion (154 passed / 1 failed: "four PCs are online after the final restart
(3 of 4)") because step 13 read the server-side fleet status before PC-03's next 5 s heartbeat arrived;
the harness now waits up to 20 s for that heartbeat while still requiring 4 of 4 online, and the final run
passed 155/155. The failure and its fix are recorded rather than hidden.

### 16.7 What is not tested or only partially covered

- **Software pipeline only.** Five scripted mock peripherals on one Windows host, not five physical PCs,
  not Windows SetupAPI notification delivery, not a physical USB unplug/replug/port change. Hardware
  identity/port-change behaviour remains covered by unit tests only (D-021, D-060).
- **Single-host loopback.** No real multi-machine venue LAN, no switch/firewall path and no real-LAN
  transport measurement; no non-loopback TLS hostname/expiry test.
- **Chromium only.** Edge 159 and Chrome 158 passed; Firefox and WebKit are not installed. The browser
  driver ignores certificate errors for the ephemeral CA.
- **No assistive-technology pass.** NVDA and TalkBack were not installed/available.
- **One-hour idle CPU run not performed at Stage 14.** Stage 12 measured 0.52 % of one core over 808.5 s
  (partially implemented; above the 0.5 % budget). Post-1.0.0 §40 later measured the full hour at 0.471 %
  mean (Passed).
- **Raw evidence is not version-controlled.** It contains ephemeral session cookies and WebSocket
  tickets and is kept under `%TEMP%`; this repository publishes the report, hashes and screenshots list.
- **Development database hygiene.** The shared `krida` Docker database has accumulated many test schemas
  and a `pg_dump` hit `max_locks_per_transaction`; Stage 14 isolates itself with a scratch database and
  does not clean or depend on the shared one.

---

## 17. Stage 15 verification results

### 17.1 Quality gate

| Check | Result |
| --- | --- |
| `cargo fmt --all -- --check` | **Passed** |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** |
| `cargo test --workspace --features krida-server/integration` | **Passed** - 393 passed, 3 ignored, 0 failed (krida-agent 113 passed / 1 ignored, krida-core 124, krida-server 88 / 2 ignored, engine 18, HTTP 44, security 5, doctest 1) |
| `cargo build --workspace --release` | **Passed** |
| Web gates (`typecheck`, `lint`, `test`, `build`, `bundle:check`) | **Passed** - 12 files / 119 tests, bundle 199.8 KiB JS (budget 210), 7.2 KiB CSS (budget 20), 160.2 KiB entry (budget 180) |
| `cargo deny check` | **Passed** - `advisories`, `bans`, `licenses`, `sources` all ok |
| `cargo audit` | **Failed** - unchanged triage from Stage 02: `libsqlite3-sys` RUSTSEC-2026-0459 and `rsa` RUSTSEC-2023-0071 absent from the built graph; `chrono` RUSTSEC-2026-0543 unmaintained with no fixed release (§5.4.1) |
| Release script test suite (`scripts/release/test-release-scripts.ps1`) | **Passed** - 24/24 checks: AST parse of 11 scripts; credential-shape scan of 11 Stage 15 doc/script files; build/verify; same- and cross-output-root zip SHA-256 equality; tamper/unlisted/missing/corrupt-manifest/forbidden-`.key`/corrupt-sidecar rejections; wrong-version build fails before staging; wrong expected version rejected |
| `git diff --check` and secret scan | **Passed** - no whitespace errors; `no_credential_shaped_string_is_committed` passes; release test scan finds no credential-shaped strings in the new docs/scripts |
| Documentation review deployment (release scripts stage) | **Passed** - 34/34 checks on a fresh unprivileged release-bundle deployment (§17.3) |

### 17.2 What was implemented

- **Version 1.0.0 across all declared sources.** Root, agent and server `Cargo.toml` + `Cargo.lock`,
  `web/package.json` and the `build-agent-msi.ps1` default were bumped from the development version to
  `1.0.0`. `/healthz` reports `version: "1.0.0"` and `protocol_version: 1`.
- **Release tooling under `scripts/release/` (D-062):**
  - `build-release.ps1` packages the prebuilt release binaries (`bin/krida-server.exe`,
    `bin/krida-bootstrap.exe`, `bin/krida-agent.exe`), built dashboard (`web/`), agent configuration
    example, deployment/packaging/release scripts, WiX source, top-level docs and licence into
    `dist/release/krida-v1.0.0-windows-x64/`; writes `RELEASE-MANIFEST.json`, sorted per-file
    `SHA256SUMS.txt` and a deterministic zip plus `.sha256` sidecar. It refuses a dirty tree unless
    `-AllowDirty`, a version mismatch, missing inputs and forbidden key/certificate/database/env/log
    files. Release notes under `docs/releases/` are deliberately outside the bundle to avoid hash
    circularity.
  - `verify-release.ps1` verifies the zip sidecar and safe entry paths, extracts and checks every
    checksum, unlisted/missing files, manifest fields, required files, forbidden extensions/names and
    private-key markers.
  - `test-release-scripts.ps1` drives the positive, determinism and negative cases (24 checks) and is
    re-runnable without editing sources.
- **Documentation (D-061 to D-065).** New `INSTALLATION.md`, `ADMINISTRATION.md`,
  `TROUBLESHOOTING.md`, `VERSIONING.md`, `DEMO_ENVIRONMENT.md`, `SUPPORT.md`, `RELEASES.md` and the
  design-only `MOBILE_ARCHITECTURE.md` (no application is built or claimed). `DEPLOYMENT.md` remains the
  detailed runbook. Updated `README.md`, `ARCHITECTURE.md` §12, `SECURITY.md` §12.1/§14/§15,
  `TESTING_STRATEGY.md` §3.14, `DEVELOPMENT.md`, `PROJECT_ROADMAP.md` §18, this document and new ADR
  D-061 to D-065.
- **Release notes:** `docs/releases/v1.0.0.md` (not inside the bundle) records the final artefact name,
  SHA-256, size, verification procedure and known limitations. `RELEASE-MANIFEST.json` records the clean
  parent commit (the release-notes commit changes only that un-packaged file; D-062).
- **Git hygiene:** `/dist/` added to `.gitignore`; release build outputs are never committed.
- **No product runtime code changed.** The work is packaging, versioning, documentation and verification
  tooling; the accepted no-hidden-capability rule is unchanged.

### 17.3 Functional verification

**Release scripts (`test-release-scripts.ps1`, 2026-12-15, Windows 11 10.0.26300 x64, Windows
PowerShell 5.1).** 24/24 checks passed: all 11 release/deploy/package scripts parsed by the PowerShell
AST; the credential scan found no credential-shaped strings in the 11 Stage 15 documentation/script
files; a valid build produced the bundle, zip and sidecar; `verify-release.ps1` accepted both the zip and
the bundle directory; a rebuild into the same output root and into a separate output root produced
identical zip SHA-256 values and identical `SHA256SUMS.txt`; tampered listed file, unlisted file, missing
required file, corrupt manifest, forbidden `.key` file and corrupt zip sidecar were each rejected
non-zero; a wrong requested version failed the build before staging anything; a wrong expected version
was rejected by the verifier. The verifier reported 68 listed files, no unlisted files, no forbidden
key/certificate/database/env/log files, no private-key markers.

**Documentation review against a real deployment (fresh unprivileged release-bundle deployment).** Run
on 2026-12-15 on Windows 11 10.0.26300 x64 as a non-elevated user (`ares\ares`), using the release
bundle built from the working tree with `-AllowDirty` for review only, PostgreSQL 16.16 in the
`krida-postgres-dev` Docker container on `127.0.0.1:5432`, and a scratch database `krida_s15_review`.
The 34 checks all passed:

| Area reviewed against the guides | Evidence | Status |
| --- | --- | --- |
| Release bundle and zip | `verify-release.ps1 -ZipPath ... -Version 1.0.0` accepted the review zip; extracted bundle contains the required guides; scratch DB created | **Passed** |
| Venue PKI | `krida-server init <dir>` with `KRIDA_TLS_NAMES=localhost,127.0.0.1` created `venue-ca.pem`, `venue-ca.key`, `server.pem`, `server.key` and printed the CA fingerprint | **Passed** |
| Release server over TLS | Foreground release server on `https://127.0.0.1:18443` with bundle `web/`; `/healthz` over the venue CA returned `{"product":"KRIDA","protocol_version":1,"status":"ok","version":"1.0.0"}` | **Passed** |
| First owner bootstrap | `krida-bootstrap.exe` created the owner; a second run refused with "already exist" | **Passed** |
| Login, session and RBAC | Owner login set the cookie; `/api/v1/auth/me` returned role `owner`; owner created a manager; user list returned both; manager login succeeded; manager `GET /api/v1/users` returned `403`; unauthenticated request returned `401` | **Passed** |
| Enrolment token and real agent | Owner issued a single-use token; `krida-agent.exe console --data-dir <scratch>` with copied CA and extracted `agent.toml.example` enrolled as `PC-REVIEW` (`agent_version: 1.0.0`, status online); `credential.bin` written; token state reported `used`; `agent.toml` still contained the token line (no silent rewrite) | **Passed** |
| Dashboard, policy, audit | `/` returned `200` HTML; the referenced hashed JS asset returned `200`; `/api/v1/settings/policy` readable; `/api/v1/audit` showed `user.bootstrap`, `user.create` and `enrollment_token.create` | **Passed** |
| Agent probe | `krida-agent.exe probe --data-dir <scratch>` reported `enrolment: enrolled`, a PC id, outbox events and health snapshot | **Passed** |
| Backup and restore | `backup-database.ps1 -DockerContainer krida-postgres-dev ...` produced the dump and `.sha256` sidecar; `restore-database.ps1 ... -RecreateDatabase` restored into a fresh database with 2 users / 1 PC / 1 token | **Passed** |
| Logs and cleanup | `krida-server` daily log written under `KRIDA_LOG_DIR`; scratch databases and test processes cleaned up | **Passed** |

The documentation review also confirmed the guide's corrected facts: the agent does not rewrite
`agent.toml` after enrolment and keeps warning while `enrollment_token` remains; PC revocation is an API
call; unauthenticated and insufficient-role API calls are refused server-side; `venue-ca.key` is not
readable by `LocalService` in the fresh `krida-server init` output. The elevated service install/uninstall,
MSI build/install and native PostgreSQL paths were **not** re-executed and remain **Blocked** (§17.7).

### 17.4 Security verification

The Stage 15 attack surface is the release supply chain, shipped documentation and the review
deployment; the full matrix is in [SECURITY.md](SECURITY.md) §12.1 (Stage 15 block). Summary:

| Test | Method | Result |
| --- | --- | --- |
| Clean-tree and version guard | `build-release.ps1` refuses a dirty tree without `-AllowDirty`, missing/forbidden inputs and a mismatched `-Version` before staging; negative tests confirm nothing is staged on the wrong-version path | **Passed** |
| Deterministic artefacts | Same tree built to the same and a separate output root produces byte-identical zip SHA-256 and `SHA256SUMS.txt` | **Passed** |
| Tamper and forbidden-artefact rejection | Modified listed file, unlisted file, missing file, corrupt manifest, forbidden `.key` file and corrupt `.sha256` sidecar each rejected non-zero by `verify-release.ps1` / `test-release-scripts.ps1`; verifier rejects private-key markers and forbidden extensions/names | **Passed** |
| Credential hygiene in new docs/scripts | 11 release/deploy/package scripts parsed; 11 Stage 15 documentation/script files scanned for credential shapes with no findings; tracked-file credential scanner in `cargo test` passes | **Passed** |
| Server-side authorisation in the review deployment | Unauthenticated `/api/v1/users` → `401`; manager `/api/v1/users` → `403`; single-use token marked `used` after one enrolment; bootstrap refuses a second owner; `venue-ca.key` not readable by `LocalService` in fresh PKI output | **Passed** |
| Secrets in storage/logs | Review used only scratch databases, temporary PKI/cookies/agent data under `%TEMP%`, no credentials in commands/evidence; backup sidecar written; scratch databases dropped | **Passed** |
| Elevated service/MSI and native PostgreSQL re-review | Session unprivileged; no WiX 3.14 binaries installed; no native PostgreSQL server/pg_dump/pg_restore available; review ran the foreground release server and Docker-transport backup/restore only | **Blocked** - grounded in Stage 13 elevated evidence |
| Release artefact signing | No Authenticode signing certificate; release zip/binaries and MSI remain unsigned; integrity is the SHA-256 sidecar + verifier | **Not implemented** - accepted risk (D-062, `SUPPORT.md`) |

### 17.5 Performance

Stage 15 changed no runtime code or runtime defaults. The full workspace and web suites were re-run and
the test counts are unchanged. Release packaging/verification timings were not recorded because they are
a one-off operator step and not a product performance path. The Stage 12/14 performance findings
(one-hour idle CPU window, real-LAN transport, per-batch latency distribution, multi-hour soak,
dashboard/live-channel load) remained open at Stage 15 and unchanged; see [PERFORMANCE.md](PERFORMANCE.md) §9.
Post-1.0.0 §39 (D-083) later closed the per-batch latency distribution item, §40 (D-084) closed the
one-hour idle CPU window and §41 (D-085) closed the multi-hour soak item with a small slow server
working-set drift disclosed; real-LAN transport, dashboard/live-channel load and month-long stability
remain open.

### 17.6 Regression and defects

The full workspace suite, release build, web gates, `cargo deny check` and release-script suite were
re-run on the final tree; results are in §17.1. No existing test was weakened and no test was removed.

- **Release tooling defect fixed during the stage:** the six deploy/package/release PowerShell scripts
  initially resolved `$PSScriptRoot` in `param()` defaults, which is empty under Windows PowerShell 5.1;
  `RepoRoot` is now resolved inside the script body. The AST parse and all script tests pass.
- **Documentation accuracy fixes from the source/review pass:** corrected that the agent does **not**
  rewrite `agent.toml` (it warns while `enrollment_token` remains); corrected that PC revocation is
  API-only (no dashboard button); corrected `venue-ca.key` custody wording (Administrators/SYSTEM/owner
  rights; not `LocalService`); corrected 401 handling (credential file removed, then re-enrol if token
  remains or terminal `Rejected` until restart); corrected `RELEASES.md` to state v1.0.0 MSI was not
  built because WiX was unavailable on the host.
- **No runtime defects were found or introduced**; the version bump was checked through `/healthz` and
  the release review deployment.

### 17.7 What is not tested or blocked in this stage

- **Blocked - elevated service/MSI re-review:** the Stage 15 session is not elevated; the guide steps
  for `install-server.ps1`/`uninstall-server.ps1` service install/uninstall, `KRIDAServer` service
  startup/ACLs/firewall and the MSI lifecycle were not re-run in Stage 15. They remain grounded in the
  Stage 13 elevated evidence (§15.3-§15.5).
- **Blocked - agent MSI build/install for v1.0.0:** WiX 3.14 (`candle.exe`, `light.exe`,
  `WixUtilExtension.dll`) is not installed on the host and no MSI was produced. The v1.0.0 release
  publishes the release bundle only; `KridaAgent-1.0.0-x64.msi` can be built from the bundle when WiX
  is available. The Stage 13 MSI was built at the earlier development version (`KridaAgent-0.1.0-x64.msi`).
- **Blocked - native PostgreSQL re-review:** no native PostgreSQL 16 server, `krida_app` role or native
  `pg_dump`/`pg_restore` binaries are available to the unprivileged session; backup/restore was exercised
  through the Docker transport only, on two small fresh scratch databases.
- **Not tested - carried from earlier stages:** physical five-PC venue LAN, physical USB unplug/replug
  and port change, real-LAN transport measurement, non-loopback TLS hostname/expiry test, Firefox/WebKit
  rendering, NVDA/TalkBack assistive-technology pass, one-hour idle CPU measurement (later measured
  post-1.0.0 in §40), multi-hour soak (later measured post-1.0.0 in §41), a month-long stability run,
  dedicated dashboard/live-channel under-load measurement, hub correlation/desk check on real hardware,
  native PostgreSQL deployment/backup/restore and MSI signing/upgrade.
- **Not tested - final artefact verification timing:** the final clean-tree release zip is built after
  this status document is committed; its exact SHA-256, size and verification result are recorded in
  `docs/releases/v1.0.0.md` (outside the bundle) and in the release report.
- **Not implemented - code signing:** release binaries, zip and MSI are unsigned; SmartScreen/Defender
  may warn. Integrity relies on distributing the `.sha256` sidecar together with the zip through a
  trusted channel and running `verify-release.ps1`.

---

## 18. Known limitations

1. **A physical unplug is unverified on hardware.** Notification delivery, the removal decision and the
   return are proven on the reference machine through software device changes (`Remove` deletes the
   node, `Disable` keeps it), but no cable was pulled: a real unplug, a replug into another port and the
   identity behaviour that follows still rest on unit tests (D-021).
2. **The dashboard has no assistive-technology verification.** Labels, focus order, skip link, keyboard
   operation and table semantics are built and reviewed, but no screen-reader pass (NVDA or TalkBack) has
   been run against the screens (§9.7).
3. **Heartbeat latency floor unexplained** (~5 ms; §4.3).
4. **Session-scoped severity is implemented (resolved post-1.0.0).** The roadmap's "in session"
   versus "outside session" severity input arrived with customer sessions; each rule now stores both
   values, and the engine chooses from the PC's live session and links that session on the alert
   (D-077, §33). Operator-calibrated rules keep their old value in both contexts until each is changed,
   and an untouched venue adopts the new lower outside-session default for removals.
5. **Static assets are compressed (resolved post-1.0.0).** The Stage 07 baseline moved 583 KiB where the
   gzipped bundle was 173 KiB because the server did not negotiate `Content-Encoding` (D-040). Marked
   dashboard text assets now use gzip when offered and keep `Vary: Accept-Encoding`; API responses,
   fonts, images and assets under 256 bytes remain unencoded (D-067, §23).
6. **`tamper_suspected` has a rule and no producer.** The row exists so the settings surface is complete;
   the inventory rules that would raise it are a later stage (§8.7).
7. **Hub correlation is a ten-second time window.** A hub and an unrelated device removed seconds apart on
   the same PC collapse into one alert, which lists both in its detail (D-036).
8. **The request limiter is in-process and per address.** One server per venue is the deployment unit, so a
   shared counter would be infrastructure the product does not have. It stops one address flooding any request
   class; it cannot see a caller that rotates addresses, it resets when the process restarts, and a second
   process would have its own budgets (D-052).
9. **The limiter's bounds are code, not measurements.** The 4 096-entry map, its eviction order and the
   poisoned-mutex fallback are unit-tested; no run has filled the map or contended its mutex under real
   parallelism (§13.7).
10. **Internal peripherals are reported.** A card reader or fingerprint reader on the internal USB bus is
    indistinguishable from a peripheral by bus evidence alone. The dashboard must present classification
    as a classification and let the owner correct it.
11. **Bluetooth identity falls back to the instance tier.** Bluetooth devices are recognised as external
    but are not resolved to their Bluetooth address yet (Stage 03 follow-up).
12. **Single-venue.** The schema has no venue dimension yet; multi-venue is a Stage 12+ question.
13. **CI is still not running on GitHub** — the workflow file needs the `workflow` scope to push. The gate
    has run locally and passed; that is a weaker claim than a green pipeline and is stated as such.
14. **Dependency checks are green (resolved post-1.0.0).** The two `cargo audit` lockfile advisories
    (`libsqlite3-sys` RUSTSEC-2026-0459 and `rsa` RUSTSEC-2023-0071) were cleared by the sqlx 0.9.1
    upgrade in §35 (D-079), and the `chrono` unmaintained warning (RUSTSEC-2026-0543) was cleared by
    moving timestamps to `time` 0.3.55 in §36 (D-080). `cargo audit` exits 0 with 0 vulnerabilities
    and 0 warnings; `cargo deny check` passes with no advisory ignores.
15. **Outbox compaction is threshold-based (resolved post-1.0.0).** `redb` kept its high-water mark
    after eviction; Stage 12 quantified it at 765 bytes/event over 10 000 events, so the default
    50 000-event cap corresponded to roughly 38 MiB. The runtime now compacts the file at startup and
    hourly when it is at least 4 MiB and `redb` reports more than twice the stored payload plus 512 KiB
    of fragmented or free space (D-070, §26). A file under those thresholds or one that is mostly live
    keeps its high-water mark, and the compaction pause at the full cap is not measured.
16. **Configuration changes are not versioned.** A reload keeps no history of previous values, so a
    mistyped edit that parses is applied and the previous value is gone.
17. **The one-hour idle measurement is complete over one hour but not over a month (resolved
    post-1.0.0).** Stage 12 ran 808.5 s (13.5 min) and measured 0.52 % of one core, slightly above the
    0.5 % budget. Post-1.0.0 §40 (D-084) ran 3 600.3 s (719 five-second samples, release console agent,
    four devices, link disabled) and measured **0.471 % mean of one core**, meeting the 0.5 % budget, with
    17.43 MiB peak working set and 8.74 MiB peak private bytes. One hour is enough to check the budget;
    a service that runs for a month is covered only by the two-hour soak in §41 (D-085), whose post-warm-up
    server working set drifted slowly upward (+0.58 MiB between halves), and a month-long stability run
    remains an open Low item in §19.
18. **`probe` cannot read the outbox while the service runs.** One process at a time is a `redb`
    property; the CLI reports `outbox_unavailable` rather than an empty queue.
19. **The venue CA is a manual, single-host secret.** `krida-server init` writes the CA key beside the
    certificate, tightens its ACL to Administrators, SYSTEM and owner rights, and applies no passphrase;
    custody of the host is a deployment obligation that the product does not yet help with (D-032).
    Post-1.0.0 `rotate-ca`/`retire-ca` replace the CA without fleet re-enrolment (D-078, §34), but
    distributing the new `venue-ca.pem` and restarting agents/browsers remain manual operator steps.
20. **Event-batch round trips are eliminated and the load distribution is measured (resolved
    post-1.0.0).** The Stage 05 smoke run answered batches in 16–508 ms against ~12 ms for a heartbeat,
    while Stage 04 measured ~2 300 events/s for 50-event batches (§5.5), and the cause was not isolated
    then. Post-1.0.0 the handler's per-event upsert/presence/insert loop was replaced by one set-based
    transaction (D-082, §38): on the debug test profile, in-process router and loopback PostgreSQL 16,
    200-event batches median 1.57 ms/event (keyboard disconnects), 2.23 (toggle) and 0.25 (storage
    connects), against 15.10 / 15.56 / 13.24 before. Post-1.0.0 §39 (D-083) then added a bounded
    per-batch latency histogram to the agent link and simulator/load summary: release-build TLS loopback
    runs at 10 / 50 / 100 simulated PCs (30 s) measured p50 19.2 / 13.3 / 14.3 ms and p95 48.6 / 39.9 /
    63.5 ms with zero failures (100-agent 60 s confirmation: p50 11.5 ms, p95 32.3 ms, p99 151.6 ms,
    max 207.5 ms). The 30 s 100-agent p99/max (696.3 / 886.9 ms in the tabulated run, 548.9 / 644.2 ms in
    an earlier repeat) are sensitive to transient host and startup contention in the single-process
    simulator. The Stage 05 TLS/smoke range was not re-run under identical conditions, and real-LAN
    transport remains untested.
21. **Agent credentials expire at a server ceiling (resolved post-1.0.0).** The server enforces
    `KRIDA_CREDENTIAL_MAX_AGE_HOURS` (default 1440 h / 60 days) and accepts an expired but unrevoked
    credential only for rotation (D-069, §25). Revocation remains the immediate control, and expiry does
    not detect a cloned credential used alongside the real agent.
22. **The active agent log cannot be opened by a naive reader.** The running agent holds the file, so
    `ReadAllText` and friends fail until it stops; a share-mode-aware reader works (§7.6). An operator
    tailing the log with a tool that assumes shared access will see an error, not a stream.
23. **Agent transport has only been measured on loopback.** Stage 12 drove 100 simulated PCs over pinned
    TLS, but all on one host over loopback; no switch, no venue firewall, no real NIC, and no run at the
    default heartbeat cadence for a full venue day.
24. **The alert engine was measured on a debug build.** The 26 ms median in §8.5 is a floor from an
    unoptimised test binary; the release figure is unmeasured, so no capacity claim is made from it.
25. **Only Chromium has rendered the dashboard.** Firefox and WebKit/Safari were not exercised. The app
    uses no browser-specific API, but that is an argument rather than a test (§9.7).
26. **Narrower than 1024 px is untested.** The shell is designed for a venue console; the queue's
    horizontal scroll at 1024 px was deliberately verified, but no phone or tablet layout exists.
27. **The live channel's caps are verified at their bounds (resolved post-1.0.0).** The 1 024-ticket
    cap, the concurrent last-slot race, the 503 `live_ticket_capacity` refusal, the 64-socket cap, the
    503 `live_at_capacity` refusal, delivery to all 64 sockets and slot/permit release are driven
    through the real HTTP and WebSocket paths (D-073, §29). The run is loopback, server-side and does
    not combine the caps with simulated agent ingestion.
28. **Alert rules are editable, and the disconnection policy is the only venue-wide setting.** There is no
    screen for anything else — user management, retention windows and agent enrolment all remain
    environment variables or CLI commands (`krida-server init`, `krida-cli`).
29. **Dashboard load was measured on loopback against a debug server.** No venue laptop, no Wi-Fi and no
    release build. The 84 ms first contentful paint is a floor for the serving path, not an end-to-end
    claim (§9.5).
30. **There is no automated visual regression.** Screens were checked by driving a browser and reading
    screenshots per run; nothing compares them between commits.
31. **The register was filled one unit at a time (closed).** A venue with existing stock now has a bulk
    CSV import (up to 1 000 rows, all-or-nothing, template download) and a filtered CSV export capped at
    20 000 rows with a `# TRUNCATED` marker (D-081, §37). Import only adds units; bulk edit/update and
    files above 1 000 rows are not supported.
32. **`fleet.changed` delivery was untested until post-1.0.0 (closed).** The frame is published on every
    inventory mutation and the client invalidates its caches on receipt;
    `fleet_changes_reach_a_subscribed_dashboard_socket` now drives a subscribed socket through every
    scope and asserts refused mutations announce nothing (§28, D-072).
33. **Inventory serial matching has not met a real Windows serial.** The normaliser is unit-tested and the
    fixtures use synthetic serials; no run has compared a real `USB\VID…` serial string against the register.
34. **A session is bookkeeping, not an enforceable rental.** It records who rented which PC and for how long;
    the product cannot warn the customer, lock the machine or end the session at the planned time, and it has
    no price, so there is no billing (§12.3, D-050).
35. **The desk check has never run against a physical PC.** It compared the register with the fixture fleet;
    no real rental recorded a real serial leaving a real desk (§12.8).
36. **The heartbeat's session notice has no consumer.** The wire contract and the server's states are tested,
    but no agent UI shows a customer their remaining time.
37. **The policy escalates to an alert, not to a person.** Warning and escalation are two alert kinds in the
    same queue; there is no paging, SMS or e-mail channel, so a venue that does not watch the dashboard learns
    about a silent machine when someone next looks.
38. **The Stage 12 load model is one process on one host.** The simulator runs one thread per simulated PC
    inside one OS process sharing one clock and one CPU; it does not measure SCM service start, DPAPI
    custody across separate users, or network contention between hosts.
39. **Recovery cover is partial.** The server-kill and database-restart drills both passed without loss;
    the agent transport's dropped-TCP retry, the server's dropped-socket permit release and fresh-ticket
    reconnect, and concurrent redemption of one ticket are now covered by integration tests (D-075, §31),
    but a release-binary fleet dropped-TCP drill with database row deltas and a database failure during
    a maintenance sweep were not driven.
40. **Soaks were short; the two-hour soak is done but a month-long run is not.** The Stage 12 mixed soak
    ran 10 minutes and the Stage 12 idle window 13.5 minutes; post-1.0.0 §40 (D-084) measured the idle agent
    for one full hour, and §41 (D-085) ran a two-hour (7 201.23 s) 30-agent mixed soak with a concurrent
    idle agent: 108 146 events delivered exactly once, zero failures/duplicates/dropped, server peak working
    set 28.70 MiB and idle-agent peak 23.76 MiB. The server working set drifted slowly upward after warm-up
    (+0.58 MiB between post-warm-up halves; 10-minute block means 27.40 → 28.33 MiB), so whether that drift
    is bounded and a month-long stability run remain unmeasured (Low open item in §19).
41. **No real venue LAN or Wi-Fi load.** All Stage 12 figures are single-host loopback with distinct
    loopback source addresses (`127.0.0.1 + i`); switches, Wi-Fi and firewalls are untested under load.
42. **Dashboard and live-channel behaviour under fleet load was not re-measured.** The Stage 08 list and
    Stage 07 socket figures remain single-client debug-build numbers; 1 024 tickets / 64 sockets were not
    driven concurrently with simulated agents.
43. **Idle CPU budget is met over one hour (resolved post-1.0.0).** The agent wakes every 250 ms and
    enumerates devices each tick; Stage 12's 13.5-minute window measured 0.52 % of one core against a
    0.5 % target. Post-1.0.0 §40 (D-084) completed the full hour at 0.471 % mean of one core over
    3 600.3 s (max 5-second sample 14.885 % at startup, 4.993 % excluding it), so the tick/enumeration
    path was kept unchanged. The installed-service and networked idle cases remain unmeasured.
44. **The agent MSI is unsigned and WiX is not vendored.** Rebuilding requires an external WiX 3.14
    binary directory; SmartScreen/Defender may warn and operators must verify the SHA-256 sidecar.
45. **The in-place MSI major upgrade was not driven.** Only clean install and clean uninstall ran; the
    configuration-preservation attributes (`NeverOverwrite`/`Permanent`) and `MajorUpgrade` are asserted
    by inspection, not by an executed upgrade.
46. **Backup/restore was not exercised through native PostgreSQL binaries.** The Docker container's
    `pg_dump`/`pg_restore` ran on loopback; the `-DatabaseUrl` path, a native PostgreSQL 16 install, the
    dedicated `krida_app` role and a scheduled backup task were not run. Scale was two small fresh
    databases, not a venue-sized history.
47. **No real venue LAN deployment has been run.** Server deployment verification used one host over
    loopback with `localhost`/`127.0.0.1` SANs; DNS/hosts naming, a second machine, switches/firewalls,
    hostname-mismatch and expired-certificate refusal were not driven on a LAN. The Stage 12 transport
    figures remain loopback.
48. **The server service host is Windows-only and rotation is unit-tested only.** No Linux service
    unit exists; the installed-CLI `rotate-server`/`rotate-ca`/`retire-ca` path, service restart and its
    `LocalService` ACL regrant were not run end to end elevated. `server.env` is rewritten by each install.
49. **Elevated deployment verification is manual.** The scripts require UAC and a clean machine; they are
    not part of CI, and no unattended path exists.
50. **The `chrono` advisory is closed (resolved post-1.0.0).** The timestamp migration in §36 (D-080)
    replaced `chrono` with `time` 0.3.55 across the workspace, removed the D-059 advisory ignore from
    `deny.toml` (`ignore = []`), and cleared RUSTSEC-2026-0543 from `cargo audit`; `cargo deny check`
    passes with no advisory ignores.
51. **The Stage 14 acceptance run proves the software pipeline, not physical hardware.** Five mock
    peripherals ran in separate agent processes on one host; five physical PCs, a physical USB
    unplug/replug/port change and SetupAPI notification delivery remain **Not tested** (`END_TO_END_ACCEPTANCE.md`
    §3, D-060).
52. **Browser acceptance is Chromium-only and ignores certificate errors in the harness.** Edge 159 and
    Chrome 158 completed the scenario; Firefox, WebKit/Playwright, NVDA and TalkBack were not installed
    or available (`END_TO_END_ACCEPTANCE.md` §5, §7).
53. **Step 2 and step 4 of the acceptance scenario use product workflows.** There is no separate PC-create
    API: step 2 issued five single-use enrolment tokens and the PC rows were created on enrolment in
    step 3; step 4 registered the 15 assets through `POST /api/v1/inventory` (D-060).
54. **The demonstration uses shortened agent presence timings and heartbeat/offline thresholds.** Presence
    settle times were 150/150/1000 ms and the server ran with `KRIDA_HEARTBEAT_SECS=5` and
    `KRIDA_OFFLINE_AFTER_SECS=10`; production defaults were not exercised by this scenario. The built-in
    `peripheral_removed` rule kept its default 20 s verification and 300 s cooldown.
55. **Raw Stage 14 evidence is kept outside version control.** It contains ephemeral session cookies,
    WebSocket ticket URLs and machine paths; only the evidence summary, hashes and screenshot list are
    published in `END_TO_END_ACCEPTANCE.md`.
56. **Release artefacts are unsigned.** The v1.0.0 release zip, extracted binaries and any MSI built from
    the bundle have no Authenticode signature; SmartScreen/Defender may warn. Integrity rests on the
    SHA-256 sidecar + `verify-release.ps1` obtained through a trusted channel, not publisher identity
    (D-062, `SUPPORT.md`).
57. **The Stage 15 documentation review is unprivileged and partial.** It exercised the fresh
    release-bundle deployment in foreground emulation over loopback TLS with Docker-transport
    PostgreSQL; elevated service installation/removal, firewall/ACL checks and the native PostgreSQL
    paths were **Blocked** and remain evidenced only by Stage 13. A venue deploying the service path is
    the first to exercise those guide sections on a clean elevated machine.
58. **No v1.0.0 agent MSI artefact was produced.** WiX 3.14.1 is not installed on the release host, so
    the release publishes only `krida-v1.0.0-windows-x64.zip`; the MSI build script's default version is
    `1.0.0`, but the last built MSI artefact is the Stage 13 `0.1.0` package. Operators who want an MSI
    must build it from the release bundle with WiX 3.14.1.
59. **The release manifest records the parent commit.** `RELEASE-MANIFEST.json` records the clean
    commit that was checked out when the bundle was built; the release-notes commit that follows changes
    only `docs/releases/v1.0.0.md`, which is excluded from the bundle (D-062, `VERSIONING.md`).
60. **`build-release.ps1` packages, it does not compile.** Operators rebuilding a bundle must first run
    `cargo build --workspace --release` and the web build; the script validates the expected binaries
    and `web/dist/index.html` and fails if any input is missing.
61. **There is no automated documentation build or published HTML site.** Guides are Markdown in the
    repository/bundle; `docs/releases/v1.0.0.md` is not inside the zip to avoid checksum circularity,
    and the release zip must be attached to the tag/release separately (not committed to git).
62. **Support is best effort with no SLA.** No contractual response/resolution time or payment channel
    applies unless separately agreed; several venue-requested capabilities (external notifications,
    dashboard user/password administration, mobile app, signing) are explicitly not in v1.0.0 (D-064,
    `SUPPORT.md`).
63. **CA rollover is operator-driven and has no overlap deadline or fleet inventory.** `rotate-ca` opens
    a cross-signed overlap and `retire-ca` closes it; the server refuses a second `rotate-ca` until
    retirement, but nothing tracks which gaming PCs still pin the old root. A PC missed during
    distribution works until retirement and then fails TLS until it receives the new `venue-ca.pem` and
    restarts. The loopback handshake tests use the debug build; multi-machine LAN, browser trust-store
    distribution and the elevated service ACL regrant were not exercised (§34).
64. **The workspace MSRV is 1.94; the advisory gate is green.** sqlx 0.9.1 requires Rust 1.94
    (D-079, §35); the pinned toolchain is 1.100.1, but a contributor on an older stable gets Cargo's
    MSRV refusal. The `chrono` → `time` migration (§36, D-080) removed the last dependency advisory
    and `deny.toml` has no ignores; the wire format remains pinned by the hand-written
    `krida_core::timestamp` formatter and its tests.

---

## 19. Open items carried forward

No product-defect item in this table was closed outright by Stage 15; items targeted at 15 were not
re-run by the unprivileged documentation review and are carried as **post-1.0.0** with their targets
updated below. The Stage 15 deliverables (guides, release tooling, checksums and tag) are complete, but
the v1.0.0 release inherits every unresolved limitation listed in §18.

| Item | Severity | Target |
| --- | --- | --- |
| Heartbeat latency investigation | Low (capacity is sufficient) | post-1.0.0 |
| Real-LAN transport measurement | Medium - loopback only so far (100 simulated PCs at Stage 12) | post-1.0.0 |
| Register matched against a real Windows serial | Medium — the normaliser meets synthetic serials only | 02/03 follow-up |
| Assistive-technology pass (NVDA/TalkBack) | Medium - semantics built, not AT-verified | post-1.0.0 |
| Cross-browser verification (Firefox, WebKit) | Low - Chromium only so far | post-1.0.0 |
| `tamper_suspected` has a rule and no producer | Low - the row is inert until inventory rules exist | later |
| Alert engine measured on a debug build only | Low - 26 ms median is a floor, not a capacity claim | post-1.0.0 |
| Physical unplug, replug and port change on hardware | Medium — the software removal path is proven; only a cable is missing | 02 follow-up |
| A desk check has never run against a physical PC | Medium — the fixture fleet supplied the devices; no real rental with a real unplug | 02/03 follow-up |
| The heartbeat session notice has no consumer | Low — the wire contract is tested; no agent UI displays it | agent UI stage |
| Sessions record no price, so there is no billing | Low — duration and end reason are recorded; invoices are not a feature | later |
| Bluetooth identity resolution | Low | 03 follow-up |
| CI on GitHub | Medium | as soon as credentials allow |
| Health history has no release-build or multi-reader measurement | Low - 124 ms worst sample on debug | post-1.0.0 |
| No agent on real hardware has sent a health sample | Medium - wire type and ingestion are tested, the physical PC is not enrolled | 02/03 follow-up |
| Database failure during a maintenance sweep | Low - only active-ingestion restart was drilled | post-1.0.0 |
| Month-long stability run / slow server memory drift | Low - §41 ran 2 h mixed + concurrent idle (zero loss, peak WS 28.70 MiB) but post-warm-up WS drifted +0.58 MiB between halves | post-1.0.0 |
| Dashboard list and live-channel latency under fleet load | Medium - Stage 12 load had no dashboard client | post-1.0.0 |
| Native PostgreSQL deployment, dedicated `krida_app` role, native `pg_dump`/`pg_restore` path and scheduled backup task | Medium - Stage 13 verified the Docker-transport path on fresh databases; Stage 15 review used Docker transport only | post-1.0.0 |
| Agent MSI code signing and in-place major-upgrade run | Medium - package is unsigned; `-UpgradeMsiPath` was not run; v1.0.0 MSI was not built (WiX unavailable) | post-1.0.0 |
| Real multi-machine venue LAN deployment and non-loopback TLS name/hostname/expiry test | Medium - Stage 13 verified single-host loopback only | post-1.0.0 |
| Unattended deployment verification in CI | Low — scripts require UAC elevation and a clean machine | as soon as credentials allow |

Closed by Stage 11: rate limiting on agent and operator routes (the token-bucket limiter) and request size
limits on ingestion (the 512 KiB cap). Both were High/Medium in this table and are now enforced rather than
planned; the residual limits of the in-process limiter are §18.8 and §18.9.

Closed by Stage 13: the dependency-policy decision (`CDLA-Permissive-2.0` allow-listed, `RUSTSEC-2026-0543`
reviewed ignore, `cargo deny check` passes — D-059) and venue CA custody/leaf-rotation guidance with the
`rotate-server` command (`DEPLOYMENT.md` §6); automated CA rollover remained open at that point and
was closed post-1.0.0 (§34). The remaining items originally listed for Stage 13 were outside the
installer scope and are carried to Stage 14/15.

Closed by Stage 14: the reproducible acceptance harness now exists (`scripts/e2e/`) and executed steps 1-13
with timestamped evidence on the release server, five separate agent runtimes and Edge/Chrome browsers
(`END_TO_END_ACCEPTANCE.md`, §16). No open item in the table is closed outright: Chromium browser passes
ran for Edge 159 and Chrome 158, while Firefox/WebKit, NVDA/TalkBack, the one-hour idle CPU run,
real-LAN transport measurement and physical USB hardware remain **Not tested** and are carried into
Stage 15.

Closed by Stage 15: the commercial-readiness deliverables - administrator/installation/troubleshooting
guides, versioning and upgrade policy, demo environment, support expectations, design-only mobile
architecture, deterministic release bundle with manifest/checksums and the v1.0.0 tag - are complete
(§17, `docs/releases/v1.0.0.md`). No unresolved product item in the table above was closed by Stage 15:
the unprivileged documentation review did not re-run elevated service/MSI, native PostgreSQL, real-LAN,
physical hardware, AT/cross-browser or long-duration performance checks, and those remain listed for
post-1.0.0.

Closed post-1.0.0: static asset compression (`Content-Encoding: gzip` for marked dashboard assets with
`Vary: Accept-Encoding`, D-067) was removed from the table and verified in §23. Server-driven credential
expiry (D-069) was removed and verified in §25. Outbox compaction (D-070) was removed and verified in
§26. Concurrent asset assignment and concurrent session start on one PC were removed and verified in §27
(D-071). `fleet.changed` delivery on a subscribed socket was removed and verified in §28 (D-072). The
live-channel 64-socket and 1 024-ticket caps and their release behaviour were removed and verified in
§29 (D-073). The two-operator session-end race noted in D-071 was verified in §30 (D-074). Dropped TCP
with a healthy server, concurrent redemption of one live ticket and the dashboard client's stale-ticket
reconnect guard were removed and verified in §31 (D-075); a release-binary fleet dropped-TCP drill remains
**Not tested**. Export truncation at the 20 000-row cap was removed and verified in §32 (D-076): the file
carries a final `# TRUNCATED` marker row and both endpoints are tested at 20 001 matching rows. Export
latency at the cap under load remains **Not tested**. Session-scoped alert severity was removed and
verified in §33 (D-077): rules carry separate outside-session and in-session values, the engine chooses
from the live session and records it on the alert. Post-1.0.0 venue CA rollover was removed and verified
in §34 (D-078): `rotate-ca` opens a cross-signed overlap so old- and new-root-pinned agents both
validate, and `retire-ca` ends old-root trust without re-enrolling the fleet. The `sqlx` 0.8.6 → 0.9.1
upgrade was removed and verified in §35 (D-079): both `cargo audit` lockfile advisories are cleared,
`cargo audit` exits 0, and `cargo deny check` passes. The `chrono` → `time` timestamp migration was
removed and verified in §36 (D-080): both lockfiles and the compiled graph contain no `chrono`,
`cargo audit` exits 0 with 0 vulnerabilities and 0 warnings, and `deny.toml` has no advisory ignores.
Inventory bulk entry, import and export was removed and verified in §37 (D-081): the register has an
all-or-nothing UTF-8 CSV import with template and `assets.import` audit, and a filtered CSV export
capped at 20 000 rows with formula guarding, a truncation marker and `assets.export` audit. A 20 000-row
export latency-under-load run and a browser-driven import/export pass remain **Not tested**.
Single-transaction batch ingestion was removed from the table and verified in §38 (D-082): the handler
persists a validated batch with one liveness update, one device upsert per stable key, one set-based
event insert and post-commit alerts for stored events in one transaction, cutting debug in-process
200-event batches from 13.24–15.56 to 0.25–2.23 ms/event; per-batch latency distribution under Stage 12
load was then measured and removed in §39 (D-083): the real agent link records a bounded histogram of
accepted batch round trips and the release-build TLS loopback load runs measured p50 13.3–19.2 ms and p95
39.9–63.5 ms across 10/50/100 simulated PCs (30 s), with a 60 s 100-agent confirmation at p50 11.5 ms /
p95 32.3 ms. The dashboard refresh and accessibility audit are recorded in §22. The one-hour idle CPU
measurement was removed from the table and verified in §40 (D-084): the release console agent measured
0.471 % mean of one core over 3 600.3 s (719 five-second samples, 4 devices, link disabled), below the
0.5 % budget, with 17.43 MiB peak working set and no runtime change. The two-hour mixed + concurrent idle
soak was removed with the multi-hour soak item and verified in §41 (D-085): 108 146 events delivered
exactly once over 7 201.23 s (p50 20.735 / p95 42.495 / p99 53.247 ms), zero failures/duplicates/dropped,
server peak WS 28.70 MiB, idle agent 0.485 % from total CPU time and 23.76 MiB peak WS, with the small
slow server working-set drift disclosed; the installed-service and networked idle cases and a month-long
stability run remain open.

---

## 20. Next recommended task

**Post-1.0.0 hardening and open-item programme.** The roadmap has no Stage 16 defined; the recommended
next work is the highest-impact open items in §19, in this order:

1. **Release signing and MSI delivery:** code-sign the release binaries/MSI, rebuild
   `KridaAgent-1.0.0-x64.msi` with WiX 3.14.1 on a host that has it, and exercise the in-place
   major-upgrade path.
2. **Elevated and native-PostgreSQL verification:** run `install-server.ps1` / service lifecycle on a
   clean elevated Windows host, validate the native PostgreSQL 16 deployment, `krida_app` role and
   `pg_dump`/`pg_restore` backup path, and add an unattended deployment check where elevation allows.
3. **Real venue validation:** deploy on a multi-machine LAN with DNS/TLS name checks, exercise a
   physical five-PC setup and physical USB unplug/replug, and record real-LAN transport, installed-service/
   networked idle and dashboard/live-channel under load (the one-hour idle CPU budget was met in §40,
   D-084; the two-hour mixed + concurrent idle soak in §41, D-085, is single-host loopback and left a
   slow server working-set drift open for a month-long run).
4. **Product gaps that affect daily operation:** dashboard user/token administration, self-service
   password change (D-068, §24), server-driven credential expiry (D-069, §25) and outbox compaction
   (D-070, §26) were completed post-1.0.0; the concurrent asset-assignment and session-start races are
   now verified (D-071, §27), `fleet.changed` delivery reaches a subscribed socket (§28, D-072), the
   live-channel ticket and socket caps are verified at their bounds (§29, D-073), the two-operator
   session-end race is verified (§30, D-074), dropped TCP with a healthy server and the live-ticket
   reconnect race are covered at the protocol boundary (§31, D-075), capped exports mark a shortened file
   and are tested at 20 001 rows (§32, D-076), session-scoped alert severity is implemented and tested
   (§33, D-077), venue CA rollover uses a cross-signed overlap with `rotate-ca`/`retire-ca` (§34, D-078),
   and the server data layer moved to sqlx 0.9.1 with the lockfile advisories cleared (§35, D-079), and
   timestamps migrated from `chrono` to `time` with the advisory ignore removed (D-080, §36); the
   asset register gained atomic CSV import and filtered CSV export (§37, D-081); ingestion batches now
   persist in one set-based transaction with the per-event round-trip bottleneck removed (§38, D-082),
   per-batch latency distribution under release-build TLS loopback load is measured (§39, D-083), and
   the one-hour idle agent CPU budget is met at 0.471 % of one core over 3 600.3 s with no runtime change
   (§40, D-084), and a two-hour mixed + concurrent idle soak ran with zero loss, p95 42.5 ms and peak
   server WS 28.70 MiB while disclosing a small slow server working-set drift (§41, D-085); the remaining
   items in §19 are measurement, hardware, deployment and environment gaps.
   (Static asset compression was completed post-1.0.0 – D-067, §23.)
5. **CI and dependency follow-ups:** enable the GitHub workflow once a token with `workflow` scope is
   available; the sqlx 0.8.6 → 0.9.1 upgrade (§35, D-079) and the `chrono` → `time` migration
   (§36, D-080) are complete, closing the dependency opportunities previously tracked in §19.

**Immediate next open-item recommendation:** the multi-hour soak is complete (§41, D-085) with the slow
server working-set drift disclosed and a month-long run tracked as a new Low item. The next unblocked
open-item candidates are the Low measurement items in §19 (heartbeat latency investigation, release-build
alert-engine measurement, health history release-build/multi-reader measurement) or a targeted longer
stability run to characterize the server drift; the highest-impact remaining items (release signing/MSI,
elevated service and native PostgreSQL, real-LAN/physical hardware) stay blocked by credentials,
elevation, WiX/Authenticode, native PostgreSQL or physical hardware in the current environment.

---

## 21. How this document is maintained

Updated at the end of every stage, before the stage report is written. A claim appears here only after
the corresponding check has actually run. When a claim can no longer be reproduced, it is removed or
downgraded rather than left standing.

---

## 22. Post-1.0.0 dashboard UI refresh and accessibility audit (2026-12-16)

*Not a new stage: presentation-only refresh of the existing Stage 07-10 dashboard, plus the
accessibility defects it surfaced and README evidence. No API contract, database migration, route
permission, alert rule or client-side authorisation rule changed. Rationale and trade-offs are recorded
in D-066.*

### What changed

- New "night desk" design system applied across all screens and shared primitives (`web/src/styles/index.css`,
  shell, login, overview, tables, cards, buttons, dialogs, menus, pagination, tooltips, toasts, empty/loading/error
  states, favicon). Dark default and complete light theme remain, with `theme-color` and pre-paint init.
- Bundled self-hosted `Manrope Variable` and `JetBrains Mono Variable` fonts (`@fontsource-variable/*`).
  `web/vite.config.ts` sets `build.assetsInlineLimit: 0` so font subsets ship as same-origin `.woff2` files;
  the CSP keeps `font-src 'self'` with no `data:` fonts and no relaxation.
- Accessibility fixes: login wraps both panels in one `<main>` landmark; account menu trigger exposes visible
  text plus an `sr-only` "Account menu" suffix (optional `Menu.label`); controlled dialogs capture their opener
  and restore focus on close; the mobile navigation drawer is a labelled modal (`role="dialog"`,
  `aria-modal="true"`) with initial focus, Tab trap, Escape/overlay/close dismissal and focus return to the
  menu button. Consistent horizontal table wrappers added on list screens.
- New tests: `web/src/components/ui/dialog.test.tsx` (controlled and triggered focus return, labelled content)
  and `web/src/components/layout/AppShell.test.tsx` (modal drawer, focus trap, Escape and close-button focus
  restore); `web/src/app/auth.test.tsx` asserts a single login `main` landmark.
- `README.md` rewritten with feature overview, architecture, status, audit evidence and a 23-image responsive
  WebP gallery (dark, light and mobile; about 1.2 MiB under `docs/screenshots/`). Captures were made against
  the release server over loopback TLS with a scratch database and API-seeded data; no credentials or cookies
  appear in the images.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 393 passed, 0 failed, 3 ignored | Release gate run 2026-12-16; ignored tests are the documented pre-existing ignores |
| `cargo build --workspace --release` | **Passed** | Exit 0 |
| `cargo deny check` | **Passed** | Exit 0 (policy unchanged; `cargo audit` remains triaged-failing per §5.4.1 of the testing strategy) |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script test suite |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 14 files, 124 tests; JS 203.7 KiB / 210, CSS 9.7 KiB / 20, entry 162.3 KiB / 180 | `pnpm` gate against final tree |
| axe-core 4.14.1 browser audit (17 states) | **Passed** — 0 violations; 1-2 incomplete checks per state | Headless Chrome over CDP against release server over loopback TLS; WCAG 2.0/2.1 A/AA, WCAG 2.2 AA and best-practice tags; method in `TESTING_STRATEGY.md` §6.1 |
| Browser keyboard/focus/theme/login-landmark harness | **Passed** — 18 of 18 checks | Headless Chrome CDP; skip link, theme persistence and `theme-color`, account menu, dialog focus return, focus rings, reduced motion, drawer focus trap/Escape, single login `main` |
| Runtime console errors during capture/audit | **Passed** — 0 unexpected | 4 expected unauthenticated `/api/v1/auth/me` 401 probes on the login screen |
| Security headers / CSP compatibility on served dashboard | **Passed** | `https://127.0.0.1:8460/` response carries CSP with `font-src 'self'`, `frame-ancestors 'none'`, `object-src 'none'`, `base-uri 'none'`, `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, HSTS; 12 same-origin `.woff2` assets and no `data:font` URL in built CSS |
| `git diff --check` and secret/mojibake scan | **Passed** | No whitespace errors, no mojibake in changed UTF-8 docs, no credentials/secrets in diff or screenshots |
| Assistive technology (NVDA/TalkBack) | **Not tested** | Not installed on the reference host |
| Firefox / WebKit | **Not tested** | Audit and captures ran in Chromium (Chrome) only |
| Browser audit as a repository CI job | **Not implemented** | Harnesses were scratch Node scripts run manually; procedure recorded in `TESTING_STRATEGY.md` §6.1 |

### Known limitations

- The browser audits/captures are manual scratch tooling, not a checked-in automated suite; a future CI browser
  job would make regressions in accessibility or visual polish block merges.
- axe-core covers only automated rule checks; focus order beyond the harnessed paths and screen-reader reading
  order have not been manually verified with assistive technology.
- The 1-2 "incomplete" results per state are axe items requiring human review (for example colour-contrast
  checks on gradient/overlay surfaces) and are not counted as passes or failures.
- No new capability, remote control, hidden monitoring or client-side authorisation was introduced by this
  refresh.

---

## 23. Post-1.0.0 static asset compression (2026-12-16)

*Not a new stage: closes the D-040 deferred serving optimisation and the §19 open item. No API contract,
database migration, route permission or CSP rule changed. Decision record: D-067.*

### What changed

- `crates/krida-server/src/routes/web.rs`: `MIN_COMPRESS_BYTES = 256`, a `CompressibleAsset` marker
  attached by `asset_response`, and a `should_compress` predicate requiring the marker plus a
  text/JSON/SVG content type.
- `crates/krida-server/src/routes/mod.rs`: `tower-http` `CompressionLayer` (the `compression-gzip`
  feature was already enabled in the server manifest) with
  `SizeAbove::new(web::MIN_COMPRESS_BYTES).and(web::should_compress)`, placed inside `security_headers`
  so all defensive headers remain outermost.
- `crates/krida-server/Cargo.toml` (and `Cargo.lock`): `flate2 = "1"` added as a dev-dependency for gzip
  decoding in the integration test; the crate was already present in the lockfile.
- `crates/krida-server/tests/http.rs`: `dashboard_assets_are_compressed_only_when_marked_and_accepted`
  checks gzip encoding and decoding, `Vary: Accept-Encoding`, identity fallback for absent/`identity`/`br`
  offers, shell and asset CSP/cache headers, unchanged fonts and tiny files, unencoded `/healthz`, and
  missing-asset JSON 404s.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| Unit test `routes::web::tests::only_marked_compressible_assets_are_compressed` | **Passed** | `routes::web` suite 6 passed |
| Integration test `dashboard_assets_are_compressed_only_when_marked_and_accepted` | **Passed** | Real router, temporary dashboard, real database; gzip decoded with `flate2`; `http` suite 45 passed |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 395 passed, 0 failed, 3 ignored | Full workspace; ignored tests are the documented pre-existing ignores |
| `cargo build --workspace --release` | **Passed** | Exit 0 |
| `cargo deny check` | **Passed** | Exit 0 (policy unchanged; `cargo audit` remains triaged-failing per the pre-existing advisories in `TESTING_STRATEGY.md` §5.4.1) |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 14 files, 124 tests; JS 203.7 KiB / 210, CSS 9.7 KiB / 20, entry 162.3 KiB / 180 | No frontend source changed; gate re-run against the final tree |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script test suite |
| Release-server gzip negotiation (curl, loopback TLS) | **Passed** | GET of the hashed JS entry with `Accept-Encoding: gzip`: `200`, `content-encoding: gzip`, `vary: accept-encoding`, `content-security-policy: default-src 'none'; frame-ancestors 'none'; base-uri 'none'`, immutable cache header, `x-content-type-options: nosniff`, chunked transfer; GET `/healthz` with gzip: identity, `content-length: 72` |
| Release-server cold-load measurement in headless Chrome 159 | **Passed** — 623,610 bytes decoded → 202,541 bytes encoded; 204,941 bytes total transfer including headers | Loopback TLS, cache disabled, release server with `web/dist`; JS 537,422 → 165,974, CSS 57,394 → 9,851, shell 1,199 → 649, `theme-init.js` 957 → 553, SVG 1,023 → 461, WOFF2 24,532 identity, `/api/v1/auth/me` 60 identity |
| Security headers / CSP on compressed assets | **Passed** | Compressed asset response keeps its CSP, immutable cache control and `nosniff`; shell keeps its application CSP and `no-store`; `security_headers` remains outermost |
| `git diff --check` and secret/mojibake scan | **Passed** | No whitespace errors, no secrets in diff, changed UTF-8 docs decode cleanly |
| Real venue LAN / Wi-Fi transfer timing | **Not tested** | Loopback only; no physical venue network available |
| Brotli or other `Content-Encoding` negotiation | **Not implemented** | Only gzip is enabled; clients offering only `br` receive identity |
| Browser audit/capture as checked-in CI automation | **Not implemented** | Compression measurement used scratch Node/CDP tooling outside the repository |

### Known limitations

- Only gzip is enabled; Brotli is not offered. Assets below 256 bytes, fonts, images and all API
  responses remain identity-encoded by design.
- The transfer measurement is a loopback release-server figure with manual scratch tooling, not a venue
  Wi-Fi or first-paint claim; physical multi-machine LAN timing remains **Not tested**.
- `cargo audit` remains triaged-failing on the previously documented advisories; no new dependency
  entered the built graph (only a dev-dependency lockfile edge), and `cargo deny check` passes.

---

## 24. Post-1.0.0 dashboard administration and self-service password change (2026-12-16)

*Not a new stage: closes the daily-operation administration gap in §20 item 4. The server gains one
session-authenticated route and a transactional password/session update; the dashboard gains the
permission-split `/administration` screen and a password-change dialog in the account menu. No database
migration, CSP relaxation or client-side authorisation control was added. Decision record: D-068.*

### What changed

- **Server.** `POST /api/v1/auth/password` (`Access::Session`) added in
  `crates/krida-server/src/routes/account.rs` with a redacted `ChangePasswordBody`: new password
  12-256 characters and different from the current one, current password verified with Argon2id under
  the existing per-email login throttle, hash updated and every other session for the account deleted
  in one transaction (`store::update_password_and_revoke_other_sessions`) while keeping the calling
  session; audited `user.password_change` with `{revoked_sessions}`. The route is registered in the
  route catalogue and classified `RateClass::Login` in `ratelimit.rs` so it shares the per-address
  login CPU budget.
- **Dashboard API layer.** Zod schemas for users, enrolment tokens and status results;
  `changePassword`, `users`, `createUser`, `deactivateUser`, `enrollmentTokens` and
  `createEnrollmentToken` in `web/src/lib/api/client.ts`; `users` and `enrollmentTokens` query keys.
  Zod now runs `jitless: true` in `schemas.ts` so parsing never probes `new Function` under the strict
  `script-src 'self'` CSP (the probe was caught by the browser but still reported a CSP violation,
  found during browser verification of this scope).
- **Dashboard UI.** Lazy-loaded `/administration` (`web/src/routes/AdministrationPage.tsx`): operator
  accounts card (`manage_users`) and enrolment tokens card (`manage_devices`), create operator dialog
  (lower-cased trimmed email, least-privileged default role), deactivate confirmation, one-time token
  reveal trimmed from state on close, loading/error/empty states, self and inactive rows protected
  from deactivation. `AppShell` navigation uses multi-permission entries, adds **Administration** and
  the account-menu **Change password** item, and mounts `ChangePasswordDialog`. The shared table scroll
  wrapper is now a keyboard tab stop with a visible focus ring.
- **Tests.** Server: `ChangePasswordBody` redaction/validation unit tests; HTTP integration tests for
  wrong current password, weak/unchanged password, session revocation keeping the caller, and audit;
  the HTTP authorisation matrix test gets a larger login budget for that test only because it probes
  both login-class routes per role plus anonymously. Web: 7 administration page tests, AppShell
  account-menu/nav tests, API contract/client/schema tests.
- **Docs.** `ADMINISTRATION.md`, `TROUBLESHOOTING.md`, `SUPPORT.md`, `SECURITY.md`,
  `ARCHITECTURE.md`, `TESTING_STRATEGY.md`, `DECISIONS.md` (D-068) and `README.md` updated.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean after formatting `account.rs` |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 398 passed, 0 failed, 3 ignored | 113 agent (1 ignored), 124 core, 90 server unit (2 ignored), 18 engine, 47 http, 5 security, 1 doctest; ignored tests are the documented pre-existing ignores |
| `cargo build --workspace --release` | **Passed** | Exit 0 |
| `cargo deny check` | **Passed** | `advisories ok, bans ok, licenses ok, sources ok` |
| `cargo audit` | **Failed (triaged, unchanged)** — 2 vulnerabilities, 1 allowed warning | Pre-existing `libsqlite3-sys`/`rsa` advisories and `chrono` unmaintained warning documented in `TESTING_STRATEGY.md` §5.4.1; no new advisory from this scope |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 15 files, 149 tests; JS 207.6 KiB / 210, CSS 9.7 KiB / 20, entry 166.0 KiB / 180 | `pnpm` gate against final tree |
| Browser administration/password harness | **Passed** — 35 of 35 checks | Headless Chrome 159 over CDP against debug server + production `web/dist` over loopback TLS with fresh scratch DB; operator create/duplicate refusal/deactivate + live session revocation, token one-time reveal + DOM discard, password wrong-current error + success, old password refused, new password signs in, other session revoked while caller stays valid, audit entries, 390 × 844 mobile layout |
| axe-core 4.14.1 on new states | **Passed** — 0 violations on 6 new states (23 total across audits), 1-2 incomplete per state | Administration desktop, new operator, new token, token reveal, change password, administration mobile; WCAG 2.0/2.1 A/AA, WCAG 2.2 AA and best-practice tags |
| Browser CSP and runtime cleanliness | **Passed** | 0 `securitypolicyviolation` events outside the axe audit; separate no-axe probe 0 violations on `/administration`, its dialogs, `/settings` and `/inventory`; 0 unexpected console/runtime/log errors (deliberate 409/400 refusals and the unauthenticated `/api/v1/auth/me` probe classified as expected) |
| `git diff --check` and secret/mojibake scan | **Passed** | No whitespace errors, no secrets in diff, changed UTF-8 docs decode cleanly |
| Assistive technology (NVDA/TalkBack), Firefox/WebKit | **Not tested** | Not available on the reference host |
| Elevated service/MSI and native PostgreSQL paths | **Blocked** | Unprivileged shell, WiX unavailable, no native PostgreSQL binaries; unchanged from earlier stages |

### Known limitations

- There is no administrative password reset, no email recovery, no account reactivation, no role-edit
  screen and no manual enrolment-token revocation. A deactivated account keeps its email reserved and
  cannot be reactivated through the API or dashboard; if every owner credential is lost, recovery is not
  supported. An operator who forgot their password needs another owner to create a replacement account
  and deactivate the old one.
- Password change requires the current password and shares the per-email login throttle and per-address
  login budget with sign-in; repeated wrong current-password attempts can lock both paths for the same
  account/address until `Retry-After`.
- The browser harness is manual scratch tooling outside the repository; Chromium only, debug server
  build serving the production bundle. The 35-check run is evidence for the exercised flows, not a
  checked-in E2E suite.
- The three pre-existing ignored tests and the triaged `cargo audit` advisories are unchanged by this
  scope.

---

## 25. Post-1.0.0 server-driven agent credential expiry (2026-12-16)

*Not a new stage: closes the D-034 deferred item and the §20 item 4 "server-driven credential expiry".
The server adds a credential age ceiling and a distinct `401 credential_expired` code; the agent keeps
an expired credential and rotates instead of deleting it. No database migration, new route, CSP change
or client-side authorisation control was added. Decision record: D-069.*

### What changed

- **Server config.** `KRIDA_CREDENTIAL_MAX_AGE_HOURS` (default `DEFAULT_CREDENTIAL_MAX_AGE_HOURS = 1440`
  h / 60 days, validated `1..=8760`) in `crates/krida-server/src/config.rs`. The agent's own default
  rotation remains 720 h (30 days), leaving one missed agent rotation before the ceiling intervenes.
  `install-server.ps1` gains `-CredentialMaxAgeHours` (default 1440, validated) and writes the variable
  to `server.env`.
- **Server authentication.** `store::find_agent_credential` selects
  `COALESCE(credential_rotated_at, enrolled_at)` together with the PC id for an unrevoked credential
  (still a no-write extractor query). `AgentAuth` applies `credential_expired(issued_at, now, max_age)`
  with a `>=` boundary and rejects an expired credential with `ApiError::CredentialExpired`
  (`401`, stable code `credential_expired`). `AgentCredential` is the expiry-agnostic extractor used
  only by `POST /api/v1/agent/credential/rotate`, so an expired but unrevoked credential can rotate;
  revoked and replaced credentials remain `401 unauthorized`. Read-only extraction means refused
  requests do not refresh `last_seen_at`. The now-unused `find_pc_id_by_credential` lookup was removed.
- **Agent handling.** `TransportError::CredentialExpired` is parsed from the exact 401 body code; it
  is not network-retryable and not re-enrolment-triggering. `Link` keeps the credential and sets
  `rotation_required`, forcing `try_rotate` on the next poll after a one-second pause even when the
  local file timestamp says the credential is young. A successful rotation clears the flag and
  installs the replacement; revoked/unknown credentials keep the existing delete-and-re-enrol or
  terminal `Rejected` behaviour.
- **Tests.** New server unit tests for the expiry boundary, config default/override/range rejection
  and the `credential_expired` envelope; agent unit tests for 401 code classification and
  `Link` rotating-not-rejecting; a real-PostgreSQL HTTP integration test proving refusal on heartbeat
  and ingest, no liveness refresh, permitted rotation, invalidation of the replaced secret, and a
  working fresh credential while `enrolled_at` remains old. The existing revocation test still proves
  a revoked credential cannot rotate.
- **Docs.** `DECISIONS.md` (D-069, D-034 and D-015 notes), `ARCHITECTURE.md`, `SECURITY.md`,
  `ADMINISTRATION.md`, `DEVELOPMENT.md`, `DEPLOYMENT.md`, `TROUBLESHOOTING.md`, `TESTING_STRATEGY.md`,
  `agent.toml.example`, `README.md` and this status document updated.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 404 passed, 0 failed, 3 ignored | 116 agent (1 ignored), 124 core, 92 server unit (2 ignored), 18 engine, 48 http, 5 security, 1 doctest; ignored tests are the documented pre-existing ignores |
| Targeted expiry tests | **Passed** | `link::tests::a_server_expired_credential_is_rotated_instead_of_rejected` (1), `transport` classification tests (2), `auth::tests::credential_expiry_triggers_at_the_ceiling_and_not_before`, `error::tests::an_expired_agent_credential_maps_to_a_distinct_401_code`, `http::an_expired_agent_credential_is_refused_except_for_rotation` and the revocation rotation refusal test |
| `cargo build --workspace --release` | **Passed** | Exit 0 |
| `cargo deny check` | **Passed** | `advisories ok, bans ok, licenses ok, sources ok` |
| `cargo audit` | **Failed (triaged, unchanged)** — 2 vulnerabilities, 1 allowed warning | Pre-existing `libsqlite3-sys`/`rsa` advisories and `chrono` unmaintained warning documented in `TESTING_STRATEGY.md` §5.4.1; no new advisory from this scope |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite; AST parse includes updated `install-server.ps1` |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 15 files, 149 tests; JS 207.6 KiB / 210, CSS 9.7 KiB / 20, entry 166.0 KiB / 180 | No frontend source changed; gate re-run against the final tree |
| `git diff --check` and secret/mojibake scan | **Passed** | No whitespace errors, no secrets in diff, changed UTF-8 docs decode cleanly |
| Live agent against a lowered server ceiling | **Not tested** | Unit + real-PostgreSQL integration cover the protocol; the smoke harness still exercises only agent-initiated file-age rotation, and no service restart against a changed ceiling was run |
| Elevated service/MSI and native PostgreSQL paths | **Blocked** | Unprivileged shell, WiX unavailable, no native PostgreSQL binaries; unchanged from earlier stages |

### Known limitations

- The ceiling bounds credential lifetime but does not detect a cloned credential used alongside the
  real agent; revocation and audit review remain the response (T-05).
- A ceiling tighter than the agent's `rotate_after_hours` deliberately causes one refused heartbeat
  or batch per rotation before the agent rotates on the next poll.
- Rotating an expired credential still proves possession of that credential; an attacker holding a
  stolen secret before expiry can rotate it as the agent would. The server filters `revoked_at`, so a
  revoked secret cannot rotate.
- The live smoke/service path for a server-forced rotation was not exercised; the three test layers
  (server unit, agent unit, real-PostgreSQL HTTP integration) are the evidence.
- The three pre-existing ignored tests and the triaged `cargo audit` advisories are unchanged by this
  scope.

---

## 26. Post-1.0.0 agent outbox compaction (2026-12-16)

*Not a new stage: closes the §19 "Outbox compaction" item. The agent runtime now compacts
`outbox.redb` at startup and hourly when the file is mostly free space, returning space after a backlog
drains. No database schema, protocol, configuration knob, new route, CSP rule or client-side
authorisation control was added. Decision record: D-070.*

### What changed

- **Outbox API.** `crates/krida-agent/src/outbox.rs` gains `CompactionReport`, `Outbox::compact()`
  wrapping `redb` 2.6.4 `Database::compact()`, and `Outbox::compact_if_needed()`. A file below 4 MiB
  is skipped; for a larger file, `DatabaseStats` is read in a write transaction that is aborted without
  writing, and compaction runs only when `fragmented_bytes > stored_bytes * 2 + 512 KiB`. The floor
  and slack absorb `redb`'s fixed metadata and geometric growth, so a fresh or mostly live outbox is
  not rewritten hourly.
- **Runtime scheduling.** `crates/krida-agent/src/service.rs` checks compaction on the first tick and
  every hour thereafter (`COMPACTION_CHECK_SECS = 3_600`), immediately after the link poll has closed
  its transactions. `Counters::compactions` increments only when `after_bytes < before_bytes`; a
  successful shrink logs `before_bytes` and `after_bytes` at info level, and a failed check logs a
  warning and retries at the next hourly check without stopping monitoring or delivery.
- **Tests.** Three new agent unit tests: compaction reclaims space after acknowledgement, preserves the
  remaining event and sequence continuity across reopen, and skips a mostly live file; a tiny outbox is
  not compacted; and the runtime compacts a sparse outbox on its first tick, preserves queued events and
  waits for the hourly check before another attempt.
- **Docs.** `DECISIONS.md` (D-070 and D-023 negative note), `ARCHITECTURE.md`, `TESTING_STRATEGY.md`
  (§6.4), `ADMINISTRATION.md`, `TROUBLESHOOTING.md` and this status document updated. Stale §18
  limitation 21 (credential expiry, resolved by D-069 in §25) and the stale troubleshooting note about
  dashboard administration were corrected at the same time.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| Targeted compaction tests | **Passed** — 3 passed | `outbox::tests::compaction_reclaims_space_after_acknowledgement_and_keeps_remaining_events`, `outbox::tests::compaction_does_nothing_for_a_small_outbox`, `service::tests::the_runtime_compacts_a_sparse_outbox_on_its_first_tick` |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 407 passed, 0 failed, 3 ignored | 119 agent (1 ignored), 124 core, 92 server unit (2 ignored), 18 engine, 48 http, 5 security, 1 doctest; ignored tests are the documented pre-existing ignores |
| `cargo build --workspace --release` | **Passed** | Exit 0 |
| `cargo deny check` | **Passed** | `advisories ok, bans ok, licenses ok, sources ok` (duplicate-crate warnings unchanged) |
| `cargo audit` | **Failed (triaged, unchanged)** — 2 vulnerabilities, 1 allowed warning | Pre-existing `libsqlite3-sys`/`rsa` advisories and `chrono` unmaintained warning documented in `TESTING_STRATEGY.md` §5.4.1; no new advisory from this scope |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 15 files, 149 tests; JS 207.6 KiB / 210, CSS 9.7 KiB / 20, entry 166.0 KiB / 180 | No frontend source changed; gate re-run against the final tree |
| `git diff --check` and secret/mojibake scan | **Passed** | No whitespace errors, no secrets in diff, changed UTF-8 docs decode cleanly |
| Compaction at the full 50 000-event cap / real venue disk | **Not tested** | Unit and runtime tests use a temporary debug-build file; the rewrite pause at cap is unmeasured |
| Live service compaction | **Not tested** | The runtime test drives the same loop in-process; no elevated service lifecycle restart with a drained outbox was run |
| Elevated service/MSI and native PostgreSQL paths | **Blocked** | Unprivileged shell, WiX unavailable, no native PostgreSQL binaries; unchanged from earlier stages |

### Known limitations

- Compaction is threshold-based: a file below 4 MiB or with fragmentation no more than twice the stored
  payload plus 512 KiB keeps its high-water mark. The documented ~38 MiB budget at the 50 000-event cap
  still bounds the worst case.
- Compaction pauses the single runtime loop during the rewrite. The pause at the full 50 000-event cap
  and on a real venue disk was **Not tested**; `redb` also requires exclusive database access, so
  compaction runs only between transport polls.
- The failure branch (warning and next-hour retry) is implemented but was not exercised by an injected
  I/O failure test.
- No new dependency was added; `Cargo.lock` is unchanged. The three pre-existing ignored tests and the
  triaged `cargo audit` advisories are unchanged by this scope.

---

## 27. Post-1.0.0 concurrency verification: asset assignment and session start (2026-12-16)

*Not a new stage: closes the two §19 concurrency items. Deterministic real-PostgreSQL HTTP tests now
drive two operators assigning one peripheral at once and two front-desk operators starting a session on
the same PC at once. No production code, schema, protocol, permission, configuration knob or client-side
rule changed; only the integration suite and documentation changed. Decision record: D-071.*

### What changed

- **Deterministic lock observation.** `crates/krida-server/tests/http.rs` gains
  `wait_for_blocked_requests(pool, statement, expected)`. A blocker transaction holds the relevant lock,
  two HTTP requests are spawned against the in-process router, and the helper polls
  `pg_stat_activity` through a separate pool connection until both request backends are in
  `wait_event_type = 'Lock'` running the expected statement (10 s bound). The blocker then commits so
  both requests proceed into a proven overlap rather than a timing-dependent one. Polling through the
  blocker transaction itself does not see the request connections and was the diagnostic defect fixed
  while building the tests.
- **Asset assignment race.** `concurrent_assignments_of_one_peripheral_are_serialised` locks the
  registered peripheral's `assets` row with `SELECT id FROM assets WHERE id = $1 FOR UPDATE`, spawns
  one `POST /api/v1/inventory/{id}/assign` per PC, waits for two blocked
  `FROM assets WHERE id = $1 FOR UPDATE` sessions, and releases the row. Both requests must return
  `200`; the stored `pc_id` is one of the two PCs; and the two `asset.assign` audit rows, sorted as a
  set, must be `(None, first)` and `(Some(first), final)`, proving the row lock serialised the
  read-modify-write and the second operator's `previous_pc_id` names the first operator's PC.
- **Session start race.** `concurrent_session_starts_on_one_pc_leave_one_active_session` holds
  `LOCK TABLE customer_sessions IN SHARE MODE`, spawns two `POST /api/v1/sessions` requests for the
  same PC, waits for two blocked `INSERT INTO customer_sessions` sessions, and releases the table.
  Exactly one must return `200` and the other `409` with `code = "session_active"`; the active-session
  list reports one row matching the winner's id and customer; exactly one row has
  `ended_at IS NULL`; and exactly one `session.start` audit row exists for the winner.
- **Docs.** `DECISIONS.md` (D-071), `TESTING_STRATEGY.md` (§6.5), `SECURITY.md` (Stage 08 and Stage 10
  concurrency rows changed from **Not tested** to **Passed**, plus the `session_active` code
  correction in the sequential row) and this status document (§10.7, §12.5, §17.4, §18, §19, §20, §27).
  The two §19 rows were removed; the remaining two-operator session-end race was left for a later
  scope and is now closed in §30 (D-074).

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| Targeted concurrency tests | **Passed** — 2 passed per run, five consecutive runs | `cargo test -p krida-server --features integration --test http concurrent_` with `KRIDA_TEST_DATABASE_URL`; 2 passed, 0 failed each run (3.0 s average) |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 409 passed, 0 failed, 3 ignored | 119 agent (1 ignored), 124 core, 92 server unit (2 ignored), 18 engine, 50 http (up from 48), 5 security, 1 doctest; ignored tests are the documented pre-existing ignores |
| `cargo build --workspace --release` | **Passed** | Exit 0 |
| `cargo deny check` | **Passed** | `advisories ok, bans ok, licenses ok, sources ok` (duplicate-crate warnings unchanged) |
| `cargo audit` | **Failed (triaged, unchanged)** — 2 vulnerabilities, 1 allowed warning | Pre-existing `libsqlite3-sys`/`rsa` advisories and `chrono` unmaintained warning documented in `TESTING_STRATEGY.md` §5.4.1; no new advisory from this scope |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 15 files, 149 tests; JS 207.6 KiB / 210, CSS 9.7 KiB / 20, entry 166.0 KiB / 180 | No frontend source changed; gate re-run against the final tree |
| `git diff --check` and secret/mojibake scan | **Passed** | No whitespace errors, no secrets in diff, changed UTF-8 docs and test source decode cleanly |
| Race across separate server processes or physical browsers | **Not tested** | Tests drive the real HTTP router and real PostgreSQL over loopback in one process; they prove the database serialisation, not a multi-process deployment |
| Two operators ending one session at once | **Not tested** (at §27; closed post-1.0.0 by D-074 and verified in §30) | Was an open race during §27 |
| Elevated service/MSI and native PostgreSQL paths | **Blocked** | Unprivileged shell, WiX unavailable, no native PostgreSQL binaries; unchanged from earlier stages |

### Known limitations

- The race tests rely on the PostgreSQL test role being able to read `pg_stat_activity` rows for the
  other backends and on the expected SQL text appearing in the blocked statement. If the observation
  role cannot inspect other sessions, the helper must move to `pg_locks`.
- The concurrency guarantee itself is unchanged: asset assignment serialises on `SELECT … FOR UPDATE`,
  and session start is decided by the partial unique index `customer_sessions_active_pc_key` plus
  `ON CONFLICT DO NOTHING`. The tests add evidence, not new locking.
- Two operators ending one session at once and the live-channel socket/ticket caps under load remained
  untested in §27; both were subsequently verified in §30 (D-074) and §29 (D-073).
- No new dependency was added; `Cargo.lock` is unchanged. The three pre-existing ignored tests and the
  triaged `cargo audit` advisories are unchanged by this scope.

---

## 28. Post-1.0.0 live delivery: `fleet.changed` on a subscribed socket (2026-12-16)

*Not a new stage: closes the §19 "`fleet.changed` delivery on a subscribed socket" item. A real ticketed
WebSocket integration test now drives every announcement scope through the product HTTP API and asserts
the exact frame on the subscribed socket. No production code, schema, protocol, route permission,
configuration knob or dependency changed; only the integration suite and documentation changed.
Decision record: D-072.*

### What changed

- **Round-trip socket test.** `crates/krida-server/tests/http.rs` gains
  `fleet_changes_reach_a_subscribed_dashboard_socket`. It enrols two PCs, opens a ticketed WebSocket
  against the real router on an ephemeral loopback port, consumes the `hello` frame, then asserts the
  exact next frame for each successful mutation:
  - `POST /api/v1/inventory` and `POST /api/v1/inventory/{id}/assign` → `fleet.changed` with scope
    `assets`;
  - `POST /api/v1/sessions` → scope `sessions`;
  - `PATCH /api/v1/settings/policy` → scope `settings`;
  - `POST /api/v1/pcs/{id}/revoke` → scope `pcs`.
- **Refused mutation publishes nothing.** A duplicate-serial `POST /api/v1/inventory` returns
  `409 serial_taken`; its response is awaited before the session start, so any frame it wrongly emitted
  would arrive ahead of `sessions` and fail the assertion. No sleep or timeout-based absence check is
  used. The test uses a separate PC for the session so an assigned asset without an agent report does
  not raise a desk-equipment alert ahead of the fleet frame.
- **Docs.** `DECISIONS.md` (D-072), `TESTING_STRATEGY.md` (§6.6), `SECURITY.md` (Stage 08 row for fleet
  change delivery), and this status document (§10.3, §18 limitation 32, §19, §20, §28). The §19 row was
  removed.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| Targeted live delivery test | **Passed** — 1 passed per run, three consecutive runs | `cargo test -p krida-server --features integration --test http fleet_changes_reach_a_subscribed_dashboard_socket` with `KRIDA_TEST_DATABASE_URL`; about 1.7 s per run |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 410 passed, 0 failed, 3 ignored | 119 agent (1 ignored), 124 core, 92 server unit (2 ignored), 18 engine, 51 http (up from 50), 5 security, 1 doctest; ignored tests are the documented pre-existing ignores |
| `cargo build --workspace --release` | **Passed** | Exit 0 |
| `cargo deny check` | **Passed** | `advisories ok, bans ok, licenses ok, sources ok` (duplicate-crate warnings unchanged) |
| `cargo audit` | **Failed (triaged, unchanged)** — 2 vulnerabilities, 1 allowed warning | Pre-existing `libsqlite3-sys`/`rsa` advisories and `chrono` unmaintained warning documented in `TESTING_STRATEGY.md` §5.4.1; no new advisory from this scope |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 15 files, 149 tests; JS 207.6 KiB / 210, CSS 9.7 KiB / 20, entry 166.0 KiB / 180 | No frontend source changed; gate re-run against the final tree |
| `git diff --check` and secret/mojibake scan | **Passed** | No whitespace errors, no secrets in diff, changed UTF-8 docs and test source decode cleanly |
| Second live browser tab receiving `fleet.changed` | **Not tested** | The server-side socket round trip is covered; React Query cache invalidation on receipt rests on `web/src/lib/api/live.test.ts` and code review |
| Live channel caps under load (64 sockets, 1 024 tickets) | **Not tested** (at §28; closed post-1.0.0 by D-073 and verified in §29) | Was an open §19 item during §28 |
| Elevated service/MSI and native PostgreSQL paths | **Blocked** | Unprivileged shell, WiX unavailable, no native PostgreSQL binaries; unchanged from earlier stages |

### Known limitations

- The test observes the server socket, not a second browser window; it proves the frame is published
  with the right scope and delivered to a subscriber, not that a React screen visibly updates.
- Only one publisher per scope is driven (asset register and assign, session start, policy change, PC
  revoke); the remaining routes call the same `announce_fleet` helper with the same static scope.
- Live-channel socket and ticket caps under load remained untested in §28 and stayed in §19; both are
  now verified at their bounds in §29 (D-073).
- No new dependency was added; `Cargo.lock` is unchanged. The three pre-existing ignored tests and the
  triaged `cargo audit` advisories are unchanged by this scope.

---

## 29. Post-1.0.0 live-channel capacity: 1 024-ticket and 64-socket bounds (2026-12-16)

*Not a new stage: closes the §19 "Live channel caps under load (64 sockets, 1 024 tickets)" item. Two
integration tests drive both configured bounds through the real HTTP router and WebSocket upgrade, and
an over-cap ticket request now returns a typed `503 live_ticket_capacity` instead of a generic `500`.
No schema, protocol frame, route permission, configuration knob or dependency changed; the only HTTP
contract change is that over-cap ticket issuance now answers `503 live_ticket_capacity` instead of a
generic `500`. Decision record: D-073.*

### What changed

- **Typed capacity refusal.** `crates/krida-server/src/live.rs` gains `TicketError { Capacity,
  Poisoned, Entropy }`; `issue_ticket` returns `TicketError::Capacity` when 1 024 tickets are still
  live. `crates/krida-server/src/error.rs` adds `ApiError::ServiceUnavailable`, rendered as HTTP `503`
  with a stable code and safe message; `routes/live.rs` maps `TicketError::Capacity` to
  `503 live_ticket_capacity` and leaves lock/entropy failures as `500 internal_error`. The socket cap
  refusal remains `503 live_at_capacity`.
- **Ticket-cap test.** `the_live_ticket_cap_is_enforced_and_released` in
  `crates/krida-server/tests/http.rs` seeds 1 023 tickets inside one TTL window, races four concurrent
  `POST /api/v1/auth/ws-ticket` requests for the first 1 024th slot (one `200`, three
  `503 live_ticket_capacity`), confirms a further request is `503`, redeems the admitted ticket on a
  real socket and consumes `hello`, confirms replaying it while saturated returns `401`, confirms a
  redemption frees one slot and the next issuance succeeds, then refills the slot and confirms the cap
  applies again. Closing the socket is observed returning `connection_count()` to zero.
- **Socket-cap test.** `the_live_socket_cap_is_enforced_and_released` opens 64 real ticketed sockets,
  consumes each `hello`, asserts the count is 64, attempts four concurrent extra handshakes and checks
  each returns `503 live_at_capacity` without changing the count, publishes a policy change and
  asserts all 64 sockets receive the exact `fleet.changed` / `settings` frame, closes one socket and
  observes its permit released and a replacement admitted on a fresh ticket, then closes all and
  observes the count return to zero.
- **Docs.** `DECISIONS.md` (D-073), `TESTING_STRATEGY.md` (§5.12 limitation and new §6.7),
  `SECURITY.md` (Stage 07/08 socket-cap rows), `ARCHITECTURE.md` (socket contract refusal codes),
  `PERFORMANCE.md` (§7 limitation), and this status document (§9.2 256-bit correction, §9.4, §9.7,
  §13.7, §14.7, §18 limitation 27, §19, §20, §28 closure note, §29). The §19 row was removed.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| Targeted live-cap tests | **Passed** — 2 passed per run, three consecutive runs | `cargo test -p krida-server --features integration --test http the_live_` with `KRIDA_TEST_DATABASE_URL`; about 1.9–2.1 s per run |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 413 passed, 0 failed, 3 ignored | 119 agent (1 ignored), 124 core, 93 server unit (up from 92; 2 ignored), 18 engine, 53 http (up from 51), 5 security, 1 doctest; ignored tests are the documented pre-existing ignores |
| `cargo build --workspace --release` | **Passed** | Exit 0 |
| `cargo deny check` | **Passed** | `advisories ok, bans ok, licenses ok, sources ok` (duplicate-crate warnings unchanged) |
| `cargo audit` | **Failed (triaged, unchanged)** — 2 vulnerabilities, 1 allowed warning | Pre-existing `libsqlite3-sys`/`rsa` advisories and `chrono` unmaintained warning documented in `TESTING_STRATEGY.md` §5.4.1; no new advisory from this scope |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 15 files, 149 tests; JS 207.6 KiB / 210, CSS 9.7 KiB / 20, entry 166.0 KiB / 180 | No frontend source changed; gate re-run against the final tree |
| `git diff --check` and secret/mojibake scan | **Passed** | No whitespace errors, no secrets in diff, changed UTF-8 docs and source decode cleanly |
| 64 sockets or 1 024 tickets combined with simulated-agent load | **Not tested** | The tests drive the bounds over loopback without concurrent agent ingestion; §19 still tracks dashboard/live-channel latency under fleet load |
| Browser rendering of the ticket or socket capacity refusal | **Not tested** | Server-side status and JSON codes are asserted; no browser run forced a full channel |
| Elevated service/MSI and native PostgreSQL paths | **Blocked** | Unprivileged shell, WiX unavailable, no native PostgreSQL binaries; unchanged from earlier stages |

### Known limitations

- The tests run on the debug build over loopback against server-side sockets, not a browser; they prove
  the server bounds, refusal codes, delivery to all 64 sockets and release, not end-to-end UI handling.
- 1 023 tickets are seeded directly through `LiveHub::issue_ticket` rather than 1 024 HTTP calls so the
  set stays inside one 30-second TTL window; the last-slot issuance race, refusal, ticket redemption
  and subsequent issuance all traverse the real HTTP route and socket upgrade.
- An over-cap handshake consumes its single-use ticket before the connection permit check; the client
  must request a fresh ticket after `live_at_capacity`.
- Sustained churn beyond one close-and-replace cycle, and latency at a full channel, were not measured.
- Internal API change: `LiveHub::issue_ticket` now returns `Result<(String, u64), TicketError>` instead
  of `anyhow::Result`, and `ApiError` has a `ServiceUnavailable` variant; no new dependency was added
  and `Cargo.lock` is unchanged.
- The three pre-existing ignored tests and the triaged `cargo audit` advisories are unchanged by this
  scope.

---

## 30. Post-1.0.0 concurrency verification: two operators ending one session (2026-12-16)

*Not a new stage: closes the remaining concurrency gap noted in D-071 by driving two operators ending
the same customer session at once through the real HTTP router and PostgreSQL. No production code,
schema, protocol, permission, configuration knob or dependency changed; only the integration suite and
documentation changed. Decision record: D-074.*

### What changed

- **Session-end race test.** `concurrent_session_ends_leave_one_winner_and_one_audit_entry` in
  `crates/krida-server/tests/http.rs` enrols one PC, registers and attaches one keyboard, signs in two
  technicians, and starts a session for the PC. It holds the session row with
  `SELECT id FROM customer_sessions WHERE id = $1 FOR UPDATE` in a blocker transaction, spawns two
  `POST /api/v1/sessions/{id}/end` requests with different valid reasons and notes, waits for both
  blocked `UPDATE customer_sessions` backends in `pg_stat_activity`, and releases the row.
- **Exactly one winner.** One request returns `200` and the other `409` with `code = "session_ended"`.
  The response, stored row (`end_reason`, `end_note`, `ended_by`), and single `session.end` audit row
  must carry the winner's reason, note and operator; `session_equipment` holds one `verified` snapshot;
  and the active-session list reports total `0`.
- **Docs.** `DECISIONS.md` (D-071 closure note and new D-074), `TESTING_STRATEGY.md` (§6.5),
  `SECURITY.md` (Stage 10 concurrency row), and this status document (§12.5, §12.8, §19, §20, §27
  closure note, §30).

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| Targeted session-end race test | **Passed** — 1 passed per run, five consecutive runs | `cargo test -p krida-server --features integration --test http concurrent_session_ends_leave_one_winner_and_one_audit_entry` with `KRIDA_TEST_DATABASE_URL`; about 3.1–3.2 s per run |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 414 passed, 0 failed, 3 ignored | 119 agent (1 ignored), 124 core, 93 server unit (2 ignored), 18 engine, 54 http (up from 53), 5 security, 1 doctest; ignored tests are the documented pre-existing ignores |
| `cargo build --workspace --release` | **Passed** | Exit 0 |
| `cargo deny check` | **Passed** | `advisories ok, bans ok, licenses ok, sources ok` (duplicate-crate warnings unchanged) |
| `cargo audit` | **Failed (triaged, unchanged)** — 2 vulnerabilities, 1 allowed warning | Pre-existing `libsqlite3-sys`/`rsa` advisories and `chrono` unmaintained warning documented in `TESTING_STRATEGY.md` §5.4.1; no new advisory from this scope |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 15 files, 149 tests; JS 207.6 KiB / 210, CSS 9.7 KiB / 20, entry 166.0 KiB / 180 | No frontend source changed; gate re-run against the final tree |
| `git diff --check` and secret/mojibake scan | **Passed** | No whitespace errors, no secrets in diff, changed UTF-8 docs and test source decode cleanly |
| Race across separate server processes or physical browsers | **Not tested** | The test drives the real HTTP router and real PostgreSQL over loopback in one process; it proves the conditional update and audit serialisation, not a multi-process deployment |
| Elevated service/MSI and native PostgreSQL paths | **Blocked** | Unprivileged shell, WiX unavailable, no native PostgreSQL binaries; unchanged from earlier stages |

### Known limitations

- The test runs on the debug build over loopback against the in-process router, not through two real
  browser sessions or multiple server processes.
- It relies on the PostgreSQL test role being able to read `pg_stat_activity` for the other backends and
  on the blocked SQL text `UPDATE customer_sessions`; a role that cannot inspect other sessions would
  need the observation query moved to `pg_locks`.
- The conditional `UPDATE ... WHERE ended_at IS NULL` in `store::end_customer_session` and the
  post-commit audit remain unchanged; the test verifies that the loser neither overwrites the winning
  row nor adds a desk snapshot or audit row.
- No new dependency was added; `Cargo.lock` is unchanged. The three pre-existing ignored tests and the
  triaged `cargo audit` advisories are unchanged by this scope.

---

## 31. Post-1.0.0 recovery verification: dropped TCP and live-ticket reconnect (2026-12-16)

*Not a new stage: closes the §19 "Dropped TCP while the server stays healthy; socket reconnect during
ticket redemption" item at the protocol boundary and fixes the stale-ticket race it exposed in the
dashboard client. No server schema, protocol frame, route permission, configuration knob or production
server code changed; the only production change is the `LiveClient` generation guard. Decision record:
D-075.*

### What changed

- **Dashboard client generation guard.** `web/src/lib/ws/client.ts` adds a start/stop generation to
  `LiveClient`. Every continuation after a ticket request or socket creation, every socket callback and
  every retry timer checks that it still belongs to the current cycle, so a ticket fetched before
  `stop()`/`start()` can neither open a second socket nor report an error or schedule a retry.
- **Dashboard client tests.** `web/src/lib/ws/client.test.ts` covers a handshake dropping before open
  and fetching a fresh ticket, a stale ticket promise resolving after stop/restart without opening a
  second socket, and a stale ticket promise rejecting after stop/restart without a transport error or
  retry.
- **Agent transport dropped-TCP test.** `crates/krida-agent/tests/dropped_tcp.rs` drives the real
  blocking `reqwest` transport and `Link` scheduler against a loopback listener that reads the complete
  event request, stays healthy and closes before any response. It asserts a retryable failure, both
  events retained, no retry inside the backoff window, one later delivery of both events, empty outbox,
  and the expected failure and batch counters. `rcgen` is added only as an agent dev-dependency; it was
  already locked for `krida-server`, so no new crate version was introduced.
- **Server live-socket and ticket tests.** `crates/krida-server/tests/http.rs` gains
  `a_dropped_live_tcp_connection_frees_its_permit_and_a_fresh_ticket_reconnects` (drop a live socket's
  TCP stream without a close frame, assert permit count returns to zero and `/healthz` stays `200`,
  old-ticket replay is `401`, and a fresh ticket receives `hello` and a later `fleet.changed`) and
  `concurrent_redemptions_of_one_live_ticket_admit_exactly_one_socket` (four concurrent handshakes on
  one ticket yield one socket and three `401` refusals).
- **Docs.** `DECISIONS.md` (D-075), `TESTING_STRATEGY.md` (§6.8 and §5 caveat), `SECURITY.md` (Stage 07
  dropped-socket row), `PERFORMANCE.md` (§4 caveat, §7 limitation), and this status document (§9.4,
  §14.7, §18 limitation 39, §19, §20, §31). The §19 item was removed.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| Targeted agent dropped-TCP test | **Passed** — 1 passed per run, three consecutive runs | `cargo test -p krida-agent --test dropped_tcp`; about 0.2 s per run |
| Targeted server live-socket tests | **Passed** — 1 passed per run each, three consecutive runs | `cargo test -p krida-server --features integration --test http concurrent_redemptions_of_one_live_ticket_admit_exactly_one_socket` and `... a_dropped_live_tcp_connection_frees_its_permit_and_a_fresh_ticket_reconnects` with `KRIDA_TEST_DATABASE_URL`; about 1.5 s and 1.5–1.9 s per run |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 417 passed, 0 failed, 3 ignored | 119 agent unit (1 ignored) plus 1 dropped-TCP integration, 124 core, 93 server unit (2 ignored), 18 engine, 56 http (up from 54), 5 security, 1 doctest; ignored tests are the documented pre-existing ignores |
| `cargo build --workspace --release` | **Passed** | Exit 0 |
| `cargo deny check` | **Passed** | `advisories ok, bans ok, licenses ok, sources ok` (duplicate-crate warnings unchanged) |
| `cargo audit` | **Failed (triaged, unchanged)** — 2 vulnerabilities, 1 allowed warning | Pre-existing `libsqlite3-sys`/`rsa` advisories and `chrono` unmaintained warning documented in `TESTING_STRATEGY.md` §5.4.1; no new advisory from this scope |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 15 files, 152 tests; JS 207.6 KiB / 210, CSS 9.7 KiB / 20, entry 166.0 KiB / 180 | `LiveClient` tests added; gate run against the final tree |
| `git diff --check` and secret/mojibake scan | **Passed** | No whitespace errors, no secrets in diff, changed UTF-8 docs and source decode cleanly |
| Release-binary fleet dropped-TCP drill with database row deltas | **Not tested** | Agent test uses a loopback plain-HTTP listener and the real transport/scheduler; server tests use the debug build and in-process router; still listed in §19 and `PERFORMANCE.md` §7 |
| Browser reconnect during a real ticket redemption | **Not tested** | `LiveClient` is covered with a fake socket and deferred ticket promise; no browser run forced the race |
| Elevated service/MSI and native PostgreSQL paths | **Blocked** | Unprivileged shell, WiX unavailable, no native PostgreSQL binaries; unchanged from earlier stages |

### Known limitations

- The agent test proves the real transport and scheduler over a loopback plain-HTTP connection, not TLS
  and not the release KRIDA server.
- The server tests run on the debug build over loopback against the in-process router, not a release
  server with a multi-agent fleet and database row-count deltas.
- The dashboard client test uses a fake socket and deferred ticket promise; it proves the generation
  guard, not rendering in a browser.
- `rcgen` is now an agent dev-dependency only; no new locked crate version was added, and the
  pre-existing ignored tests and triaged `cargo audit` advisories are unchanged by this scope.

---

## 32. Post-1.0.0 export verification: 20 000-row cap and truncation marker (2026-12-16)

*Not a new stage: closes the §19 "Export truncation beyond the disclosed cap" item. Both exports now
query one row beyond the cap and append a visible final marker row when the result is shortened, and
both endpoints are exercised at 20 001 matching rows through the real HTTP router and PostgreSQL. No
schema, route permission, filter or dependency changed. Decision record: D-076.*

### What changed

- **Server export marker.** `crates/krida-server/src/routes/events.rs` and
  `crates/krida-server/src/routes/history.rs` request `MAX_EXPORT_ROWS + 1` rows from their existing
  bounded queries, keep at most 20 000, and append a CSV row whose first cell is `# TRUNCATED` and whose
  second cell states the cap and asks the operator to narrow the filter. The marker has the same column
  count as the export header (six for events, seven for audit) and goes through the existing CSV
  escaping guard. `events.export` and `audit.export` audit metadata now carry `rows` (the rows written)
  and `truncated`.
- **Dashboard warning.** `web/src/routes/EventsPage.tsx` and `web/src/routes/AuditPage.tsx` now say that
  a shortened file ends with a `TRUNCATED` row.
- **Real-database cap test.** `an_export_past_the_cap_stops_at_the_limit_and_marks_the_file_truncated`
  in `crates/krida-server/tests/http.rs` seeds 20 001 matching events and 20 001 matching audit entries,
  then asserts each export has the unchanged header, exactly 20 000 data rows, a final six/seven-column
  `# TRUNCATED` row, and the audit metadata `rows = 20000`, `truncated = true`. A unit test checks the
  marker shape for both column counts; the existing small-export test confirms complete files have no
  marker.
- **Docs.** `DECISIONS.md` (D-049 closure note and new D-076), `TESTING_STRATEGY.md` (§6.9),
  `SECURITY.md` (Stage 09 export row), and this status document (§11.5, §11.7, §19, §20, §32). The §19
  row was removed.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| Targeted export-cap test | **Passed** — 1 passed per run, three consecutive runs | `cargo test -p krida-server --features integration --test http an_export_past_the_cap_stops_at_the_limit_and_marks_the_file_truncated` with `KRIDA_TEST_DATABASE_URL`; 3.56–3.62 s test time per run |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 419 passed, 0 failed, 3 ignored | 119 agent unit (1 ignored) plus 1 dropped-TCP integration, 124 core, 94 server unit (up from 93; 2 ignored), 18 engine, 57 http (up from 56), 5 security, 1 doctest; ignored tests are the documented pre-existing ignores |
| `cargo build --workspace --release` | **Passed** | Exit 0 |
| `cargo deny check` | **Passed** | `advisories ok, bans ok, licenses ok, sources ok` |
| `cargo audit` | **Failed (triaged, unchanged)** — 2 vulnerabilities, 1 allowed warning | Pre-existing `libsqlite3-sys`/`rsa` advisories and `chrono` unmaintained warning; no new advisory from this scope |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 15 files, 152 tests; JS 207.7 KiB / 210, CSS 9.7 KiB / 20, entry 166.0 KiB / 180 | Copy change only; gate run against the final tree |
| `git diff --check` and secret/mojibake scan | **Passed** | No whitespace errors, no secrets in diff, changed UTF-8 docs and source decode cleanly |
| Latency of a 20 000-row export under concurrent load | **Not tested** | The test proves correctness and the marker at the cap; the only export timing remains the earlier debug 2 000-row 231 ms measurement |
| Browser download of a truncated CSV | **Not tested** | Server-side body and headers are asserted; no browser run downloaded a capped file |
| Elevated service/MSI and native PostgreSQL paths | **Blocked** | Unprivileged shell, WiX unavailable, no native PostgreSQL binaries; unchanged from earlier stages |

### Known limitations

- The cap query now reads at most one row beyond the old 20 000-row bound (20 001 rows); no latency
  claim accompanies the change.
- A machine parser of an export must treat a row whose first cell is `# TRUNCATED` as the marker when
  the file was shortened; the marker row deliberately has the same column count as the header so a
  spreadsheet displays it clearly.
- The cap test runs on the debug build over loopback with synthetic rows and does not measure export
  latency under load.
- No new dependency, migration or protocol frame was added; `Cargo.lock` is unchanged and the
  pre-existing ignored tests and triaged `cargo audit` advisories are unchanged by this scope.

---

## 33. Post-1.0.0 session-scoped alert severity (2026-12-16)

*Not a new stage: closes the §19 "Session-scoped alert severity" item and the Stage 06 functional
criteria blocked for want of a session domain. Rules now carry separate outside-session and in-session
severities; alert creation chooses from the PC's live session and records the session on the alert.
Schema migration 0009, the rule API and the settings UI changed. Decision record: D-077.*

### What changed

- **Schema and migration.** `crates/krida-server/migrations/0009_session_alert_severity.sql` adds
  `alert_rules.session_severity`, updates untouched seeded rows (`updated_by IS NULL` and unchanged
  from the old seed value) to the new built-in defaults, copies the existing severity for every other
  row, makes the column `NOT NULL` and adds a `CHECK` constraint. Operator-calibrated rules keep their
  value in both contexts until each is changed separately.
- **Core defaults.** `krida-core/src/alert.rs` lowers `peripheral_removed` and `repeated_removals` to
  `warning` outside a session and adds `AlertKind::default_session_severity`: the five theft/offline
  kinds above are `critical` during a session, while `session_interrupted`, `session_disconnected`,
  `session_equipment_missing` and `tamper_suspected` keep their existing values in both contexts.
- **Engine and session layer.** `alerts::raise` reads the PC's live session after the cooldown check,
  selects `AlertRuleRecord::severity_for(in_session)`, stores `alerts.session_id`, and audits both the
  chosen severity and the session id. `sessions::raise_shortfall` and `sessions::reconcile_policy` use
  the in-session severity and their existing session link. Existing alerts are never re-severitied.
- **Rule API and dashboard.** `GET /api/v1/alert-rules` returns `session_severity` and
  `default_session_severity`; `PATCH /api/v1/alert-rules/{kind}` accepts and validates
  `session_severity` alone or with the other fields and audits it. The settings table shows both
  severities, `RuleDialog` edits both and the Zod/client contract requires the new fields.
- **Tests.** Core default tests; `tests/migrations.rs` migration-backfill test over a legacy-shaped
  table in an isolated schema; `severity_follows_whether_a_customer_session_is_live_and_links_the_alert`
  in `tests/engine.rs` detaching mice on a rented and an idle PC under the seeded rule; the HTTP rule
  test extended for both fields/defaults/audit; `session_alerts_use_the_in_session_severity` in
  `tests/http.rs`; schema/client tests and `RuleDialog.test.tsx`.
- **Docs.** `DECISIONS.md` (D-077), `ARCHITECTURE.md` (§3.3 and endpoint table), `SECURITY.md`
  (Stage 06 policy rows), `TESTING_STRATEGY.md` (§6.10), `PROJECT_ROADMAP.md` (Stage 06 functional
  criteria), `README.md` and this status document (§2, §8.7, §18, §19, §20, §33). The §19 row was
  removed.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| Core default tests | **Passed** | `cargo test -p krida-core alert`; 7 tests passed |
| Targeted migration test | **Passed** | `cargo test -p krida-server --features integration --test migrations` with `KRIDA_TEST_DATABASE_URL`; 0.20 s |
| Targeted engine context test | **Passed** | `cargo test -p krida-server --features integration --test engine severity_follows` with `KRIDA_TEST_DATABASE_URL`; 0.87 s |
| Targeted HTTP session-alert test | **Passed** | `cargo test -p krida-server --features integration --test http session_alerts_use` with `KRIDA_TEST_DATABASE_URL` in the workspace run below; the rule test also passed there |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 423 passed, 0 failed, 3 ignored | 119 agent unit (1 ignored) plus 1 dropped-TCP integration, 125 core (up from 124), 94 server unit (2 ignored), 19 engine (up from 18), 58 http (up from 57), 1 migration, 5 security, 1 doctest; ignored tests are the documented pre-existing ignores |
| `cargo build --workspace --release` | **Passed** | Exit 0, 1 m 26 s |
| `cargo deny check` | **Passed** | `advisories ok, bans ok, licenses ok, sources ok` (duplicate-crate warnings unchanged) |
| `cargo audit` | **Failed (triaged, unchanged)** — 2 vulnerabilities, 1 allowed warning | Pre-existing `libsqlite3-sys`/`rsa` advisories and `chrono` unmaintained warning documented in `TESTING_STRATEGY.md` §5.4.1; no new advisory from this scope |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 16 files, 155 tests; JS 207.8 KiB / 210, CSS 9.7 KiB / 20, entry 166.0 KiB / 180 | Schema/client/dialog tests added; gate run against the final tree |
| `git diff --check` and secret/mojibake scan | **Passed** | No whitespace errors; all changed UTF-8 files decoded cleanly with no replacement character or mojibake sequence |
| Migration applied to a full populated production-sized database | **Not tested** | 0009 is applied on every fresh integration schema and tested against a legacy-shaped `alert_rules` table; no pre-existing venue dump exists on this host |
| Browser-level check of the widened settings table and dialog | **Not tested** | Contract and `RuleDialog` tests run in jsdom with a mocked API client; no browser run was driven for this scope |
| Physical session/removal timing race at the boundary | **Not tested** | The engine test uses a real PostgreSQL sweep; a session starting or ending between the condition observation and insert was not driven |
| Elevated service/MSI and native PostgreSQL paths | **Blocked** | Unprivileged shell, WiX unavailable, no native PostgreSQL binaries; unchanged from earlier stages |

### Known limitations

- An untouched venue upgrading through 0009 adopts the new lower outside-session default for
  `peripheral_removed` and `repeated_removals`; an operator relying on the old always-critical default
  must set `severity` to `critical` explicitly. Operator-calibrated rules keep their existing value in
  both contexts until each is changed.
- The context is chosen when an alert is created from the session row at that moment; existing open
  alerts are not re-severitied when a session starts or ends, and a session boundary race was not
  driven.
- The session lookup adds one query to alert creation after cooldown suppression; no latency
  measurement was made for this scope.
- The migration test applies 0009 to a minimal legacy-shaped table in an isolated schema rather than a
  populated production dump; existing-venue upgrade behaviour is therefore verified at the SQL
  transformation level only.
- The UI tests run in jsdom against a mocked API and do not replace a browser/assistive-technology pass
  of the widened settings table.
- No new dependency or protocol frame was added; `Cargo.lock` is unchanged and the pre-existing ignored
  tests and triaged `cargo audit` advisories are unchanged by this scope.

---

## 34. Post-1.0.0 cross-signed venue CA rollover (2026-12-16)

*Not a new stage: closes the §19 "Automated venue CA rollover" item. `rotate-ca` opens a cross-signed
overlap so agents pinned to the old root and agents given the new root both validate the server;
`retire-ca` validates the rollover state and ends old-root trust. No database migration, HTTP route or
dashboard change. Decision record: D-078.*

### What changed

- **PKI commands (`crates/krida-server/src/pki.rs`, `main.rs`).** `rotate_ca`/`rotate-ca` generates a
  new CA with a distinct random subject (`KRIDA Venue CA <16-hex suffix>`), cross-signs the new CA
  certificate with the old CA into `venue-ca-cross.pem`, replaces `venue-ca.pem` and `venue-ca.key`
  with the new root and key, issues a new leaf under the new CA and writes `server.pem` as the leaf
  followed by the cross-signed CA. It prints old and new CA fingerprints and refuses to run while a
  rollover exists or when the CA key does not match its certificate. `retire_ca`/`retire-ca` validates
  the current root, the cross-signed certificate and the server leaf/chain, rewrites `server.pem`
  leaf-only and removes `venue-ca-cross.pem`; an already-leaf-only chain is accepted so a partial
  retirement can be re-run. `rotate_server` preserves the cross-signed CA in `server.pem` during an
  overlap.
- **Safe replacement.** Every replaced file is staged in the same directory via
  `write_private`/`write_public`, existing targets are renamed to per-target backups, staged files
  are renamed into place, failures roll back the backups and temporary files, and backups are deleted
  only after every target is installed. Rewritten private keys keep the ACL-tightened-before-write
  discipline and still require the `LocalService` read grant or `install-server.ps1`.
- **Dependencies.** `x509-parser` with certificate verification became a direct server dependency for
  rollover structural checks; `reqwest` with rustls blocking support became a server test dependency for
  pinned-root loopback handshakes. `Cargo.lock` is updated.
- **Tests.** `pki::tests` now has 17 unit tests, including real `axum_server`/rustls loopback handshakes
  using `reqwest` clients pinned to one root. They prove old-root and new-root validation during the
  overlap, unrelated-root rejection, leaf renewal during the overlap, retirement ending old-root trust,
  leaf-only recovery, refusal of a second rotation, CA-key mismatch refusal, malformed/mismatched
  rollover state refusal, unknown-intermediate chain refusal, missing-state refusal and staging-failure
  cleanup.
- **Docs.** `DECISIONS.md` (D-078), `ARCHITECTURE.md` (§5.3), `SECURITY.md` (§6.2, §12.1),
  `DEPLOYMENT.md` (§6 runbook, PKI table, custody/backup), `ADMINISTRATION.md` (§8.3 PKI and rollover
  runbook), `TESTING_STRATEGY.md` (§6.11), `TROUBLESHOOTING.md` (§2, §11), `INSTALLATION.md`,
  `DEVELOPMENT.md`, `SUPPORT.md`, `VERSIONING.md`, `README.md` and this status document (§2, §18, §19,
  §20, §34). The §19 row was removed.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0 after fixing one `needless_borrows_for_generic_args` warning in `pki.rs` |
| `pki::tests` targeted run | **Passed** — 17 passed | `cargo test -p krida-server --lib pki::tests` |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 433 passed, 0 failed, 3 ignored | 119 agent unit (1 ignored) plus 1 dropped-TCP integration, 125 core, 104 server unit (2 ignored; up from 94), 19 engine, 58 HTTP, 1 migration, 5 security, 1 doctest; ignored tests are the documented pre-existing ignores |
| `cargo build --workspace --release` | **Passed** | Exit 0, 1 m 18 s |
| `cargo deny check` | **Passed** | `advisories ok, bans ok, licenses ok, sources ok` (duplicate-crate warnings unchanged) |
| `cargo audit` | **Failed (triaged, unchanged)** — 2 vulnerabilities, 1 allowed warning | Pre-existing `libsqlite3-sys`/`rsa` advisories and `chrono` unmaintained warning documented in `TESTING_STRATEGY.md` §5.4.1; no new advisory from the added dependencies |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 16 files, 155 tests | No web source changed; gate run against the final tree |
| CLI smoke (`init` → `rotate-ca` → second `rotate-ca` refused → `retire-ca` → second `retire-ca` refused) | **Passed** | Debug binary in a temporary directory; files after rotate included `venue-ca-cross.pem`, after retire removed it; refusals exited non-zero as expected |
| `git diff --check` and secret/mojibake scan | **Passed** | No whitespace errors; all changed UTF-8 files decoded cleanly with no replacement character or mojibake sequence |
| Performance measurement | **Not applicable** | Startup/administrative PKI command; no request hot path changed and no performance budget applies |
| Installed-service `rotate-ca`/`retire-ca` flow and `LocalService` ACL regrant | **Blocked** | Unprivileged shell cannot reinstall/restart `KRIDAServer`; the same elevated path is already recorded as blocked in §18.48 and §18.57 |
| Real multi-machine venue LAN, browser trust-store distribution and physical agent restart after retirement | **Not tested** | Loopback TLS handshakes prove the chain protocol; no second machine, real agent deployment or browser trust-store update was driven in this session |
| Elevated service/MSI and native PostgreSQL paths | **Blocked** | Unprivileged shell, WiX unavailable, no native PostgreSQL binaries; unchanged from earlier stages |

### Known limitations

- The rollover is operator-driven: there is no automatic fleet distribution of the new `venue-ca.pem`,
  no overlap deadline and no inventory of which agents still pin the old root. Operators must back up
  `pki` before rotation because `venue-ca.key` is replaced; recovery from a mistaken rotation relies on
  that backup.
- A second `rotate-ca` is refused until `retire-ca`; multiple concurrent generations and multi-level
  cross-signing are not supported. A gaming PC missed during distribution fails TLS after retirement
  until it receives the new root and restarts, without re-enrolling.
- Rewritten keys/certificates still need the `LocalService` read grant (`install-server.ps1` or manual
  ACL grant) and the server restart after retirement. That installed-service elevated path was not run
  here.
- The handshake tests run on the debug build over loopback with synthetic keys/certificates; they prove
  rustls/webpki chain validation and structural refusals, not multi-machine LAN, physical hardware or
  browser trust-store behaviour.
- `cargo audit` still reports the two pre-existing triaged advisories and the `chrono` warning; the new
  direct dependencies add no advisory, and `cargo deny check` passes.

---

## 35. Post-1.0.0 `sqlx` 0.9.1 upgrade and advisory closure (2026-12-17)

*Not a new stage: closes the §19 Medium "`sqlx` 0.8 → 0.9.1 to clear both advisories" item. The
server's data layer moves from `sqlx` 0.8.6 to 0.9.1, the lockfile advisories `libsqlite3-sys`
(RUSTSEC-2026-0459) and `rsa` (RUSTSEC-2023-0071) are cleared, and the workspace MSRV rises to 1.94.
The SQL text audited for `AssertSqlSafe` contains only static fragments; every caller value remains a
bind parameter. No database migration, HTTP route, protocol frame, dashboard change or new capability
was added. Decision record: D-079.*

### What changed

- **Workspace and server manifests (`Cargo.toml`, `crates/krida-server/Cargo.toml`).** Workspace
  `rust-version` moved from `1.88` to `1.94`, matching `sqlx` 0.9.1's declared MSRV; the pinned
  toolchain remains `1.100.1`. `sqlx` moved to `0.9.1` with `default-features = false` and the renamed
  features `runtime-tokio` + `tls-rustls-ring-webpki` plus `postgres`, `chrono`, `uuid`, `migrate`,
  `macros` and `json`. `argon2` explicitly enables `std` so `SaltString::generate` with `OsRng` does
  not rely on transitive feature unification.
- **Lockfile (`Cargo.lock`).** Regenerated for `sqlx` 0.9.1; `libsqlite3-sys` resolves to `0.40.0`
  and `rsa` is no longer present.
- **SQL safety boundary (`crates/krida-server/src/store.rs`).** sqlx 0.9 refuses an owned dynamic
  `String` where a `SqlSafeStr` is required. The 15 assembled statements (select lists, shared
  predicate and the closed-enum `ORDER BY` tail) wrap the assembled text in `sqlx::AssertSqlSafe`;
  module documentation records the audit rule that every fragment is a static string chosen by code
  and every caller value is bound separately.
- **Test schema helpers (`crates/krida-server/tests/{engine,http,migrations}.rs`).** The
  `CREATE SCHEMA` / `DROP SCHEMA` statements assembled around generated integration-test schema names
  use `sqlx::AssertSqlSafe` for the same reason; no test was weakened and no assertion changed.
- **Docs.** `DECISIONS.md` D-079 (plus post-1.0.0 notes in D-023 and D-030), `ARCHITECTURE.md`,
  `DEVELOPMENT.md` (MSRV 1.94, audit gate), `SECURITY.md` (§5.4.1 current advisory state, §12.1
  upgrade boundary, §15 accepted risks), `TESTING_STRATEGY.md` (§6 gate, §6.12 protocol),
  `VERSIONING.md`, `crates/krida-agent/src/outbox.rs` historical redb rationale and this status
  document (§1, §3, §5, §7, §18, §19, §20, §35). Historical stage records are marked superseded
  rather than rewritten.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo check --workspace --all-targets --features krida-server/integration` | **Passed** | Exit 0 after the sqlx 0.9 feature and `AssertSqlSafe` changes |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 433 passed, 0 failed, 3 ignored | 119 agent unit (1 ignored) plus 1 dropped-TCP integration, 125 core, 104 server unit (2 ignored), 19 engine, 58 HTTP, 1 migration, 5 security, 1 doctest; ignored tests are the documented pre-existing ignores |
| `cargo build --workspace --release` | **Passed** | Exit 0, release workspace built after the dependency upgrade |
| `cargo audit` | **Passed** — 0 vulnerabilities, 1 allowed warning | cargo-audit 0.23.0, 1 651 advisories loaded, 357 crate dependencies scanned; only `chrono` 0.4.45 RUSTSEC-2026-0543 (`unmaintained`, no fixed release, reviewed ignore D-059); `libsqlite3-sys` and `rsa` no longer reported |
| `cargo deny check` | **Passed** | Exit 0 — `advisories ok, bans ok, licenses ok, sources ok`; duplicate-version warnings only |
| Dependency-tree reachability | **Passed** | `cargo tree -p krida-server -i libsqlite3-sys --target all --edges all` reports nothing to print; `cargo tree -p krida-server -i rsa --target all --edges all` reports that package `rsa` does not exist; `Cargo.lock` records `libsqlite3-sys` 0.40.0 and `sqlx` 0.9.1 |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite re-run after the dependency change |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 16 files, 155 tests; JS 207.8 KiB / 210, CSS 9.7 KiB / 20, entry 166.0 KiB / 180 | No frontend source changed; gate re-run against the final tree |
| `git diff --check` and secret/mojibake scan | **Passed** | No whitespace errors; all changed UTF-8 files decode cleanly with no replacement character or mojibake sequence; no secrets in the diff |
| Performance measurement | **Not tested** | Dependency upgrade; no request hot path or query shape changed and no load/performance claim is made for this scope |
| Native PostgreSQL deployment and elevated service/MSI lifecycle | **Blocked** | Unprivileged shell, no native PostgreSQL binaries, WiX unavailable; unchanged from earlier stages |
| Real multi-machine venue LAN, physical hardware and long-duration soak | **Not tested** | Loopback Docker PostgreSQL and test scope only; unchanged from earlier stages |

### Known limitations

- The workspace MSRV is now 1.94 because of sqlx 0.9.1; the pinned toolchain is 1.100.1, but a
  contributor using an older stable gets Cargo's MSRV refusal.
- `chrono` 0.4.45 remains unmaintained under RUSTSEC-2026-0543 with no fixed release. `cargo audit`
  exits 0 with this one allowed warning and `deny.toml` keeps the reviewed ignore D-059 until a
  timestamp migration moves the domain model off `chrono`.
- `sqlx::AssertSqlSafe` is a manual assertion of an audited static-fragment rule, not a compiler
  check that future query assembly remains safe. Any future dynamic SQL must be reviewed before it
  is wrapped, and `store.rs` module docs are the reference for that rule.
- Database tests still run against PostgreSQL 16 in Docker over loopback, not a native PostgreSQL
  server. No load, fleet-duration or performance run was repeated for this dependency upgrade; the
  existing ignored measurement tests remain ignored.
- The advisory database and scan count are a snapshot of the final gate run; a later advisory
  requires a new audit.
- The ignored tests (two server unit measurement tests and one agent test) are unchanged pre-existing
  ignores, not newly introduced by this scope.

---

## 36. Post-1.0.0 `chrono` → `time` timestamp migration (2026-12-17)

*Not a new stage: dependency and representation migration with no user-visible behaviour change.
The domain timestamp crate moves from the unmaintained `chrono` 0.4.45 to `time` 0.3.55, clearing
RUSTSEC-2026-0543 and removing the D-059 advisory ignore from `deny.toml`. The UTC RFC 3339 wire
format, CSV exports, pagination cursors, database `timestamptz` columns and all existing tests are
preserved. Decision record: D-080.*

### What changed

- **Workspace and manifests (`Cargo.toml`, `crates/krida-core/Cargo.toml`,
  `crates/krida-agent/Cargo.toml`, `crates/krida-server/Cargo.toml`, `scripts/e2e/agent/Cargo.toml`).**
  `chrono` is replaced by `time` 0.3.55 with the `formatting` and `parsing` features. `sqlx`'s
  timestamp backend feature switches from `"chrono"` to `"time"`. The independent e2e agent harness
  drops its direct `chrono` dependency and uses `krida_core::timestamp`.
- **Central timestamp boundary (`crates/krida-core/src/timestamp.rs`).** New helper exposes `now()`,
  `parse()` (RFC 3339 with any explicit offset, normalised to UTC), `format()` (UTC RFC 3339),
  `filename_stamp()`, `elapsed_secs()`, `elapsed()` (both floored at zero for clock steps) and
  `rfc3339` / `option` serde adapters. `format()` reproduces the previous `chrono` serde precision:
  no fraction for whole seconds, otherwise 3, 6 or 9 fractional digits. Unit tests pin whole and
  fractional seconds, offset normalisation, invalid input rejection, filename stamps, backwards
  clocks and required/optional serde fields.
- **Domain, agent and server call sites.** All serialisable timestamp fields use the serde adapters
  and raw `json!` timestamp values call `timestamp::format`, covering list/detail responses, live
  frames, exports, CSV cells, cursors and audit metadata. Scheduler, retention, policy, cookie and
  credential lifetimes use `time::Duration`; rcgen certificate validity uses
  `date_time_ymd(now.year(), u8::from(now.month()), now.day())` and `time::Duration::days(...)`
  preserving existing certificate windows.
- **Advisory policy (`deny.toml`, lockfiles).** `advisories.ignore` is cleared (`ignore = []`) with a
  comment referencing D-080; the duplicate `BSD-2-Clause` allow-list entry was removed. Both
  `Cargo.lock` and `scripts/e2e/agent/Cargo.lock` regenerated with no `chrono` entry.
- **Docs.** `DECISIONS.md` D-080, `ARCHITECTURE.md` technology table, `SECURITY.md` §5.4.1/§12.1,
  `DEVELOPMENT.md`, `TESTING_STRATEGY.md` §6.13, `VERSIONING.md` and this status document (§1, §2,
  §5.2, §18, §19, §20, §36). No database migration, HTTP route, protocol frame, dashboard change or
  new capability was added.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo check --workspace --all-targets --features krida-server/integration` | **Passed** | Exit 0 |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 442 passed, 0 failed, 3 ignored | 119 agent unit (1 ignored) plus 1 dropped-TCP integration, 134 core, 104 server unit (2 ignored), 19 engine, 58 HTTP, 1 migration, 5 security, 1 doctest; ignored tests are the documented pre-existing ignores |
| `cargo build --workspace --release` | **Passed** | Exit 0, final tree |
| `cargo audit` | **Passed** — 0 vulnerabilities, 0 warnings | cargo-audit 0.23.0, 1 651 advisories loaded, 353 crate dependencies scanned; no `chrono` reported |
| `cargo deny check` | **Passed** | Exit 0 — `advisories ok, bans ok, licenses ok, sources ok`; duplicate-version warnings only; no advisory ignores |
| Dependency closure | **Passed** | `Cargo.lock` and `scripts/e2e/agent/Cargo.lock` contain no `chrono`; `cargo tree -i chrono --target all --edges all` reports no matching package; `cargo tree -p krida-server -i time` resolves `time` 0.3.55 |
| `scripts/e2e/agent` locked check | **Passed** | `cargo check --locked` exit 0 |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite re-run after the migration |
| Web `lint` / `typecheck` / `test` / `build` / `bundle:check` | **Passed** — 16 files, 155 tests; bundle within budget | No frontend source changed; gate re-run against the final tree |
| `git diff --check` and UTF-8/secret scan | **Passed** | No whitespace errors; changed files decode cleanly; no secrets in the diff |
| Performance measurement | **Not tested** | Wire format and query shapes unchanged; no load/performance claim is made for this scope |
| Native PostgreSQL deployment and elevated service/MSI lifecycle | **Blocked** | Unprivileged shell, no native PostgreSQL binaries, WiX unavailable; unchanged from earlier stages |
| Real multi-machine venue LAN, physical hardware and long-duration soak | **Not tested** | Loopback Docker PostgreSQL and test scope only; unchanged from earlier stages |

### Known limitations

- The UTC RFC 3339 wire format is now pinned by the hand-written `krida_core::timestamp` helper
  rather than `chrono`'s serializer; future format changes must update the helper and its tests
  together.
- `time` 0.3.55 is used through the central helper only; a later `time` advisory would require a new
  audit and, if needed, a replacement of that single module.
- Database tests still run against PostgreSQL 16 in Docker over loopback, not a native PostgreSQL
  server. No load, fleet-duration or performance run was repeated; the existing ignored measurement
  tests remain ignored.
- The advisory database and scan count are a snapshot of the final gate run; a later advisory
  requires a new audit.
- The ignored tests (two server unit measurement tests and one agent test) are unchanged pre-existing
  ignores, not newly introduced by this scope.

---

## 37. Post-1.0.0 inventory bulk entry, CSV import and export (2026-12-17)

*Not a new stage: closes the open §19 item "Inventory bulk entry, import and export". The asset register
gains a filtered CSV export, a header-only import template and an atomic UTF-8 CSV import, with
dashboard controls for each. No database migration, wire-format change to existing endpoints or
client-side authorisation control was added. Decision record: D-081.*

### What changed

- **Server export and template (`crates/krida-server/src/routes/assets.rs`).**
  `GET /api/v1/inventory/export` shares the list's validated query parser (`InventoryQuery`), ignores
  paging, asks for `MAX_EXPORT_ROWS + 1` (20 000 cap), writes a same-width `# TRUNCATED` row when cut,
  audits `assets.export` with filter metadata, rows and truncated flag, and returns
  `krida-inventory-{stamp}.csv` with `text/csv` headers. Columns are
  `label,category,serial,notes,state,pc,observation,registered_at`; every field uses
  `events::csv_row` (RFC 4180 escaping plus the leading formula guard `'` for `= + - @ \t \r`). The list
  envelope now includes `export_limit: 20000`. Export requires `view_fleet` + `export_data`.
  `GET /api/v1/inventory/import-template` returns a header-only `label,category,serial,notes,pc`
  attachment and requires `manage_devices`.
- **CSV body extractor (`crates/krida-server/src/extract.rs`).** `CsvBody` validates the
  `text/csv` content-type essence (parameters allowed) before reading, reads through the shared
  512 KiB body cap, and rejects non-UTF-8 bodies as `400 invalid_import`. Wrong or missing content
  type is `400 invalid_content_type`; an unauthorised caller is refused `403` before the extractor
  runs because access is enforced by the catalogue-wrapped authentication extractor.
- **Parser and validators (`crates/krida-server/src/inventory_csv.rs`).** Strict RFC 4180 UTF-8
  parser accepting a BOM, CRLF/LF line endings, doubled quotes, quoted commas and line breaks, and
  skipping blank rows while preserving logical row numbers. It rejects NUL bytes, stray quotes, text
  after a closing quote and wrong column counts; headers are trimmed and lowercased, duplicates/blank/
  unknown headers are named, `label` + `category` are required, and only
  `label,category,serial,notes,pc` are accepted (derived export columns are refused). Row values are
  validated by the register's `assets::check_*` functions (shared `pub(crate)` policy), placeholder
  serials are refused, and duplicate serials within one file are refused case-insensitively. Product
  limits: `MAX_IMPORT_ROWS = 1_000` (`400 too_many_rows`) and at most 20 row problems reported in the
  aggregated `400 invalid_import` message.
- **Transactional import (`crates/krida-server/src/assets.rs`, `store.rs`).**
  `POST /api/v1/inventory/import` requires `manage_devices`, resolves each non-blank `pc` cell trimmed
  and case-insensitively against all enrolled PCs (unknown or ambiguous names are row errors), and
  runs all inserts in one transaction using `store::insert_asset_tx`, `store::serial_in_use_tx` for
  live serial conflicts (checking the same shared serial index) and one `store::record_audit_tx` entry
  `assets.import` with `{imported, assigned, with_serial}`. Any row error or database error rolls the
  whole batch back; a unique-index race on `assets_serial_live_key` maps to `409 serial_taken`.
  Import only creates new assets — it never updates, retires or reassigns existing rows — and
  announces `fleet.changed` (`assets`) only after commit. `AssetSort::code` and the export's display
  helper were added for the export formatting.
- **Route catalogue (`crates/krida-server/src/routes/catalogue.rs`).** Added the three routes with
  their permissions and a unit test pinning static-path precedence over `/inventory/{id}`; the full
  catalogue now declares 49 routes. `assets.rs` registers static routes before the `/{id}` route.
- **Dashboard (`web/`).** `assetsSchema` now requires `export_limit`; new `assetImportResultSchema`
  and `AssetImportResult`; `client.ts` adds `inventoryQuery`, `inventoryExportPath` (drops
  `limit`/`offset`), `inventoryTemplatePath` and `api.importInventory(csv)` posting raw
  `text/csv; charset=utf-8` (request headers now let an explicit content type override the JSON
  default). `InventoryPage.tsx` adds an **Export CSV** link gated on `export_data`, an **Import CSV**
  button gated on `manage_devices`, and an over-cap warning when `total > export_limit`.
  `ImportDialog.tsx` reads the selected file strictly through `TextDecoder("utf-8", { fatal: true })`
  (512 KiB client cap and invalid-UTF-8 refusal), shows required/optional columns and a template link,
  posts the file unchanged, displays the server's row error in place, invalidates
  `inventory`/`pcs`/`pc`/`overview` on success and resets the file input for retry.
- **Tests.** `inventory_csv` parser/validator unit tests (quoting, BOM/CRLF, headers, NULs, row limit
  boundary, shared validators, duplicate serials, aggregated errors); `CsvBody` extractor tests;
  HTTP integration tests for filtered export/formula guard/audit/permission split, 20 001-row
  truncated export, and import validation/atomicity/audit/template/permission/retired-serial reuse;
  route precedence test; web schema/client/contract tests and a new `ImportDialog.test.tsx`.
- **Docs.** `ARCHITECTURE.md`, `SECURITY.md`, `TESTING_STRATEGY.md` §6.14, `ADMINISTRATION.md` §5.3,
  `DECISIONS.md` D-081, `README.md` and this status document (§1, §2, §10.7, §18.31, §19, §20, §37).

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 459 passed, 0 failed, 3 ignored | 119 agent unit (1 ignored) plus 1 dropped-TCP integration, 134 core, 118 server unit (2 ignored; up from 104), 19 engine, 61 HTTP (up from 58), 1 migration, 5 security, 1 doctest; ignored tests are the documented pre-existing ignores |
| `cargo build --workspace --release` | **Passed** | Exit 0, final tree |
| `cargo audit` | **Passed** — 0 vulnerabilities, 0 warnings | cargo-audit 0.23.0, 1 654 advisories loaded, 353 crate dependencies scanned |
| `cargo deny check` | **Passed** | Exit 0 — `advisories ok, bans ok, licenses ok, sources ok`; duplicate-version warnings only; no advisory ignores |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite re-run after the final tree |
| Web `typecheck` / `lint` / `test` | **Passed** — 17 files, 163 tests | New schema/client/contract tests and `ImportDialog.test.tsx` |
| Web `build` / `bundle:check` | **Passed** — JS 209.6 KiB / 210, CSS 9.9 KiB / 20, entry 166.2 KiB / 180 | Bundle within budget; 0.4 KiB JavaScript headroom remains |
| `git diff --check` and UTF-8/secret scan | **Passed** | No whitespace errors; changed docs decode cleanly; no secrets in the diff |
| 20 000-row export latency under concurrent load | **Not tested** | Cap and marker are tested on the debug build over loopback; no latency-under-load measurement was run |
| Browser-driven import/export flow | **Not tested** | Dialog and API paths are covered by jsdom and in-process HTTP tests; no real browser download/upload was exercised in this scope |
| Physical hardware, real venue LAN, AT/cross-browser | **Not tested** | Unchanged from earlier scopes |
| Elevated service/MSI and native PostgreSQL paths | **Blocked** | Unprivileged shell, WiX unavailable, no native PostgreSQL binaries; unchanged from earlier stages |

### Known limitations

- Import only adds new peripherals; there is no bulk update, bulk assign of existing stock or upsert
  mode. A file is capped at 1 000 data rows and 512 KiB, so larger migrations must be split.
- `pcs.name` is not unique, so duplicate PC names must be reconciled before a file can reference them;
  an unknown or ambiguous PC name rejects the whole batch.
- The export is a report, not a backup: derived columns are not accepted by import and formula-guarded
  cells are not stripped back. The export row cap is 20 000; a larger register yields a marked
  truncated file and the screen warns before download.
- No browser-driven import/export pass or 20 000-row latency-under-load measurement was performed.
  Database tests run on the debug build against PostgreSQL 16 in Docker over loopback.
- The bundle is at 209.6 of 210 KiB JavaScript (0.4 KiB headroom), so further dashboard additions will
  need a budget or code-splitting decision.
- The ignored tests (two server unit measurement tests and one agent test) are unchanged pre-existing
  ignores, not newly introduced by this scope.

---

## 38. Post-1.0.0 batch event ingestion transaction (2026-12-17)

*Not a new stage: closes the open §19 item "Ingestion round trips per event". The agent ingestion
handler now persists each validated event batch in one set-based transaction, and alerts run after
commit only for stored events. No database migration, wire-format change, route, permission, dependency
or dashboard change was made. Decision record: D-082.*

### What changed

- **Store batch path (`crates/krida-server/src/store.rs`).** Added `StoredBatchEvent`,
  `BatchIngestOutcome` and `ingest_event_batch(pool, pc_id, events)`. Payloads are serialised before the
  transaction; device snapshots are collapsed in a `BTreeMap` keyed by stable key (last snapshot wins,
  final `present` from the last event, `saw_present` records whether any event reported the device
  present so a connect-then-disconnect resets `absent_since`); event IDs are deduplicated keeping the
  first occurrence. One transaction then updates `pcs.last_seen_at`/`status` once, upserts all distinct
  devices with one `jsonb_to_recordset` statement ordered by stable key (preserving `first_seen` and the
  existing absent-since rules), inserts unique events with one set-based statement ordered by id using
  `ON CONFLICT (id) DO NOTHING RETURNING id`, and commits. The outcome carries `accepted`,
  `duplicates = events.len() - accepted`, and the stored events in request order with their resolved
  device ids. The existing sequential helpers remain for tests and other callers.
- **Handler (`crates/krida-server/src/routes/agent.rs`).** Protocol version, batch validation and the
  foreign `pc_id` refusal still run before the transaction, so invalid or cross-PC batches write nothing,
  including liveness. The handler calls `store::ingest_event_batch`, then runs `alerts::on_event` after
  commit in request order for stored events only, logging and continuing if a rule fails. The response
  contract (`accepted`, `duplicates`, `rejected`) is unchanged.
- **Atomicity and alert semantics.** A database failure anywhere in the batch now rolls back events,
  device state and liveness together; previously liveness was a separate committed statement and a
  partial batch could survive a 500. Because all events commit before rules run, count-based rules see
  the whole batch: `repeated_removals` raises on the first qualifying disconnect in request order with a
  detail counting all committed disconnects, whereas the old per-event loop used the threshold event as
  evidence. This is explicit and covered by the alert test; `tests/engine.rs` continues to use the
  sequential store helpers.
- **Tests (`crates/krida-server/tests/http.rs`).** Added `batch_event` and `agent_event` helpers and six
  HTTP tests: `ingested_batches_apply_device_state_like_sequential_events`,
  `duplicate_identifiers_in_one_batch_store_once_and_count_as_duplicates`,
  `concurrent_batches_for_one_pc_store_each_event_once`,
  `invalid_foreign_protocol_and_oversized_batches_write_nothing`,
  `a_database_failure_rolls_back_the_whole_batch_and_retry_succeeds` and
  `batch_alerts_cover_only_stored_events_and_do_not_repeat_on_replay`. Added ignored measurement test
  `crates/krida-server/tests/ingest_measurement.rs` (three scenarios, five 200-event HTTP batches each,
  own scratch schemas) for the before/after round-trip figures.
- **Docs.** `ARCHITECTURE.md` (§7.2 liveness, §7.3 idempotency/atomicity contradiction reconciled with §9,
  §9 failure row, §10 ingestion row, alert-engine entry point), `SECURITY.md` (§12.1 ingestion security
  checks), `TESTING_STRATEGY.md` (§5.6 historical note and new §6.15), `PERFORMANCE.md` (§10),
  `DECISIONS.md` (D-082), `PROJECT_STATUS.md` (§1, §2, §18.20, §19, §20, §38) and `README.md`.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 465 passed, 0 failed, 4 ignored | 119 agent unit (1 ignored) plus 1 dropped-TCP integration, 134 core, 118 server unit (2 ignored), 19 engine, 67 HTTP (up from 61), 1 ignored ingestion measurement (new), 1 migration, 5 security, 1 doctest; ignored count is 4 because the new measurement test joins the three pre-existing ignores |
| `cargo build --workspace --release` | **Passed** | Exit 0, final tree |
| `cargo audit` | **Passed** — 0 vulnerabilities, 0 warnings | cargo-audit 0.23.0, 1 654 advisories loaded, 353 crate dependencies scanned |
| `cargo deny check` | **Passed** | Exit 0 — `advisories ok, bans ok, licenses ok, sources ok`; duplicate-version warnings only; no advisory ignores |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite re-run after the final tree |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 17 files, 163 tests | No web files changed; gate re-run on the final tree |
| `git diff --check` and UTF-8/secret scan | **Passed** | No whitespace errors; changed docs decode cleanly; no secrets in the diff |
| New HTTP batch tests | **Passed** — 6 of 6 | `cargo test -p krida-server --features integration --test http batch` |
| Ignored ingestion measurement (not part of suite) | **Passed** — 3 scenarios | `ingest_measurement.rs`: debug, in-process router, loopback PostgreSQL 16, 5 × 200-event batches; medians 313 ms (1.57 ms/event) keyboard disconnects, 445 ms (2.23 ms/event) toggle, 50 ms (0.25 ms/event) storage connects; baseline 3 020 ms (15.10), 3 112 ms (15.56), 2 648 ms (13.24) |
| Per-batch latency distribution under Stage 12 fleet load and release build | **Not tested** | Measurement is debug, in-process and loopback only; the Stage 05 TLS/smoke range (16–508 ms) was not re-run under identical conditions |
| Alert-path batching | **Not tested** | Out of scope: post-commit alerts still run per stored event, explaining the residual 1.57–2.23 ms/event on alertable bursts |
| Physical hardware, real venue LAN, AT/cross-browser, one-hour idle CPU, multi-hour soak | **Not tested** | Unchanged from earlier scopes |
| Elevated service/MSI and native PostgreSQL paths | **Blocked** | Unprivileged shell, WiX unavailable, no native PostgreSQL binaries; unchanged from earlier stages |

### Known limitations

- The measurement uses the debug test profile, an in-process Axum router and loopback PostgreSQL 16 in
  Docker; it excludes TLS, a real network socket and fleet concurrency, and no release-build figure or
  Stage 12 load distribution was collected. The Stage 05 16–508 ms TLS/smoke range remains un-reproduced
  under identical conditions; the per-batch latency distribution under load was measured and closed in
  §39 (D-083).
- The alert path is still per stored event after commit and dominates alertable bursts (1.57–2.23
  ms/event against 0.25 ms/event for non-alertable storage connects). If a rule fails, the event remains
  stored without its alert, as before.
- `repeated_removals` evidence within a single batch now points at the first qualifying disconnect in
  request order and its detail counts the whole committed batch; a consumer expecting the old
  threshold-event evidence from sequential delivery should be aware of the documented change.
- Liveness now rolls back with a failed batch instead of committing before event writes. This is the
  intended atomic behaviour, but it differs from the previous path where a mid-batch failure still
  refreshed `last_seen_at`.
- The batch is held in memory while being processed (bounded by `MAX_BATCH_EVENTS = 200`). The ignored
  test count is now 4 (two server unit measurement tests, one agent test and the new ingestion
  measurement); all database tests remain debug-build Docker/loopback integration tests.

---

## 39. Post-1.0.0 per-batch latency distribution under load (2026-12-17)

*Not a new stage: closes the open §19 Medium item "Per-batch latency distribution under load". The agent
link now records a bounded histogram of accepted event-batch round trips, the simulator merges per-agent
histograms into one distribution and reports percentiles in its summary and one-line output, and
`scripts/perf/run-load.ps1` copies the distribution into its result JSON. No wire-format, route,
permission, database migration, dependency or dashboard change was made. Decision record: D-083.*

### What changed

- **Bounded latency histogram (`crates/krida-agent/src/latency.rs`).** Added `LatencyHistogram` and the
  serialisable `LatencySummary` (`samples`, `min_ms`, `mean_ms`, `p50_ms`, `p95_ms`, `p99_ms`, `max_ms`).
  Samples are recorded in microseconds: values below 64 µs have an exact bucket each, larger values use
  64 sub-buckets per power-of-two octave (about 1.6 % maximum relative bucket width; the last octave
  covers up to roughly 25 days and larger samples share the final bucket). Minimum, maximum, count and
  sum are exact; percentiles use the nearest-rank definition, report the bucket's conservative upper edge
  clamped to the exact maximum, and are at most about 2 % above the sample for values above 64 µs. An
  empty histogram summarises to zeroes. The structure is fixed-size per link (about 18 KiB of counters),
  so a long-running agent never retains individual samples, and histograms merge by adding buckets rather
  than averaging per-agent percentiles.
- **Link measurement (`crates/krida-agent/src/link.rs`).** `Link::try_deliver` times `api.send_batch`
  with `Instant::now()` and records the elapsed time only when the call returns `Ok`. `batch_latency()`
  exposes the summary on the public `Link` API, and a crate-internal accessor lets the simulator merge
  the full histogram. The sample therefore covers request serialisation, the pinned TLS/loopback round
  trip, server handling and response decoding; outbox selection/acknowledgement and the 250 ms polling
  cadence are excluded. Failed calls are not mixed into the latency distribution: they are counted in
  `LinkCounters::failures`, so `samples == batches` for an accepted-batch distribution and the zero
  failure runs below have `samples` equal to the accepted batch count.
- **Simulator and load output (`crates/krida-agent/src/simulator.rs`, `main.rs`,
  `scripts/perf/run-load.ps1`).** `AgentSummary` and `Totals` carry `batch_latency` (additive,
  `#[serde(default)]`), `Summary.totals.batch_latency` is the merged distribution across every agent,
  the `simulate` summary line appends `batch_p50_ms`, `batch_p95_ms`, `batch_p99_ms` and `batch_max_ms`,
  and the load result JSON adds `batch_latency_samples`, `batch_min_ms`, `batch_mean_ms`, `batch_p50_ms`,
  `batch_p95_ms`, `batch_p99_ms` and `batch_max_ms`. Existing fields and meanings are unchanged.
- **Tests.** Five unit tests in `latency.rs` cover exact small-value percentiles, bucketed large-value
  precision and ordering, merging two histograms, the empty summary and the serialised millisecond field
  names. A Windows `link.rs` test asserts failed batch calls do not record a sample while an accepted
  batch records one with ordered percentiles equal to the histogram summary.

### Verification results

Context: 2026-12-17, Windows 11 x64 (10.0.26300), Intel Xeon E-2146G (6 cores / 12 logical threads),
31.8 GiB RAM, release profile (`opt-level = 3`, thin LTO, 1 codegen unit), release server with fresh
venue PKI (`127.0.0.1`, `localhost`) listening on `127.0.0.1:18443`, PostgreSQL 16-alpine in Docker on
`127.0.0.1:5432` (scratch database), all simulated agents in one release `krida-agent.exe simulate`
process on the same host over loopback with distinct source addresses `127.0.0.1 + i`, `--toggle-ms 1000`,
`--tick-ms 250`, 30 s per level with fresh single-use tokens. `scripts/perf/run-load.ps1` sampled server
and simulator CPU/memory every second. The table is the final tree; the distribution is the merged
histogram across all agents, not an average of per-agent percentiles.

| Check | Result | Evidence / method |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 471 passed, 0 failed, 4 ignored | 125 agent unit (1 ignored) plus 1 dropped-TCP integration, 134 core, 118 server unit (2 ignored), 19 engine, 67 HTTP, 1 ignored ingestion measurement, 1 migration, 5 security, 1 doctest; +6 tests over §38 (5 histogram + 1 link) |
| `cargo build --workspace --release` | **Passed** | Exit 0, final tree |
| `cargo audit` | **Passed** — 0 vulnerabilities, 0 warnings | Re-run on final tree |
| `cargo deny check` | **Passed** | `advisories`, `bans`, `licenses`, `sources` all ok; no advisory ignores |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 17 files, 163 tests | No web files changed; gate re-run on final tree |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite re-run after final tree |
| Histogram and link unit tests | **Passed** — 6 of 6 | `latency::tests` (5) and `link::tests::batch_latency_counts_only_accepted_batches` (1) |
| Release TLS loopback load, 10 / 50 / 100 simulated PCs, 30 s each | **Passed** — 0 failures, 0 duplicates, 0 dropped at every level | 300 / 1 500 / 2 975 accepted batches, samples equal batches, `events_delivered + outbox_depth = enqueued` (339+10=349, 1 699+50=1 749, 3 374+100=3 474) |
| 100-agent 60 s confirmation run (same tree, shape and scratch setup) | **Passed** — 0 failures, 0 duplicates, 0 dropped | 5 981 accepted batches, 6 380 delivered, 100 outbox, `enqueued = 6 480` |
| Repeated 100-agent 30 s run tail spread | **Measured** — tail not repeatable | Earlier repeat on an equivalent immediately-prior release build (one functionally identical `div_ceil` expression refactor earlier): p50 14.975 ms, p95 82.943 ms, p99 548.863 ms, max 644.236 ms; tabulated run: p50 14.335 ms, p95 63.487 ms, p99 696.319 ms, max 886.936 ms |
| Real venue LAN / multi-host transport / 100 PCs on 100 machines | **Not tested** | Single-host loopback; distinct loopback addresses only |
| Per-connection TCP/TLS handshake latency and heartbeat/register call latency under load | **Not tested** | The histogram covers accepted event batches only; heartbeats and enrolment remain unmeasured as distributions |
| 60 s+ steady-state distribution, one-hour idle CPU, multi-hour soak | **Not tested** | 30 s levels plus one 60 s confirmation only; idle/multi-hour remain §19 |
| Physical hardware, AT/cross-browser, elevated service/MSI, native PostgreSQL paths | **Not tested / Blocked** | Unchanged from §38 |

Per-batch distribution from the tabulated 30 s run (all values in milliseconds; `samples = batches`):

| Agents | Batches / samples | Min | Mean | p50 | p95 | p99 | Max | Server CPU (% of one core) | Server peak WS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 10 | 300 | 9.868 | 23.581 | 19.199 | 48.639 | 67.583 | 71.762 | 3.3 % | 16.7 MiB |
| 50 | 1 500 | 7.204 | 18.131 | 13.311 | 39.935 | 57.855 | 181.015 | 10.0 % | 19.9 MiB |
| 100 | 2 975 | 7.526 | 34.275 | 14.335 | 63.487 | 696.319 | 886.936 | 21.2 % | 24.7 MiB |
| 100 (60 s confirmation) | 5 981 | 6.296 | 15.798 | 11.519 | 32.255 | 151.551 | 207.471 | 17.4 % | 22.4 MiB |

**Interpretation.** Across the three 30 s levels the median stays between about 13 and 19 ms and the
p95 stays between 40 and 64 ms while accepted event throughput scales to 106.9 events/s (100.6 req/s)
with zero failures, duplicates or dropped events, and the server peaks at 24.7 MiB working set and 21.2 %
of one core. The 60 s 100-agent confirmation run measured p50 11.5 ms, p95 32.3 ms, p99 151.6 ms and max
207.5 ms with 5 981 accepted batches: the median and p95 were lower than the 30 s run at the same level,
and the 550–887 ms 30 s tail did not recur. The 100-agent 30 s p99/max varied strongly between repeats
while p50 stayed at 14–15 ms; the tail therefore reflects transient contention (including the
single-process simulator starting 100 runtimes and their TLS/HTTP threads on the same 12 logical CPUs as
the server) and is reported rather than treated as a stable capacity figure. The Stage 05 range
(16–508 ms) was not a distribution and is not directly comparable to the nearest-rank bucket output; the
per-batch histogram now provides the repeatable measurement on the release path.

### Known limitations

- **Loopback and single host.** Server, PostgreSQL and all simulated agents share one host and one set of
  six cores / 12 logical threads; a real venue LAN or Wi-Fi, a second machine and network contention are
  **Not tested**. The 100-agent simulator is one process with 206 threads, so per-call wall-clock elapsed
  includes OS scheduling delay inside the simulator.
- **Simultaneous startup burst is inside the distribution.** Every simulated agent starts at once, and
  no warm-up window is excluded; the 30 s 100-agent p99/max includes that transient. The 60 s run shows
  the median and p95 are stable while the extreme tail varies by run.
- **Accepted event batches only.** The histogram records only `Ok` responses from `api.send_batch`;
  failed attempts are counted in `failures` and never enter the percentile distribution. Heartbeats,
  enrolment and certificate rotation are not recorded as latency distributions. Link timing wraps the
  whole `send_batch` call (serialisation, TLS loopback, server, decoding) but excludes the outbox
  acknowledgement and polling cadence; it does not separate server database time from transport time.
- **Histogram precision.** Values at or above 64 µs are reported at the conservative bucket upper edge
  (about 1.6 % bucket width, ≤2 % relative overstatement for large samples), clamped to the exact
  maximum; minimum, maximum, count and sum are exact. The tests allow up to 2 % relative error on large
  bucketed percentiles; there is no per-sample retention and no timestamped trace.
- **Ignored tests and scope.** The suite still has four ignored tests (two server unit measurement tests,
  one agent test and one ingestion measurement); the new histogram/link tests run normally. The
  ingestion measurement remains debug-build/in-process, and the new load numbers cover the release TLS
  path only; the Stage 05 TLS/smoke conditions were not reproduced. No database migration, wire change or
  product behaviour change beyond additive simulator/CLI/JSON output was made.

---

## 40. Post-1.0.0 one-hour idle agent CPU measurement (2026-12-17)

*Not a new stage: closes the open §19 Low item "One-hour idle CPU measurement". The Stage 12 window ran
808.5 s (13.5 min) and measured 0.52 % of one core, slightly above the 0.5 % budget. The existing
`scripts/perf/measure-idle.ps1` sampler was run unchanged over a full hour; no runtime, configuration,
script, dependency or dashboard change was made. Decision record: D-084.*

### What was measured

- **Method.** `measure-idle.ps1 -DurationSecs 3600 -IntervalSecs 5` started the release
  `krida-agent.exe` hidden in console mode against a fresh data directory and sampled its
  `TotalProcessorTime` delta, working set, private bytes and thread count every 5 s. The generated
  default configuration had `server.url = ""` (link disabled, no network traffic),
  `health.sample_secs = 60` and `service.reload_secs = 30`. The device source was the real Windows
  `windows-setupapi` source with 4 devices, unchanged through the window, with no device-change log
  records.
- **Context.** 2026-12-17, Windows 11 x64 (10.0.26300), Intel Xeon E-2146G (6 cores / 12 logical
  threads), 31.8 GiB RAM, release profile (`opt-level = 3`, thin LTO, 1 codegen unit), tree `eca4fd4`.
- **Artifacts.** The result JSON, 719-row samples CSV and agent data directory were retained under
  `%TEMP%` (outside version control). The script exited 0; the agent was force-stopped by the script
  after the window (`stopped_by_script: true`, so `exit_code: -1` in the result is the forced-stop code).
- **Final agent state.** `health.json` recorded `device_count: 4`, `outbox_depth: 5` (the start log
  records 1; a fresh start enqueues `agent_started` plus one `device_connected` per present device) and
  `outbox_overflow: false`. The log contained only the fresh-directory warning and start info; stderr was
  empty.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| **Idle CPU mean over one hour (budget < 0.5 % of one core)** | **Passed** — 0.471 % of one core | 16.906 CPU-seconds over a 3 600.3 s window (719 samples at 5 s); 0.039 % of the 12 logical CPUs; 16.906 / 3 600.3 = 0.47 % from total CPU time over the window |
| **Agent RAM (budget < 40 MiB working set)** | **Passed** — peak 17.43 MiB working set | Working set 9.87 MiB at launch, 16.40 MiB at first sample, mean 17.07 MiB, peak 17.43 MiB, end 17.10 MiB; private bytes start 7.78 MiB, mean 8.12 MiB, peak 8.74 MiB, end 8.05 MiB |
| CPU sample distribution | **Measured** | 459 samples at 0 %, 260 non-zero, 63 above 1 %; p50 0 %, p95 4.051 %, p99 4.667 %; max 5-second sample 14.885 % (first sample, startup), 4.993 % excluding the first sample |
| Threads | **Measured** | 1–4 (4 at startup, 1 in the final sample) |
| Periodic samples | **Measured** | Short 3.7–5.0 % samples recur roughly once per minute, matching the 60 s health-sample interval |
| Agent log and stderr | **Passed** | Only the fresh-directory warning and one start info (`devices=4`); empty stderr; no device-change records |
| `cargo fmt --all -- --check` | **Passed** | Clean |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Exit 0, no warnings |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 471 passed, 0 failed, 4 ignored | No runtime or test code changed; same suite as §39 |
| `cargo build --workspace --release` | **Passed** | Exit 0, final tree |
| `cargo audit` | **Passed** — 0 vulnerabilities, 0 warnings | Re-run on final tree |
| `cargo deny check` | **Passed** | `advisories`, `bans`, `licenses`, `sources` all ok; no advisory ignores |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 17 files, 163 tests | No web files changed; gate re-run on final tree |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite re-run after final tree |
| `git diff --check` and UTF-8/secret scan | **Passed** | No whitespace errors; changed docs decode cleanly; no secrets in the diff |
| Installed `KRIDAAgent` service idle / networked idle | **Not tested** | Measurement was a console agent with the link disabled and no server traffic; service install requires elevation |
| Real venue LAN idle | **Not tested** | Single host, one hour; real-LAN transport remains a §19 item. The multi-hour soak was later measured in §41 (D-085) |
| Elevated service/MSI, native PostgreSQL, physical hardware, AT/cross-browser | **Blocked / Not tested** | Unchanged from earlier scopes |

**Interpretation.** The full-hour mean is below the 0.5 % budget without changing the 250 ms tick, the
60 s health interval or the polling-based SetupAPI enumeration. The 14.885 % maximum is the first
five-second window covering process startup and is disclosed rather than excluded; even including it, the
hour averages 0.471 %. The periodic ~4 % samples line up with the once-a-minute health sample. Short
5-second sampling can miss spikes between samples, so the maximum is a sampled maximum rather than a
continuous peak.

### Known limitations

- One host, one run: the measurement does not cover the installed service under `LocalService`, a
  networked agent with an enabled link and heartbeats/batch uploads, or a real venue LAN. Those remain
  unmeasured; the multi-hour soak was later measured in §41 (D-085), which also disclosed a small slow
  post-warm-up server working-set drift.
- Console mode with the generated default config, link disabled and no server traffic; the outbox was
  not drained (startup enqueued the five events above) and the process was force-stopped rather than
  cleanly stopped. The log shows no device changes, so the 4-device enumeration was steady.
- 5-second sampling may miss shorter CPU spikes; thread count was 1–4. The hourly health sample and
  periodic device enumeration were not separated into individual cost components.
- The Stage 12 13.5-minute window and this one-hour result are single-host evidence; the four ignored
  tests are unchanged pre-existing ignores, not introduced by this scope.

---

## 41. Post-1.0.0 two-hour mixed and idle soak (2026-12-17)

*Not a new stage: closes the open §19 Low item "Multi-hour soak (mixed and idle)". Stage 12 ran a 10-minute
mixed soak and §40 measured a one-hour idle agent. The existing `scripts/perf/run-load.ps1` and
`scripts/perf/measure-idle.ps1` were run unchanged for 7 200 s with a concurrent idle console agent; no
runtime, configuration, script, dependency or dashboard change was made. Decision record: D-085.*

### What was measured

- **Method.** A temporary runner outside the repository created a fresh scratch PostgreSQL 16-alpine
  database (`krida_s41_soak`, Docker on `127.0.0.1:5432`), fresh venue PKI, bootstrapped an owner and
  provisioned 30 fresh single-use enrolment tokens. It started the release TLS server on
  `https://127.0.0.1:18444` (loopback; `KRIDA_HEARTBEAT_SECS=15`, `KRIDA_OFFLINE_AFTER_SECS=45`,
  `KRIDA_COOKIE_SECURE=false` as a harness-only setting, `KRIDA_WEB_DIR=web/dist`), launched
  `measure-idle.ps1 -DurationSecs 7200 -IntervalSecs 5` for an independent console agent and ran
  `run-load.ps1 -Agents 30 -DurationSecs 7200 -ToggleMs 2000 -TickMs 250 -LocalAddressBase 127.0.0.1`
  against the release `krida-agent.exe` simulator. The runner recorded database counts before and after
  and wrote an outcome JSON; the load harness wrote summary/result JSON and a 1-second samples CSV, the
  idle sampler wrote result JSON and a 5-second samples CSV.
- **Context.** 2026-12-17, Windows 11 x64 (10.0.26300), Intel Xeon E-2146G (6 cores / 12 logical
  threads), 31.8 GiB RAM, release profile (`opt-level = 3`, thin LTO, 1 codegen unit), runtime source tree
  `eca4fd4` (no code change since §39/§40), single-host loopback.
- **Idle agent setup.** Fresh data directory, release `krida-agent.exe console`, generated default
  configuration (`server.url = ""`, link disabled, `health.sample_secs = 60`, `service.reload_secs = 30`),
  real Windows `windows-setupapi` device source with 4 devices unchanged through the window, no
  device-change log records. Because it ran concurrently with the mixed load on the same host, its CPU
  figure is soak/stability evidence only; §40/D-084 remains the clean-host full-hour budget reference.
- **Artifacts.** Result and summary JSON files, sample CSVs, server/idle logs, agent data directories and
  the scratch database were retained under `%TEMP%` / Docker (outside version control). No repository
  script was changed.
- **Final state.** Server log: 125 lines (124 INFO, 1 startup WARN for the harness's
  `KRIDA_COOKIE_SECURE=false`, 0 ERROR), stderr empty; all 30 simulated agents had a clean-shutdown marker,
  `health.json` (`device_count: 4`, `outbox_depth: 1`, `outbox_overflow: false`) and identical 3.69 MB
  outboxes. The idle agent log held only the fresh-directory warning and one start info (`devices=4`),
  stderr empty; final `health.json` `device_count: 4`, `outbox_depth: 5`, `outbox_overflow: false`.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| **Multi-hour window** | **Passed** — 7 201.23 s (2 h 0 min 1 s) | Requested 7 200 s; `run-load.ps1` exit 0, simulator exit 0, load elapsed 7 201.23 s; 7 090 one-second samples, maximum sample gap 1.1 s |
| **Mixed-load delivery and zero loss** | **Passed** | 108 176 enqueued = 108 146 delivered + 30 outbox (residual 0); **0 failures, 0 duplicates, 0 dropped**; 30/30 agents `online`, 0 per-agent errors; 108 027 batches, 14 219 heartbeats, 30 enrolments (16.98 req/s, 15.02 events/s) |
| **Database reconciliation** | **Passed** | `device_events` 0 → 108 146 (delta = delivered, residual 0); `pcs` 0 → 30; `devices` 120; `host_samples` 0 → 3 600 (120 per PC; section 41 note below); `alerts` 0 → 90 (`repeated_removals`); `audit_log` 152 |
| **Accepted batch latency** | **Passed** (measured) | 108 027 samples = accepted batches: min 7.209 ms, mean 22.814 ms, p50 20.735 ms, p95 42.495 ms, p99 53.247 ms, max 495.665 ms |
| **Server RAM budget (< 300 MiB)** | **Passed** — peak 28.70 MiB working set | First sample 17.8, last 28.3, mean 26.97, min 17.40, peak 28.70 MiB WS; private 7.9 → 10.7, mean 9.80, min 6.8, peak 10.80 MiB; threads 13–18 |
| **Server memory trend (no sustained upward trend)** | **Partially implemented** — small slow drift disclosed | Post-warm-up 10-minute block means 27.40, 27.65, 27.33, 27.42, 27.51, 27.67, 27.87, 27.88, 27.99, 28.19, 28.16, 28.33 MiB (+0.93 MiB over 110 min); post-warm-up mean 27.78 MiB; halves 27.49 → 28.07 MiB (+0.58 MiB) and private 9.76 → 10.26 MiB (+0.50 MiB). No step or runaway growth and far below budget, but boundedness beyond two hours is unproven |
| **Server CPU recorded** | **Passed** (recorded) | 4.2 % of one core (300.36 CPU-seconds / 7 201.23 s = 4.17 %), 0.3 % of 12 logical CPUs |
| **Simulator memory/CPU recorded** | **Passed** (recorded) | CPU 5.3 % of one core (0.4 % of 12 logical); WS 71.4–78.8 MiB (mean 75.53; last hour ≈75.9 MiB), private 72.4–73.3 MiB, threads 45–66 |
| **Server log and stderr** | **Passed** | 125 lines: 124 INFO, 1 harness startup WARN, **0 ERROR**; stderr empty; 30 enrolments and 90 alert records |
| **Idle agent full-window run (no early exit)** | **Passed** — full 7 200 s | `measure-idle.ps1` and wrapper exited 0; `window_secs: 7200`; 1 463 samples at 5 s; `stopped_by_script: true` (result `exit_code: -1` is the forced-stop code at the end, not an early exit) |
| **Idle agent RAM budget (< 40 MiB)** | **Passed** — peak 23.76 MiB working set | Launch 10.49, first sample 16.41, mean 23.01, peak 23.76 MiB WS, end 23.68; private first 8.02, mean 8.36, min 7.80, peak 8.70 MiB, end 8.61; last-hour WS mean 23.61 MiB (23.37–23.76); threads 1–4 |
| **Idle agent CPU (concurrent, below 0.5 %)** | **Passed** — 0.485 % from total CPU time / 0.476 % sample mean | 34.891 CPU-seconds over 7 200 s; 0.04 % of 12 logical CPUs; 964 zero samples, 499 non-zero, 130 above 1 %; p50 0 %, p95 4.054 %, p99 4.678 %; max 15.791 % at startup first sample, 15.289 % at 5 288.2 s. Concurrent with mixed load; §40 remains the clean-host budget reference. CSV has 27 terminal zero-CPU boundary rows at rounded 7199.9–7 200 s (1 436 non-boundary rows also average 0.485 %) |
| Idle agent log / final health | **Passed** | Only fresh-directory warning and one start info (`devices=4`), empty stderr, no device-change records; final `device_count: 4`, `outbox_depth: 5`, `outbox_overflow: false` |
| `cargo fmt --all -- --check` | **Passed** | Re-run on final tree |
| `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | **Passed** | Re-run on final tree, exit 0, no warnings |
| `cargo test --workspace --features krida-server/integration` (with `KRIDA_TEST_DATABASE_URL`) | **Passed** — 471 passed, 0 failed, 4 ignored | No runtime or test code changed; same suite as §39/§40, re-run on final tree |
| `cargo build --workspace --release` | **Passed** | Exit 0, final tree |
| `cargo audit` | **Passed** — 0 vulnerabilities, 0 warnings | Re-run on final tree |
| `cargo deny check` | **Passed** | `advisories`, `bans`, `licenses`, `sources` all ok; no advisory ignores |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** — 17 files, 163 tests | No web files changed; gate re-run on final tree |
| `scripts/release/test-release-scripts.ps1` | **Passed** — 24 of 24 checks | Release script suite re-run on final tree |
| `git diff --check` and UTF-8/secret scan | **Passed** | No whitespace errors; changed docs decode cleanly; no secrets in the diff |
| Real venue LAN / multi-machine / non-loopback TLS | **Not tested** | Single host loopback; 30 simulated agents with mock devices |
| Installed `KRIDAAgent` service idle / networked idle | **Not tested** | Console agents only; service install requires elevation |
| Month-long stability / boundedness of the slow server drift | **Not tested** | Two-hour run only; new Low item in §19 |
| Elevated service/MSI, native PostgreSQL, physical hardware, AT/cross-browser, WiX/signing | **Blocked / Not tested** | Unchanged from earlier scopes |

**Interpretation.** The soak executed its full two-hour window and closed the multi-hour soak item with
exact event/outbox/database reconciliation, zero failures/duplicates/dropped, accepted-batch p95 42.5 ms,
server peak working set 28.70 MiB against the 300 MiB budget and idle-agent peak 23.76 MiB against the
40 MiB budget. The idle agent used 0.485 % of one core from total CPU time over the same window while
sharing the host, below 0.5 %, but the clean-host budget result remains §40's 0.471 % over 3 600.3 s.
The server working set rose slowly after warm-up (10-minute block means 27.40 → 28.33 MiB; halves
27.49 → 28.07 MiB), so "no sustained upward memory trend" is **Partially implemented** rather than
claimed as flat: there is no step or runaway growth and ample headroom, but a month-long run would be
needed to show whether the drift is bounded. That is carried as a Low open item in §19.

### Known limitations

- One host, loopback, one run; simulated agents/mock devices only. Real venue LAN, Wi-Fi, multi-host
  transport and physical hardware remain **Not tested**.
- The idle console agent ran concurrently with the mixed load on the same host and with the link disabled;
  its CPU/working-set figures are stability evidence, not a clean-host idle budget repeat. Installed-service
  and networked idle remain **Not tested**.
- 1 s/5 s process sampling can miss shorter CPU/memory spikes. The server memory drift is a slow small
  trend observed over two hours; month-long stability is **Not tested**.
- `KRIDA_COOKIE_SECURE=false` was a loopback harness setting for the TLS server, not a production default;
  the idle sampler's 27 terminal boundary rows are zero-CPU rows at rounded 7199.9–7 200 s and its agent
  was force-stopped at the end (`stopped_by_script: true`; result `exit_code: -1`).
- The health-sample counter totals 3 630 (121 per agent, including a final local shutdown sample that was
  never uploaded); the server stored 3 600 rows (120 per PC), deduplicating the repeated heartbeat-carried
  snapshot by `(pc_id, sampled_at)`. The four ignored tests are unchanged pre-existing ignores.

---

## 42. Post-1.0.0 visual restyle: "arcade after dark" identity and K tile mark (2026-12-21)

*Not a new stage: presentation-only restyle of the existing Stage 07-10 dashboard requested by the
owner, who rejected the previous dark-blue/mint "night desk" look and shield logo. No API contract,
database migration, route permission, alert rule or client-side authorization rule changed. Rationale
and trade-offs are recorded in D-086.*

### What changed

- Warm obsidian + electric tangerine + ivory tokens across both themes (web/src/styles/index.css),
  with the light background now `#f7f3ec` and dark `#0b0a0f` synced through `theme.tsx`,
  `public/theme-init.js`, `index.html` and `theme.test.tsx`. The geometric K tile mark lives in
  `web/src/components/Brand.tsx` (shared by the shell and sign-in screen) and `web/public/favicon.svg`;
  it replaces the shield icon.
- Floating glass sidebar rail, pill navigation, compact server card and redesigned top bar in
  `AppShell.tsx`; modal mobile drawer roles, labels, focus trap and dismissal are unchanged.
- Command-center overview (`OverviewPage.tsx`): status hero card, CSS conic-gradient fleet-pulse ring,
  six bento metric tiles, and glass alert/fleet lists. All API calls, permissions and counts are
  unchanged. Login (`LoginPage.tsx`) is a split-screen editorial panel with numbered highlights
  (hidden below `sm` so the form stays reachable) and a glass sign-in card; asserted strings,
  labels, single `main` landmark and error handling are unchanged.
- Shared primitives restyled (`PageHeader`, `card`, `button`, `badge`/`Stat`, `input`,
  `table`, `toolbar`, `dialog`, `menu`, `states`); the six list tables now use `.panel`.
  Effects are CSS-only (gradients, backdrop blur, one pulse keyframe) under the existing
  `prefers-reduced-motion` override; autofill colours use an in-palette box-shadow plus outline focus.
- No dependency was added. `README.md`, D-086 and this section record the restyle; the existing
  screenshot gallery is explicitly labelled as pre-restyle.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** - 17 files, 163 tests | Final tree: JS **209.6 KiB** / 210, CSS **11.0 KiB** / 20, entry **166.3 KiB** / 180 |
| Contrast and theme-token unit tests | **Passed** | `web/src/styles/contrast.test.ts` AA checks both themes; `theme.test.tsx` light `theme-color` is `#f7f3ec` |
| Shell / auth / dialog / inventory UI tests | **Passed** | 163 tests include login landmark, error toast, account menu, mobile drawer focus trap and focus return |
| Headless Chromium visual check (preview server) | **Passed** - login dark/light/mobile, overview dark/light/mobile, alerts | Playwright captures at 1440x900 and 390x844 against `http://127.0.0.1:18446`; offline simulator data; autofill styling and focus outline verified in computed styles |
| Shell/dashboard behaviour and server-side authorization | **Passed** - unchanged | No Rust crate, route, query, permission or schema touched; same 17 test files / 163 tests as the pre-restyle baseline |
| Assistive technology (NVDA/TalkBack) | **Not tested** | Not installed on the reference host |
| Firefox / WebKit | **Not tested** | Visual checks ran in Chromium only |
| Screenshot gallery recapture under the new palette | **Not tested** | `docs/screenshots/` still holds the 2026-12-16 night-desk captures; README labels them as pre-restyle |

**Interpretation.** The restyle is complete and verified against the web quality gate and headless
Chromium captures in both themes and at mobile width. The JavaScript budget remains tight (about
0.4 KiB headroom), so any further UI feature needs its own bundle decision. The live preview at
`http://127.0.0.1:18446` was rebuilt from the production `dist` and shows the new identity. The
README screenshot gallery remains stale until recaptured and is honestly labelled; it is carried as a
documentation follow-up, not a functional defect.

---

## 43. Post-1.0.0 visual restyle: "signal room" identity, Geist and motion primitives (2026-12-21)

*Not a new stage: presentation-only refresh of the existing dashboard, requested after the owner
rejected the D-086 tangerine look as still feeling AI-made and asked for professional colouring,
type and effects plus custom notification, loading, number and homepage motion. No API contract,
database migration, route permission or server-side authorization changed. Rationale and
trade-offs are recorded in D-087.*

### What changed

- Carbon/ink + acid-lime + bone palette in `web/src/styles/index.css` (dark background `#080a09`,
  light `#f4f3ed`), synced through `theme.tsx`, `public/theme-init.js`, `index.html` and
  `theme.test.tsx`; both palettes stay AA contrast-tested. The K tile mark was recoloured in
  `Brand.tsx`/`favicon.svg`.
- Replaced Manrope/JetBrains Mono with self-hosted Geist Variable and Geist Mono Variable
  (`@fontsource-variable/geist`, `@fontsource-variable/geist-mono`, imported in `web/src/main.tsx`);
  both remain same-origin `.woff2` assets under CSP.
- New motion/UI primitives: `CountUp` for numeric stats and the fleet percentage; `Toaster` pop
  keyframe, icon shell, type rail and lifetime progress bar (lifetime constant exported from
  `lib/toast.ts`); branded `FullScreenLoader` (orbit + ping + sweeping bar) reused by session check
  and route `Suspense`; restyled `Spinner`/skeletons/states; animated aurora orbs, sweep lines,
  signal bars and fleet ring sweep. All motion collapses under the existing
  `prefers-reduced-motion` override.
- Homepage (`OverviewPage.tsx`) and sign-in (`LoginPage.tsx`) redesigned/refreshed; shell
  (`AppShell.tsx`), page header and shared primitives restyled to tighter radii and crisper
  hairlines. Strings, labels, roles, focus and drawer behaviour asserted by tests are unchanged.
- Bundle ceiling raised from 210 to 214 KiB JavaScript in `web/scripts/check-bundle.mjs` (D-087);
  entry (180) and CSS (20) ceilings unchanged. `README.md`, D-087 and this section updated; the
  existing `docs/screenshots/` gallery remains pre-D-086 and is labelled accordingly.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** - 17 files, 163 tests | Final tree: JS **211.1 KiB** / 214, CSS **13.3 KiB** / 20, entry **167.2 KiB** / 180 |
| Contrast and theme-token unit tests | **Passed** | `web/src/styles/contrast.test.ts` AA checks both themes; `theme.test.tsx` light `theme-color` is `#f4f3ed` |
| Shell / auth / toast / dialog / inventory UI tests | **Passed** | 163 tests include toast roles/dismiss, login landmark, account menu, mobile drawer focus trap and focus return |
| Headless Chromium visual check (LAN preview server) | **Passed** | Playwright captures at 1440x900 and 390x844 over TLS at `https://172.17.31.43:18446`: login dark/light/mobile, overview dark/light/mobile, alerts dark/light, settings, success toast and branded loading screen; offline simulator data |
| axe-core audit on refreshed surfaces | **Passed** - 0 violations | axe-core 4.14.1 against login, overview, alerts and settings in both dark and light themes |
| Rust workspace regression | **Passed** (re-run after change) | `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; no Rust source changed |
| Assistive technology (NVDA/TalkBack) | **Not tested** | Not installed on the reference host |
| Firefox / WebKit | **Not tested** | Visual checks ran in Chromium only |
| Screenshot gallery recapture under the new palette | **Not tested** | `docs/screenshots/` still holds pre-D-086 captures; README labels them as pre-restyle |

**Interpretation.** The "signal room" refresh is complete and verified against the web quality
gate, headless Chromium captures and axe-core in both themes and at mobile width. The JavaScript
budget has about 2.9 KiB of headroom under the new documented 214 KiB ceiling. The live preview at
`https://172.17.31.43:18446` serves the rebuilt production `dist`. The README screenshot gallery
remains stale until recaptured and is honestly labelled; it is carried as a documentation
follow-up, not a functional defect.

---

## 44. Post-1.0.0 visual restyle: "ledger desk" identity and removal of decorative AI tells (2026-12-22)

*Not a new stage: presentation-only restyle of the existing dashboard requested after the owner
rejected the D-087 "signal room" look as still feeling AI-made and asked for polished, deliberate
colouring. No API contract, database migration, route permission, alert rule or server-side
authorization changed. Rationale and trade-offs are recorded in D-088.*

### What changed

- Green-ink/porcelain "ledger desk" palette in `web/src/styles/index.css`: dark default
  `#0e1513` background with muted petrol accent `#86c5b0`; light `#f3f5f4` background with deep
  petrol `#1d5b51`; status-only rust/amber/denim/sage hues with soft tints. Synced through
  `theme.tsx`, `public/theme-init.js`, `index.html`, `theme.test.tsx` and the flat recoloured
  `favicon.svg`; both themes remain AA contrast-tested.
- Replaced Geist Variable (interface) with self-hosted Schibsted Grotesk Variable; kept Geist
  Mono Variable only for identifiers/numerics (`@fontsource-variable/*`, same-origin under CSP).
- Removed aurora/grid/orbit/sweep/signal-bar/glow/gradient-text decoration, `rise`/`stagger`
  delays and tracked uppercase micro-labels from CSS and components. Panels are flat with
  hairline borders, quieter radii/shadows and sentence-case labels; motion is limited to quick
  fades, count-up values, toast progress and the loader ring/bar under reduced-motion.
- Recomposed `LoginPage.tsx` (brand, promise, plain ruled facts on the left; bordered sign-in
  panel on the right) and `OverviewPage.tsx` (status panel with availability bar, one divided
  metric strip, alert/fleet panels). Restyled `Brand.tsx`, `AppShell.tsx`, `PageHeader` and
  shared primitives (`button`, `badge`/`Stat`, `card`, `input`, `field`, `table`, `toolbar`,
  `dialog`, `menu`, `states`, `spinner`, `Toast`, `tooltip`). Test-asserted strings, labels,
  roles, focus handling and mobile drawer behaviour are unchanged.
- No dependency added and no budget change: D-087 ceilings remain JS 214 KiB, CSS 20 KiB,
  entry 180 KiB. `README.md`, D-088 and this section updated; `docs/screenshots/` remains
  pre-restyle and is labelled accordingly.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** - 17 files, 163 tests | Final tree: JS **209.1 KiB** / 214, CSS **9.3 KiB** / 20, entry **166.2 KiB** / 180 |
| Contrast and theme-token unit tests | **Passed** | `web/src/styles/contrast.test.ts` AA checks both themes; `theme.test.tsx` light `theme-color` is `#f3f5f4` |
| Shell / auth / toast / dialog / inventory UI tests | **Passed** | 163 tests unchanged from baseline |
| Headless Chromium visual check (preview server) | **Passed** | Playwright captures at 1440x1000 and 390x844 over TLS at `https://localhost:18446`: login, overview, alerts, sessions, fleet, inventory, events, audit, settings and administration in dark and light, plus mobile login/overview; simulator data |
| axe-core audit on refreshed surfaces | **Passed** - 0 violations | axe-core 4.14.1 against login, overview, alerts and settings in both dark and light themes |
| Rust workspace regression | **Passed** (re-run on the final tree; no Rust source changed) | `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` |
| Assistive technology (NVDA/TalkBack) | **Not tested** | Not installed on the reference host |
| Firefox / WebKit | **Not tested** | Visual checks ran in Chromium only |
| Screenshot gallery recapture | **Not tested** | `docs/screenshots/` still holds pre-D-086 captures; README labels them as pre-restyle |

**Interpretation.** The "ledger desk" refresh is complete and verified against the web quality
gate, headless Chromium captures in both themes and at mobile width, and an axe-core pass with
zero violations on the refreshed surfaces. CSS and JS both shrank relative to D-087, leaving
about 4.9 KiB of JS headroom under the unchanged 214 KiB ceiling. The preview server at
`https://localhost:18446` (LAN `172.17.31.44`, Tailscale `100.64.21.3`) serves the rebuilt
production `dist`, with `venue-ca.pem` restored after the build. The README screenshot gallery
remains stale until recaptured and is honestly labelled; it is a documentation follow-up, not a
functional defect.

---

## 45. Post-1.0.0 UI motion system: opening, loading and interaction animations (2026-12-23)

*Not a new stage: CSS-only motion additions over the existing D-088 dashboard, requested by
the owner because the console felt static. No API contract, database migration, route
permission, server-side authorization, layout identity or dependency changed. Rationale and
trade-offs are recorded in D-089.*

### What changed

- `web/src/styles/index.css`: new keyframes and component classes for page/header/panel/row
  entrances, `.reveal`/`.stagger`/`.list-stagger`/`.table-rows` choreography, sidebar/top-bar
  entrance, nav indicator, button press feedback, status-dot ping, progress-bar fill, top
  query progress bar, drawer slide, stronger toast spring, and open/close animations for
  dialogs, menus and tooltips (dialog centring preserved via Tailwind's independent
  `translate` property).
- `web/src/components/ui/states.tsx`: `FullScreenLoader` (breathing brand tile, dual orbit
  rings, sweeping bar, bouncing dots, status label) and `LoadingState` (mini orbit, status
  label, staggered skeleton lines, dots).
- `web/src/components/layout/AppShell.tsx`: thin indeterminate top progress bar driven by
  React Query `useIsFetching`, shell/sidebar/top-bar entrance classes, animated active nav
  indicator and drawer panel/overlay classes.
- `web/src/routes/LoginPage.tsx`: choreographed left-column reveal, staggered fact rows,
  right-side panel slide and form stagger.
- `web/src/routes/OverviewPage.tsx`: status panel reveal, metric-strip and bottom-panel
  stagger, list-row stagger, bar-fill progress bars, pulsing online dots.
- Shared primitives: `PageHeader` entrance, `Badge` pulsing dot and stat hover, `Tbody` row
  stagger, `Button` press scale, `Menu`/`Tooltip` animation hooks.
- No dependency added; D-087 budget unchanged. `README.md`, D-089 and this section updated.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** - 17 files, 163 tests | Final tree: JS **209.5 KiB** / 214, CSS **10.6 KiB** / 20, entry **166.4 KiB** / 180 |
| Animation presence (headless Chrome computed styles) | **Passed** | Login h1 `rise-in` 0.56s / delay 0.07s, panel `slide-in-right` 0.62s, fact `rise-in` 0.52s / delay 0.05s; overview `page-in` 0.44s, `rise-in` header/card/stat, `row-in` list items; alerts mid-capture showed fading rows; settings dialog `dialog-in` at centred rect `[496,106,448,787]` in `1440x1000`; mobile drawer `drawer-in` + overlay `overlay-in` |
| Reduced-motion behaviour | **Passed** | With `prefers-reduced-motion: reduce`, login h1 animation duration is `1e-05s` (0.01ms) and iteration count 1 |
| Visual regression on restyled screens | **Passed** | Mid-animation and settled Chromium captures of login, overview, alerts, dialog and mobile drawer show the ledger-desk layout intact |
| Rust workspace regression | **Not tested in this change** | No Rust source or configuration changed in §44/§45; prior `cargo fmt` / `clippy` / `test` run stands |
| Assistive technology (NVDA/TalkBack) | **Not tested** | Not installed on the reference host |
| Firefox / WebKit | **Not tested** | Verification ran in Chromium only |

**Interpretation.** The dashboard now has visible opening, loading and interaction motion in
every screen and overlay while keeping the D-088 palette, layout and the strict
`prefers-reduced-motion` contract. CSS remains 9.4 KiB under its 20 KiB ceiling and JS moves
only 0.4 KiB (209.5 / 214). The preview server on `https://localhost:18446` (LAN
`172.17.31.44`, Tailscale `100.64.21.3`) serves the rebuilt production `dist`, with
`venue-ca.pem` restored after the build.

---

## 46. Post-1.0.0 visual restyle: "floor control" identity, Archivo and venue floor map (2026-12-23)

*Not a new stage: presentation-only restyle of the existing dashboard requested by the
owner, who asked for a more professional, cooler console that matched the gaming-centre
subject. It also absorbs the uncommitted ledger-desk refinement already present in the
working tree (venue-floor grid, active-sessions panel, sign-in signal-path block). No API
contract, database migration, route permission, server-side authorization, alert rule or
client-side authorization rule changed; the overview's active-session panel calls the
existing read-only sessions endpoint under the server's normal permission checks. Rationale
and trade-offs are recorded in D-090.*

### What changed

- Ink-navy/paper "floor control" palette in `web/src/styles/index.css`: dark default
  `#070b13` background with sky-blue accent `#57c7ff`; light `#eef2f7` background with deep
  blue accent `#0b5fd0`; status-only coral/amber/periwinkle/emerald hues; both themes remain
  AA contrast-tested and sync `theme.tsx`, `public/theme-init.js`, `index.html`,
  `theme.test.tsx` and the recoloured `favicon.svg` (blue K with green signal dot).
- Replaced `@fontsource-variable/schibsted-grotesk` with `@fontsource-variable/archivo`
  imported through `wdth.css` (weight 100-900, width 62-125%); added `.type-display` (84%
  width), `.type-title` (90%) and `.type-stat` (78%) roles; kept Geist Mono Variable for
  identifiers and numerics. Both stay same-origin under CSP.
- New `web/src/components/LoginFloorMap.tsx`: token-drawn SVG venue signal path with 24
  stations, one alert station, one active session, server rack, operator desk and animated
  LAN backbone. `LoginPage.tsx` recomposed around a condensed headline and this schematic
  panel with legend and pipeline strip; form labels, headings and cookie note unchanged.
- `AppShell.tsx`: control-rail sidebar with hardware-style server card (Protocol and Scope
  rows), sticky top bar with an isolated local `VenueClock`, live badge, theme toggle and
  account menu; mobile drawer behaviour unchanged. `OverviewPage.tsx`: status board with
  rail, condensed headline and actions; panel-inset availability card with segmented
  `.level-meter`; six-cell metric strip with condensed numerals; "Venue floor" station grid
  with status LEDs, open-alert rails/badges, locations and legend; retained "Needs
  attention" queue and added "On the floor now" active-session panel.
- Restyled `PageHeader`, cards, buttons, badges/`Stat`, inputs/selects, tables, toolbars,
  dialog (rounded-2xl, blurred overlay), menu, tooltip, toast, pagination, loaders and
  states; retuned motion and made the reduced-motion override zero animation/transition
  delays as well as durations. No dependency beyond the font swap and no budget change:
  D-087 ceilings remain JS 214 KiB, CSS 20 KiB, entry 180 KiB. `README.md`, D-090 and the
  bundle-check comment updated; `docs/screenshots/` remains pre-refresh and is labelled.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** - 17 files, 163 tests | Final tree: JS **211.6 KiB** / 214, CSS **11.9 KiB** / 20, entry **167.7 KiB** / 180 (2.4 / 8.1 / 12.3 KiB headroom) |
| Contrast and theme-token unit tests | **Passed** | `web/src/styles/contrast.test.ts` AA checks both themes; `theme.test.tsx` light `theme-color` is `#eef2f7` and dark `#070b13` |
| Shell / auth / dialog / inventory UI tests | **Passed** | 163 tests unchanged from baseline; mobile drawer focus trap, account menu, dialog focus return, login landmark and error strings all green |
| Headless Chromium visual check | **Passed** | Playwright captures at 1440x1000 and 390x844 against `https://localhost:18446` (rebuilt production `dist`): login dark/light/mobile, overview dark/light/full-page/mobile, alerts, sessions, fleet, inventory, events, audit, settings, administration, alert detail, rule dialog dark/light, account menu dark/light, mobile navigation drawer; simulator data |
| axe-core audit on refreshed surfaces | **Passed** - 0 violations | axe-core 4.14.1 WCAG 2.0/2.1/2.2 A/AA + best-practice on login, overview, alerts and settings in dark and light; fixed three sidebar group-label contrast findings before the clean run |
| Reduced-motion and typography computed-style check | **Passed** | With `prefers-reduced-motion: reduce`, login h1 and floor-station animations are `1e-05s` duration, `0s` delay, opacity `1`, wires iterate once; computed `font-stretch` is `84%` for page titles and `78%` for metric numerals |
| Rust workspace regression | **Passed** (re-run on final tree; no Rust source changed) | `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (feature-gated database integration suites remain behind `krida-server/integration` and were not run in this presentation-only change) |
| Assistive technology (NVDA/TalkBack) | **Not tested** | Not installed on the reference host |
| Firefox / WebKit | **Not tested** | Visual and computed-style checks ran in Chromium only |
| Screenshot gallery recapture | **Not tested** | `docs/screenshots/` still holds the 2026-12-16 pre-refresh WebP gallery; README labels it as pre-refresh |

**Interpretation.** The "floor control" refresh is complete and verified against the web
quality gate, both themes, mobile width, headless Chromium captures, an axe-core pass with
zero violations and computed-style motion/typography checks. JavaScript headroom is now
2.4 KiB under the unchanged 214 KiB ceiling (CSS 8.1 KiB, entry 12.3 KiB), so the next UI
feature needs its own budget decision. The preview server at `https://localhost:18446`
serves the rebuilt production `dist`. The README screenshot gallery remains stale until
recaptured and is honestly labelled; it is carried as a documentation follow-up, not a
functional defect.

---

## 47. Post-1.0.0 frontend toolchain: React + Node.js Webpack/Jest and shadcn/ui (2026-12-24)

*Not a new stage: the owner asked for the frontend to be React + Node.js without Vite, using
shadcn/ui and current UI guidance, and confirmed keeping the Rust server as the production
static host. No API contract, database migration, route permission, alert rule or server-side
authorization changed. Rationale and trade-offs are recorded in D-091.*

### What changed

- Removed Vite and Vitest completely (`vite`, `@vitejs/plugin-react`, `@tailwindcss/vite`,
  `vitest`, `web/vite.config.ts`, `web/tsconfig.node.json`, the hardcoded Vite script tag in
  `web/index.html`, and old individual `@radix-ui/react-*` + `tw-animate-css` packages).
- Added Node.js tooling: `webpack.config.cjs` (Webpack 5.114, SWC, PostCSS +
  `@tailwindcss/postcss`, MiniCssExtract + CSS minimizer, HtmlWebpackPlugin,
  CopyWebpackPlugin, asset/resource fonts), `pnpm dev` (`webpack serve` on
  `http://127.0.0.1:3000` with hot reload, history fallback and `/api` + `/healthz` proxy to
  `KRIDA_DEV_SERVER`), `pnpm build` (`tsc -b && webpack --mode production`), and Jest 30 +
  jsdom with a custom CommonJS SWC transformer (`src/test/swcTransformer.cjs`) and jsdom
  fetch/text-codec/File polyfills (`src/test/environment.cjs`, `src/test/setup.ts`). React
  Router moved 8.5.4 -> 7.18.8 for the Jest CJS path with no app API change.
- Added `components.json` (`radix-nova`, `@/*` aliases) and shadcn/ui components in
  `web/src/components/ui`: button, badge, card, input, label, textarea, dialog,
  dropdown-menu, tooltip, table, skeleton, separator, alert, native-select and switch,
  themed with KRIDA tokens. App wrappers (`panel.tsx`, `app-dialog.tsx`, `app-tooltip.tsx`,
  `data-table.tsx`, `menu.tsx`, `field.tsx`, `toolbar.tsx` Select) compose those primitives
  while preserving the existing APIs, focus restoration, sortable headers, labels and
  roles. Settings policy and rule-enabled controls use the shadcn Switch.
- UI guideline polish: `touch-action: manipulation`, tap-highlight, sticky-header scroll
  padding, `overscroll-behavior: contain` on overlays/drawer, balanced headings, ellipsis in
  pending copy and `autoComplete="off"` on non-auth numeric fields.
- Budget ceilings in `web/scripts/check-bundle.mjs` move from D-087's JS 214 KiB / entry
  180 KiB to **JS 256 KiB / entry 196 KiB** (CSS stays 20 KiB) for the measured Webpack +
  shadcn/Radix tree. `README.md`, D-091, `docs/ARCHITECTURE.md`, `docs/DEVELOPMENT.md`,
  `docs/TESTING_STRATEGY.md` and the `krida-server` static-handler comment updated.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** - 17 files, 163 tests | Jest 30.5.2 + Testing Library; final tree JS **244.8 KiB** / 256, CSS **14.1 KiB** / 20, entry **186.2 KiB** / 196 |
| Vite/Vitest removal | **Passed** | `pnpm why vite` and `pnpm why vitest` return nothing; no Vite/Vitest packages in `web/package.json` or `web/pnpm-lock.yaml`; `web/vite.config.ts` deleted |
| Node.js dev server | **Passed** | `pnpm dev` (webpack-dev-server 6.4.1) listened on `http://127.0.0.1:3000`; login and `/alerts` deep-link verified through the proxy to the local KRIDA server at `http://127.0.0.1:18446`; expected only the unauthenticated `/api/v1/auth/me` 401 console line |
| Production static serving | **Passed** | Rust `krida-server` served the Webpack `web/dist` output at `http://127.0.0.1:18446`; login and every route rendered; existing CSP and same-origin session cookie unchanged |
| Contrast and theme-token unit tests | **Passed** | `contrast.test.ts` reads `index.css` via `node:fs`; both themes pass AA; `theme.test.tsx` passes |
| Shell / auth / dialog / inventory UI tests | **Passed** | All 163 tests migrated and green, including mobile drawer focus trap, account menu, dialog focus restoration and inventory dialogs |
| Headless Chromium visual check | **Passed** | Playwright captures against the rebuilt production `dist`: login, overview dark/light, alerts, sessions, fleet, inventory, events, audit, settings (Switch controls), administration, rule dialog with Switch, account menu, mobile login/overview/navigation drawer |
| axe-core audit on refreshed surfaces | **Passed** - 0 violations | axe-core 4.14.1 WCAG 2.0/2.1/2.2 A/AA + best-practice on login, overview, alerts and settings in dark and light |
| Rust workspace regression | **Passed** (re-run on final tree) | `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` after the `web.rs` comment update; no behaviour changed |
| Assistive technology (NVDA/TalkBack) | **Not tested** | Not installed on the reference host |
| Firefox / WebKit | **Not tested** | Visual checks ran in Chromium only |
| Screenshot gallery recapture | **Not tested** | `docs/screenshots/` still holds the pre-refresh gallery; README labels it as pre-refresh |

**Interpretation.** The frontend is now a React + Node.js Webpack/Jest project with shadcn/ui
as its component layer and no Vite/Vitest dependency anywhere in the manifest, lockfile or
configuration. The production deployment shape is deliberately unchanged: the Rust server
still serves `web/dist` same-origin. All 163 tests, typecheck, lint, build, bundle gate and
axe-core pass; JavaScript headroom is 11.2 KiB under the raised 256 KiB ceiling (CSS 5.9 KiB,
entry 9.8 KiB). The README screenshot gallery remains pre-refresh and honestly labelled.

---

## 48. Post-1.0.0 loading states: layout-matched skeleton screens (2026-12-24)

*Not a new stage: presentation-only loading states requested by the owner ("skeleton
loading"). No API contract, database migration, route permission, alert rule or server-side
authorization changed. Rationale and trade-offs are recorded in D-092.*

### What changed

- Added `web/src/components/ui/loading-skeletons.tsx` using shadcn `Skeleton`:
  `TableSkeleton` (list screens), `OverviewSkeleton` (full overview shape),
  `StationGridSkeleton`, `RowsSkeleton` (overview card loads) and `DetailSkeleton`
  (alert/PC detail). All carry `role="status"` / `aria-busy="true"` and visible labels
  (`Loading alerts`, `Reading the venue`, `Loading the alert`, `Loading the PC`, etc.).
- Replaced pending branches in `OverviewPage` (page header stays visible while loading),
  `AlertsPage`, `FleetPage`, `InventoryPage`, `EventsPage`, `SessionsPage`, `AuditPage`,
  `AlertDetailPage` and `PcDetailPage`; rewrote `LoadingState` in `states.tsx` as a compact
  skeleton block and converted `PcSessionCard`'s pending text to skeleton lines. The boot
  `FullScreenLoader` is retained for session/route loading.
- Updated `README.md`, D-092 and this section; no dependency or ceiling change. Final
  build measures JS **244.8 KiB** / 256, CSS **14.1 KiB** / 20, entry **186.2 KiB** / 196.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** - 17 files, 163 tests | Final tree: JS **244.8 KiB** / 256, CSS **14.1 KiB** / 20, entry **186.2 KiB** / 196 |
| Delayed-API skeleton captures | **Passed** | Playwright against the Node Webpack dev server (`http://127.0.0.1:3000`) with non-auth `/api/v1/**` responses delayed 2.6 s: overview skeleton dark/light, alerts table skeleton, alert detail skeleton, and settled alerts table afterwards; no layout breakage or unexpected console errors (initial `/auth/me` 401 expected) |
| axe-core audit on refreshed surfaces | **Passed** - 0 violations | axe-core 4.14.1 on login, overview, alerts and settings in dark and light against the dev server |
| Status/accessibility contract | **Passed** | Skeleton compositions use `role="status"` / `aria-busy="true"` and keep existing loading labels; skeleton shimmer is covered by the global `prefers-reduced-motion` override; all 163 tests pass |
| Rust workspace regression | **Not tested in this change** | No Rust source changed; the Rust gate from §47 stands |
| Assistive technology (NVDA/TalkBack) | **Not tested** | Not installed on the reference host |
| Firefox / WebKit | **Not tested** | Skeleton and settled captures ran in Chromium only |
| Screenshot gallery recapture | **Not tested** | `docs/screenshots/` remains the pre-refresh gallery, labelled in README |

**Interpretation.** Every data-loading screen now uses a layout-matched skeleton without
changing data fetching, permissions or the floor-control identity. The web gate and
axe-core pass; the build remains under all three reviewed ceilings (JS 11.2 KiB, CSS 5.9
KiB, entry 9.8 KiB headroom).

---

## 49. Post-1.0.0 glass interface: Glisse controls and Liquid Glass UI surfaces (2026-12-25)

*Not a new stage: presentation and interaction refresh requested by the owner (use the
Apple-style glass components from `glisse.kelvinzhang.com` and
`liquidglass.onemorethink.dev` across the dashboard). No API contract, database migration,
route permission, alert rule or server-side authorization changed. Rationale and
trade-offs are recorded in D-093.*

### What changed

- Adopted **Glisse 1.0.2** as the control layer: glass `Button`, `Input`/`SearchField`,
  `Select`, `Switch`, `Slider`, `Stepper`, `Checkbox`, `Menu`, `ContextMenu`, `Modal`,
  `Progress`, `Spinner`, `Glass`, `Sidebar` + parts, `ScrollArea`, `TabBar` and `Toolbar`.
  Existing KRIDA wrappers keep their call-site APIs, focus restoration, labels and roles.
  `--lg-*` tokens map Glisse onto the floor-control palette in both themes; an ambient
  `GlassBackdrop` (radial colour, operations grid, `data-glisse-backdrop`, hidden from AT)
  gives clear glass something to refract.
- Vendored **Liquid Glass UI** (MIT, files copied verbatim with `LICENSE`) under
  `web/src/components/liquid-glass/`, adding `@ui-sdk/core` and `@ui-sdk/react` at
  `0.1.0-beta.13`. Used: `GlassCard` + `GlassBadge` on the overview status board,
  `GlassTabs` for the Settings sections, and `GlassButton` via `GlassLinkButton` for
  router links and download anchors. Only used files are imported directly so the unused
  copied components are not bundled; the engine lives in an async chunk loaded on demand.
- Reworked the shell: Glisse desktop `Sidebar` with server card, custom `Glass` mobile
  drawer with focus trap/Escape/focus restore, and a fixed floating primary `TabBar`
  below 768 px (Overview / Alerts / Sessions / Fleet); secondary screens select no
  primary tab. The routed skip target is a plain `div` inside Glisse's `<main>` inset so
  there is one main landmark.
- Shared surfaces become glass: `Card`/panels, filter bars, Toaster, overview hero,
  sign-in card and signal-path card, empty/error/loading panels, and the full-screen boot
  panel; textarea and file inputs keep glass-styled native elements (Glisse has no
  textarea/file control). Table row-action menus stay shadcn/Radix `DropdownMenu` (portals
  out of horizontal table scrollers) with a glass-tinted surface; the shell account menu
  uses Glisse `Menu` and overview station actions use Glisse `ContextMenu`.
- Fixed integration defects found during verification: Tailwind `dark:` bound to
  `[data-theme="dark"]` so Liquid Glass labels follow the stored theme; desktop hamburger
  hidden on the sidebar layout; hero badge no longer overlaps the availability inset;
  mobile tab bar floats instead of sitting at document end; rule numeric fields keep
  exact whole seconds with server ranges (verification 0-3600 s, cooldown 0-86400 s) and
  reject invalid values while Glisse sliders act as an aid; layout entrance animations use
  `backwards` so settled transforms do not create stacking contexts above in-place popups.
- Bundle ceilings in `web/scripts/check-bundle.mjs` raised from 256/20/196 to
  **416 KiB JS / 28 KiB CSS / 244 KiB entry** with the measured build at **386.7 / 23.2 /
  228.1 KiB** gzip (29.3 / 4.8 / 15.9 KiB headroom). `README.md`, D-093,
  `docs/ARCHITECTURE.md`, `docs/DEVELOPMENT.md` and this section were updated.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** - 17 files, 167 tests | Final tree: JS **386.7 KiB** / 416, CSS **23.2 KiB** / 28, entry **228.1 KiB** / 244 |
| Component behaviour tests | **Passed** | 4 new tests: primary tab bar marks the active screen, navigates on tab choice and selects nothing on secondary screens; rule dialog saves exact 45 s / 7200 s, rejects 4000 s verification, rejects non-numeric cooldown. Existing dialog focus/trigger, drawer, account-menu and 163 earlier tests still green |
| Headless Chromium interaction and layout check | **Passed** | Playwright against Node Webpack dev server (`http://127.0.0.1:3000`) backed by the mock fixture (not the Rust production server), 1440x1000 and 390x844, dark/light: login flow, overview PC context menu, Sessions/Inventory row menus into dialogs, rule dialog invalid/valid save with PATCH body `verification_secs:45`, `cooldown_secs:7200`, floating mobile TabBar navigation and mobile drawer |
| axe-core audit on refreshed surfaces | **Passed** - 0 violations | axe-core 4.14.1 WCAG 2.0/2.1/2.2 A/AA + best-practice on 25 states after entrance animations settle: nine desktop routes in dark and light (overview, alerts, sessions, fleet `/pcs`, inventory, events, audit, settings, administration), rule dialog in both themes, login in both themes, mobile overview in both themes, and the mobile navigation drawer |
| Production static serving of the new `web/dist` | **Not tested in this change** | The rebuilt bundle was exercised through the Node dev server, not served by the Rust server; no server or static-handler code changed and its unit tests pass |
| Rust workspace regression | **Passed** | `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (all runnable default-feature tests, 0 failed; integration suites requiring the `integration` feature and a database were not run in this default pass), `cargo audit` no vulnerability reported |
| WebGL2 rendering on other engines | **Not tested** | Visual checks ran in Chromium with WebGL2; the CSS fallback path is implemented by the libraries but Firefox/WebKit were not installed/tested |
| Real touch device / screen reader | **Not tested** | Pointer drag/hover and swipe were not exercised on a physical device; NVDA/TalkBack are not installed on the reference host |
| Screenshot gallery recapture | **Not tested** | `docs/screenshots/` remains the pre-refresh gallery, now labelled as predating D-093 as well |

**Interpretation.** The dashboard now uses both requested glass libraries in production
code without changing the product's data, permission or deployment boundaries. Every
checked web gate is green, the settled surfaces pass axe-core in both themes and at mobile
width, and the interaction checks exercise the glass menus, dialogs, tabs, inputs and
mobile navigation. The cost is real: the gzipped JavaScript tree grew by 141.9 KiB and the
reviewed ceilings were raised with measured headroom rather than waived. Verification was
against a mock fixture in Chromium only; production serving, Firefox/WebKit, assistive
technology and physical touch hardware remain open.

---

## 50. Post-1.0.0 complete glass component adoption: every Glisse and Liquid Glass UI control (2026-12-26)

*Not a new stage: owner-requested completion of the glass integration from §49. Every
user-facing component and animated effect from both reference libraries is wired into the
dashboard. No API contract, database migration, route permission, alert rule or
server-side authorisation changed. Rationale and trade-offs are recorded in D-094.*

### What changed

- **Liquid Glass UI coverage completed** (vendored verbatim under
  `web/src/components/liquid-glass/`, concrete files imported directly):
  - `GlassActionButton` + `sweep` on Login sign-in and Settings "Save policy";
  - `GlassInput` for the Login email (clear droplet, invalid shake) and `GlassSelect`
    for Start Session booked length;
  - `GlassDropdownMenu` on Overview "Jump to" and Inventory "Data"; `GlassMenu` on Alert
    detail actions; `GlassPopover` for the sidebar Venue server card and Audit From/To
    date filters;
  - `GlassDialog` on Inventory retire; `GlassSlideToConfirm` on End Session;
  - `GlassButtonGroup` on the Overview hero (stacks vertically under 640 px);
  - `GlassSearch` as the topbar command palette searching navigation pages and real PCs;
  - `GlassAccordion` for the Settings help tiles; `GlassDateReel` for Audit dates;
  - `GlassToaster` replacing the custom toaster, so `toast.success/error/info/warning`
    keep their call-site API over UI SDK's live regions, three-card stack, swipe,
    page-lean, Show less and Clear all;
  - `GlassTabBar` switching Operators / Enrolment tokens in Administration;
  - Liquid Glass `Checkbox` (Inventory "Needs attention"), `Switch` (rule enabled) and
    `RangeSlider` (Settings warn/grace minutes, with `GlassCounter` rolling digits);
  - D-093's `GlassCard`, `GlassBadge`, `GlassTabs`, `GlassButton` + `GlassLinkButton`
    remain. `GlassLens` travels in `GlassTabs`/`GlassTabBar`, `GlassPopup` drives
    morph/stretch/grow openings for selects, dropdowns, menus, popovers and dialogs, and
    `GlassSweep` drives the action-button wave.
- **Glisse coverage completed** beside the D-093 set: `Checkbox` in Settings ("Enabled
  rules only"), `Combobox` for the Alerts PC filter, `SegmentedControl` for the Alerts
  state filter, `RadioGroup` for rule severities, `Sheet` for the Events report and
  `Dialog` for Deactivate operator. Together with D-093 every exported Glisse control is
  used: Button, Checkbox, Combobox, ContextMenu, Dialog, Glass, Input, Menu, Modal (+
  parts), Progress, RadioGroup, ScrollArea, SearchField, SegmentedControl, Select, Sheet,
  Sidebar (+ parts), Slider, Spinner, Stepper, Switch, TabBar and Toolbar.
- **Shell, layout and accessibility fixes found during verification:** heavy shell pieces
  (`GlobalSearch`, `VenueServerCard`) stay lazy imports; the Venue server popover trigger
  no longer overrides its accessible name with an `aria-label` that omitted visible text
  (axe `label-content-name-mismatch`); the Overview hero button group stacks on phones;
  `.krida-shell` uses `overflow-x: clip` so the mobile `GlassTabBar` glass canvas bleed
  cannot create horizontal page scroll; the Overview Venue floor card uses
  `overflow-visible` so the "Jump to" dropdown is not clipped; test jsdom polyfills cover
  `performance.getEntriesByType`, `getAnimations` and `Element.animate`; Toast tests now
  cover the library-backed host's live regions, stack cap, trimming, close and Escape.
- **Bundle ceilings** in `web/scripts/check-bundle.mjs` raised from 416/28/244 to
  **680 KiB JS / 28 KiB CSS / 392 KiB entry** with the measured build at **626.5 / 23.8 /
  361.7 KiB** gzip (53.5 / 4.2 / 30.3 KiB headroom). `README.md`, D-094,
  `docs/ARCHITECTURE.md`, `docs/DEVELOPMENT.md` and this section were updated.

### Verification results

| Check | Result | Evidence / method |
| --- | --- | --- |
| Web `typecheck` / `lint` / `test` / `build` / `bundle:check` | **Passed** - 17 files, 164 tests | Final tree: JS **626.5 KiB** / 680, CSS **23.8 KiB** / 28, entry **361.7 KiB** / 392; test count 164 vs 167 in §49 because custom toast-store tests were replaced by 7 library-host tests |
| Component behaviour tests | **Passed** | 7 Toaster tests (no landmark when empty, polite status vs assertive alert live regions, message trimming, three-card stack cap, close button, Escape on focused toast); RuleDialog and Administration tests updated for RadioGroup/Switch/tab-bar semantics; all 16 other suites unchanged and green |
| Headless Chromium interaction and layout check | **Passed** - 0 console/page errors | Playwright against the Node Webpack dev server (`127.0.0.1:3001`) backed by the local mock API fixture, 1440x1000 and 390x844, dark/light: Login GlassInput + sign-in sweep to Overview; Venue server popover; Overview "Jump to" dropdown; topbar `GlassSearch` page and PC results with navigation; Alerts segmented state filter + PC combobox URL updates; Settings range-slider keyboard/exact stepper values, accordion, enabled-rules checkbox, rule RadioGroup/Switch save toast; Inventory attention checkbox, Data menu, Import dialog, retire GlassDialog; Sessions GlassSelect (120 min chosen) and End Session slide-to-confirm; Events report Sheet; Audit From date reel; Administration GlassTabBar sections and Deactivate dialog; Alert detail GlassMenu; no horizontal overflow at 390 px |
| axe-core audit on refreshed surfaces | **Passed** - 0 violations | axe-core 4.14.1 WCAG 2.0/2.1/2.2 A/AA + best-practice on 26 states after entrance animations settle: 8 desktop routes in dark, 6 desktop routes in light, 3 mobile light routes, Login desktop dark/light and mobile light, rule dialog dark/light, and End Session / Retire / Event Sheet / Audit Date Reel overlays |
| Production static serving of rebuilt `web/dist` | **Passed** | Running `krida-server.exe` on `http://127.0.0.1:3000` returned `GET /` 200 with `Cache-Control: no-store` referencing the rebuilt entry `assets/index-c5a691c87e44933bae49.js` and CSS `assets/index-19f880daec2ca1ddbb9b.css`; both assets returned 200 and `/healthz` returned `status: ok` |
| Rust workspace regression | **Passed** | `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (all runnable default-feature tests, 0 failed; integration suites requiring the `integration` feature and a database were not run in this default pass), `cargo audit` exit 0 with no vulnerability reported |
| WebGL2 rendering on other engines | **Not tested** | Chromium only; Firefox/WebKit are not installed on the reference host |
| Real touch device / screen reader | **Not tested** | Pointer drag/hover/swipe and announcer behaviour were not exercised on physical hardware or NVDA/TalkBack |
| Screenshot gallery recapture | **Not tested** | `docs/screenshots/` remains the pre-refresh gallery, now labelled as predating D-093/D-094 |

**Interpretation.** The dashboard now uses every user-facing component from both requested
libraries in production flows, with the animation layer exercised in headless Chromium
rather than only vendored. Every checked gate is green and 26 settled states pass axe-core
with 0 violations; the rebuilt bundle is already being served by the running release server
on port 3000. The cost is a larger gzipped JavaScript tree (626.5 KiB total, 361.7 KiB
entry), recorded and accepted with headroom in D-094. Firefox/WebKit, assistive technology,
physical touch devices and a real venue LAN remain open verification items.

---

## 51. Post-1.0.0 "Night Broadcast" dashboard redesign (2026-12-26)

*Not a new stage: owner-requested redesign recorded in D-095. API endpoints, URL filter
contract, mutations, Zod schemas, permissions and test-facing labels were unchanged.*

### What changed

- Replaced the Glisse / Liquid Glass layer with a token-first **Night Broadcast** system:
  carbon and concrete grounds, ruled panels, condensed display type (originally Barlow
  Condensed / IBM Plex Sans / Geist Mono), and a single flat highlight signature
  (originally floodlight lime; superseded by blue in §53).
- Rebuilt shared primitives (buttons, inputs, selects, panels, badges, tables, pagination,
  dialogs, drawers, tabs, dropdowns, tooltips, toasts, skeletons, empty/error states) and
  every route: login, overview broadcast board, alerts, alert detail, sessions, fleet, PC
  detail, inventory, events, audit, settings, administration and 404.
- Added `web/scripts/ui-fixture.mjs` (in-memory contract fixture) and
  `web/scripts/ui-qa.mjs` (Playwright-core + system Chrome + axe-core) covering 13 routes,
  overlays and end-to-end flows; rewrote `docs/UI_REDESIGN.md` and refreshed 72 WebP
  screenshots plus `docs/ui-audit-report.json`.

### Verification

| Check | Result | Evidence |
| --- | --- | --- |
| Web typecheck / lint / test / build / bundle:check | **Passed** | 17 suites / 164 tests; measured bundle then 255.3 / 15.5 / 190.7 KiB gzip |
| Browser QA (Chromium) | **Passed** | 0 axe violations, 0 overflow failures, 0 console/page errors, 24/24 flows |
| Firefox / WebKit / manual screen reader | **Not tested** | Chromium-only automated evidence |

---

## 52. Post-1.0.0 Liquid Glass UI v4 integration (2026-12-26)

*Not a new stage: owner-requested re-adoption of Liquid Glass UI, recorded in D-096.
Supersedes D-095's "no glass" constraint while keeping the Night Broadcast identity.*

### What changed

- Installed the official `liquid-glass.json` registry (42 vendored files under
  `web/src/components/liquid-glass/`) with `@ui-sdk/core` and `@ui-sdk/react`
  `0.1.0-beta.13`.
- Wired all 22 documented controls into live workflows: `GlassButton`, `GlassActionButton`
  with sweep, `GlassTabs`, `GlassTabBar`, `GlassBadge`, `GlassSlideToConfirm`, `GlassCard`,
  `RangeSlider`, `GlassSwitch`, `GlassCheckbox`, `GlassSelect`, `GlassButtonGroup`,
  `GlassDropdownMenu`, `GlassPopover`, `GlassMenu`, `GlassSearch`, `GlassInput`,
  `GlassDialog`, `GlassAccordion`, `GlassToaster` and `GlassDateReel`.
- Fixed cascade-layer ordering (`glass-host`), quiet vendor ink contrast overrides and
  WebGL2-disabled QA determinism; raised bundle ceilings to 640 / 28 / 410 KiB.

### Verification

| Check | Result | Evidence |
| --- | --- | --- |
| Web typecheck / lint / test / build / bundle:check | **Passed** | 17 suites / 164 tests; measured 564.6 / 24.9 / 363.3 KiB gzip |
| Browser QA (Chromium, no WebGL2) | **Passed** | 0 axe violations across 52 route states + 28 overlay states, 0 overflow/console failures, 26/26 flows |
| Real-GPU WebGL2 rendering, Firefox/WebKit, screen reader | **Not tested** | Chromium with `--disable-webgl2` for deterministic QA |

---

## 53. Post-1.0.0 Black & blue + white & blue, ASCII Field, Geist and universal Liquid Glass pass (2026-12-27)

*Not a new stage: owner-requested visual and interaction pass recorded in D-097. No API
contract, permission, database migration, agent or server behaviour changed.*

### What changed

- **Palette:** dark mode is black and electric blue (`#03060d` ground, `#0a101c` surface,
  `#60a5fa` accent/highlight, `#8ac2ff` focus); light mode is white and blue (`#ffffff`
  ground/surface, `#eef4fd` raised surface, `#1d5fd1` accent/highlight). Theme meta colour,
  pre-paint script, favicon, theme test and contrast test updated.
- **Typography:** self-hosted **Geist Variable** for display, numerals and body copy with
  **Geist Mono** for telemetry; IBM Plex Sans, Inter and the dangling Barlow Condensed
  import removed.
- **ASCII Field backdrop:** vendored `AsciiFieldBackground` (Opensource UI, attributed)
  renders behind the desktop sign-in stage and the boot loader with blue cursor wake,
  quiet centre and automatic theme sync; `motion` added for its pointer springs; CSS grid
  backdrops removed.
- **Universal Liquid Glass controls:** `Button`/`LinkButton` rebuilt as glass pills with
  `GlassLayer`/`GlassSwap` variants and sizes; `Select` (every list filter and form
  dialog) renders `GlassSelect` with compact pill triggers and portalled glass lists;
  `Tabs` renders `GlassTabs`; `Switch` wraps the liquid switch; all action menus (account
  menu, Inventory Data/row menus, Sessions row menus) use `GlassDropdownMenu`; Alert
  detail uses `GlassMenu`; Venue server and Audit dates use `GlassPopover` + `GlassDateReel`;
  toasts use `GlassToaster`.
- **Tab-bar lens animation:** the desktop sidebar is a vertical glass track with a
  travelling `GlassLens` selection (`data-glass-option` support added in `glass-lens.tsx`)
  and the mobile dock is a floating glass track with the same lens; `GlassTabs` and
  `GlassTabBar` provide lens motion on page tabs. `setGlassTempo("quick")` set once at
  startup.
- **Dialog popup usability:** Glass select/menu/popover content carries
  `pointer-events-auto` so portalled controls are clickable while a Radix modal sets
  `pointer-events: none` on `<body>`.
- **Tests / QA:** Administration test selects its role through the glass combobox; QA
  harness picks all glass selects through its `pick()` helper; bundle comment records the
  new measured sizes under the existing 640 / 28 / 410 KiB ceilings.

### Verification (final tree)

| Check | Result | Evidence |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **Not tested in this pass** | No Rust source changed; last workspace gate evidence remains §48/§50 |
| `pnpm typecheck` | **Passed** | `tsc -b --pretty false` |
| `pnpm lint` | **Passed** | ESLint 9 type-aware; no disabled rules |
| `pnpm test` | **Passed** | 17 suites, 164 tests (Jest 30 + Testing Library) |
| `pnpm build` | **Passed** | Webpack 5 production build |
| `pnpm bundle:check` | **Passed** | JS 562.7 KiB / 640, CSS 25.5 KiB / 28, entry 378.9 KiB / 410 gzip |
| Browser QA (`ui-qa.mjs`, Chromium, no WebGL2) | **Passed** | 52 route states + 28 overlay states: 0 axe violations, 0 overflow failures, 0 console/page errors, 26/26 flows; 72 screenshots and `docs/ui-audit-report.json` refreshed |
| Software-WebGL2 spot check | **Passed with caveat** | Headless Chromium with SwiftShader confirmed sidebar lens, glass selects/menus/account menu render and operate; software rendering is very slow and logs GPU stall warnings, so real-GPU animation smoothness is **Not tested** |
| ASCII Field backdrop | **Passed** | Visible on desktop login in dark/light and on boot loader; theme-reactive; source attributed in code |
| Real server / PostgreSQL / physical LAN | **Not tested in this pass** | Frontend-only change verified against `web/scripts/ui-fixture.mjs`; production server remains authority |
| Firefox / WebKit, Lighthouse, manual NVDA/TalkBack, physical touch | **Not tested** | Chromium-only automated evidence; manual assistive-technology pass remains open |
| Commercial licence for ASCII Field | **Open item** | Opensource UI describes free use for personal/non-commercial projects with attribution; commercial deployment should confirm separately |

---

## 54. Post-1.0.0 Aceternity-style collapsible sidebar and horizontal-scroll fix (2026-12-27)

*Not a new stage: owner-requested sidebar follow-up to D-097, recorded in D-098. No API,
schema, permission, route, server, database or agent contract changed.*

### What changed

- **Sidebar pattern:** adapted `https://ui.aceternity.com/components/sidebar` for KRIDA's
  shell. The desktop rail is now a clean full-height sidebar with no inset glass track:
  resting at **72 px** with the brand mark and centred icons (group headings collapse to
  hairline dividers, Venue server becomes a round glass status button), expanding to
  **256 px** on hover or keyboard focus over 280 ms with a CSS width transition so labels,
  full Venue server card and blue active pill slide in. Devices without hover keep the
  labelled rail open. The existing mobile drawer reuses the expanded `SidebarPanel`.
- **Glass lens retained:** active selection still uses the blue glass highlight and a
  travelling `GlassLens` (`surface="liquid"`, `data-glass-option` links) without the
  `GlassLayer` track.
- **Scrollbar removed:** rail scroller, drawer panel and aside use `overflow-x: hidden` /
  `overflow: hidden`; clipped labels keep exact accessible names through `aria-label` +
  `title` with `aria-hidden` text.
- **Bundle kept in budget:** the first attempt imported the `motion` component into the
  entry and hit 412.4 KiB against the 410 KiB ceiling; replacing it with a CSS width
  transition restored the entry to **379.5 KiB** gzip (measured JS 563.2 / CSS 25.6 /
  entry 379.5 KiB).
- **QA:** `ui-qa.mjs` adds a sidebar flow in both themes (rest width ≤ 100 px, 0 px
  horizontal overflow, expands ≥ 200 px on hover, navigates to `/alerts`, collapses on
  pointer leave); flow count is now 28/28.

### Verification (final tree)

| Check | Result | Evidence |
| --- | --- | --- |
| `pnpm typecheck` | **Passed** | `tsc -b --pretty false` |
| `pnpm lint` | **Passed** | ESLint 9 type-aware; no disabled rules |
| `pnpm test` | **Passed** | 17 suites, 164 tests (Jest 30 + Testing Library) |
| `pnpm build` | **Passed** | Webpack 5 production build |
| `pnpm bundle:check` | **Passed** | JS 563.2 KiB / 640, CSS 25.6 KiB / 28, entry 379.5 KiB / 410 gzip |
| Browser QA (`ui-qa.mjs`, Chromium, no WebGL2) | **Passed** | 52 route states + 28 overlay states: 0 axe violations, 0 overflow failures, 0 console/page errors, **28/28 flows** (including the sidebar rest/hover/navigate/collapse flow and 0 px rail horizontal overflow); 72 screenshots and `docs/ui-audit-report.json` refreshed |
| Rust workspace / real server / physical hardware | **Not tested in this pass** | Frontend-only change verified against `web/scripts/ui-fixture.mjs`; no Rust source changed |
| Real-GPU WebGL2 smoothness, Firefox/WebKit, manual NVDA/TalkBack, touch-only large display hover path | **Not tested** | Chromium-only automated evidence; `(hover: hover)` fallback path for touch is reviewed in code |
| Commercial licence for ASCII Field | **Open item** | Unchanged from §53 / D-097 |
