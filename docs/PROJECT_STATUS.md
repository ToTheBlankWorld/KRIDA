# KRIDA — Project Status

| Field | Value |
| --- | --- |
| As of | 2026-12-14 |
| Completed stages | **00, 01, 02, 04** |
| In progress | none — Stage 03 is next and has not started |
| Product readiness | Not production-ready. The server works and the device detection engine runs on real hardware; there is no service host, no transport and no dashboard. |
| Latest commit | run `git log -1 --format="%h %s"` — this line is not kept in sync |
| Repository | https://github.com/ToTheBlankWorld/KRIDA |

---

## 1. Stage progress

| Stage | Name | Status | Notes |
| --- | --- | --- | --- |
| 00 | Repository and Engineering Foundation | **Complete** | §3 |
| 01 | Shared Foundation and Domain Contracts | **Complete** | `krida-core`: identities, devices, events, protocol, RBAC, errors |
| 02 | Windows Device Detection Engine | **Complete** with stated limitations | Detection engine only — no service host. §5 |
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
| `krida-core` | Complete domain contracts: UUIDv7 identifiers, device identity tiers, event taxonomy and validation, wire DTOs, RBAC permission matrix, error catalogue. Stage 02 added device classification, the inventory model and the presence state machine. 93 unit tests |
| `krida-server` | Axum + sqlx + PostgreSQL. Authentication, RBAC, audit log, fleet read APIs, agent enrolment, heartbeat, idempotent ingestion, three alert rules, offline sweep, health endpoints |
| `krida-agent` | **Detection engine only.** `platform::DeviceSource` with a SetupAPI/Configuration Manager implementation and a scripted mock, `inventory::assemble`, `monitor::Monitor` (Windows-free). No service host, no outbox, no transport — Stage 03 |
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
| Dependency advisories | `cargo audit` | **Passed at the time** — 0 vulnerabilities. The advisory database has since gained two entries that reach `Cargo.lock` but not the compiled graph; current state in §5.2 |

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

### 5.2 Dependency advisories — gate failed, not waived

`cargo audit` (cargo-audit 0.23.0) reports two vulnerabilities and one `unmaintained` warning:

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
reachability analysis above, and the item is carried in §7.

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

## 6. Known limitations

1. **No service host.** The detection engine runs as a library and as the probe example. There is no
   Windows service, no start/stop lifecycle and no crash recovery — Stage 03.
2. **A physical unplug is unverified on hardware.** Notification delivery, the removal decision and the
   return are proven on the reference machine through software device changes (`Remove` deletes the
   node, `Disable` keeps it), but no cable was pulled: a real unplug, a replug into another port and the
   identity behaviour that follows still rest on unit tests (D-021).
3. **No dashboard.** The API is the only interface.
4. **No TLS.** The server listens on plain HTTP. Correct for loopback development, unacceptable on a LAN,
   and the reason the listener defaults to `127.0.0.1`.
5. **Heartbeat latency floor unexplained** (~5 ms; §4.3).
6. **Alert rules are incomplete** — three of the designed set. Severity escalation, repeated-offline
   suppression and notification delivery are not built.
7. **No rate limiting beyond the login throttle.** A per-IP and per-credential limiter is scheduled for
   Stage 11 and is a genuine gap for anything reachable from the LAN.
8. **No request body size cap** on the agent event endpoint beyond the framework default.
9. **Internal peripherals are reported.** A card reader or fingerprint reader on the internal USB bus is
   indistinguishable from a peripheral by bus evidence alone. The dashboard must present classification
   as a classification and let the owner correct it.
10. **Bluetooth identity falls back to the instance tier.** Bluetooth devices are recognised as external
    but are not resolved to their Bluetooth address yet (Stage 03).
11. **Presence timings are compile-time constants** exposed through `PresenceTiming`; nothing reads them
    from configuration yet (Stage 03).
12. **Single-venue.** The schema has no venue dimension yet; multi-venue is a Stage 12+ question.
13. **CI is still not running on GitHub** — the workflow file needs the `workflow` scope to push. The gate
    has run locally and passed; that is a weaker claim than a green pipeline and is stated as such.
14. **Two dependency advisories are open** (§5.2) and `cargo deny` has not been run against the grown tree.

---

## 7. Open items carried forward

| Item | Severity | Target |
| --- | --- | --- |
| TLS termination and venue PKI | High — blocks LAN deployment | 05 |
| Rate limiting on agent and operator routes | High | 11 |
| Request size limits on ingestion | Medium | 11 |
| `sqlx` 0.8 → 0.9.1 to clear both advisories | Medium — no reachable path today | 04 follow-up |
| `chrono` unmaintained (RUSTSEC-2026-0543) | Low — no fixed release; migration needs its own decision | 12 |
| Heartbeat latency investigation | Low (capacity is sufficient) | 12 |
| Remaining alert rules | Medium | 06 |
| Physical unplug, replug and port change on hardware | Medium — the software removal path is proven; only a cable is missing | 02 follow-up |
| Bluetooth identity resolution | Low | 03 |
| Presence timings from configuration | Low | 03 |
| CI on GitHub | Medium | as soon as credentials allow |
| `cargo deny check` after dependency growth | Medium | next gate |

---

## 8. Next recommended task

**Stage 03 — Windows Client Agent Service.** The detection engine exists and is exercised on real
hardware; what is missing is the container around it: a service entry point with a correct lifecycle,
the outbox, graceful shutdown that closes a session instead of alarming, and the configuration surface
for the presence timings. Everything in Stage 03 already has a tested engine underneath it.

A physical unplug is now the only hardware gap: `Remove` and `Disable` both exercise the notification
and the decision, so one cable pulling a device out of the reference machine would close the last two
**Not tested** lines.

---

## 9. How this document is maintained

Updated at the end of every stage, before the stage report is written. A claim appears here only after
the corresponding check has actually run. When a claim can no longer be reproduced, it is removed or
downgraded rather than left standing.
