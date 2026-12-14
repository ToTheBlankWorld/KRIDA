# KRIDA — Project Status

| Field | Value |
| --- | --- |
| As of | 2026-12-14 |
| Completed stages | **00, 01, 02, 03, 04** |
| In progress | none — Stage 03 is complete except for the items listed in §6.9 |
| Product readiness | Not production-ready. The server works, the agent runs as a Windows service on real hardware, and there is no transport and no dashboard. |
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
| `krida-core` | Complete domain contracts: UUIDv7 identifiers, device identity tiers, event taxonomy and validation, wire DTOs, RBAC permission matrix, error catalogue. Stage 02 added device classification, the inventory model and the presence state machine. 94 unit tests |
| `krida-server` | Axum + sqlx + PostgreSQL. Authentication, RBAC, audit log, fleet read APIs, agent enrolment, heartbeat, idempotent ingestion, three alert rules, offline sweep, health endpoints |
| `krida-agent` | Windows service. `platform::DeviceSource` with a SetupAPI/Configuration Manager implementation and a scripted mock, `inventory::assemble`, `monitor::Monitor`, `presence`, plus `config`, `outbox` (redb), `health`, `logging` and `service`. `platform::service_host` registers and controls the SCM service and grants its directory. 79 unit tests. No transport yet — Stage 05 |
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
`TESTING_STRATEGY.md` §5.3 is **not finished**, so the idle figure is stated with its window rather
than as the required average.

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
| One-hour idle CPU window | **Not tested** | The 95 s window is recorded instead |
| Physical unplug / port change on hardware | **Not tested** | Unchanged from Stage 02; needs a cable on the reference machine |
| The agent refusing to run after a hand-damaged ACL | **Not tested** | The failure path is implemented and logged, but not exercised |
| `redb` file behaviour at the 50 000-event cap | **Not tested** | Space is not reclaimed; the 38 MB figure is arithmetic from the measured record size |
| Bluetooth identity resolution | **Not tested** | Falls back to the instance tier (§7) |

---

## 7. Known limitations

1. **A physical unplug is unverified on hardware.** Notification delivery, the removal decision and the
   return are proven on the reference machine through software device changes (`Remove` deletes the
   node, `Disable` keeps it), but no cable was pulled: a real unplug, a replug into another port and the
   identity behaviour that follows still rest on unit tests (D-021).
2. **No dashboard.** The API is the only interface.
3. **No TLS.** The server listens on plain HTTP. Correct for loopback development, unacceptable on a LAN,
   and the reason the listener defaults to `127.0.0.1`.
4. **Heartbeat latency floor unexplained** (~5 ms; §4.3).
5. **Alert rules are incomplete** — three of the designed set. Severity escalation, repeated-offline
   suppression and notification delivery are not built.
6. **No rate limiting beyond the login throttle.** A per-IP and per-credential limiter is scheduled for
   Stage 11 and is a genuine gap for anything reachable from the LAN.
7. **No request body size cap** on the agent event endpoint beyond the framework default.
8. **Internal peripherals are reported.** A card reader or fingerprint reader on the internal USB bus is
   indistinguishable from a peripheral by bus evidence alone. The dashboard must present classification
   as a classification and let the owner correct it.
9. **Bluetooth identity falls back to the instance tier.** Bluetooth devices are recognised as external
   but are not resolved to their Bluetooth address yet (Stage 03 follow-up).
10. **Single-venue.** The schema has no venue dimension yet; multi-venue is a Stage 12+ question.
11. **CI is still not running on GitHub** — the workflow file needs the `workflow` scope to push. The gate
    has run locally and passed; that is a weaker claim than a green pipeline and is stated as such.
12. **Two dependency advisories are open** (§5.2) and `cargo deny` has not been run against the grown tree.
13. **The agent has no transport.** It monitors and queues, but nothing leaves the machine until Stage 05.
14. **The outbox never shrinks.** `redb` does not return space after eviction, so the file keeps its
    high-water mark until it is deleted. At the default cap that is tens of megabytes on a gaming PC.
15. **Configuration changes are not versioned.** A reload keeps no history of previous values, so a
    mistyped edit that parses is applied and the previous value is gone.
16. **The one-hour idle measurement is not done.** 95 s is enough to catch a runaway loop, not enough to
    characterise a service that runs for a month.
17. **`probe` cannot read the outbox while the service runs.** One process at a time is a `redb`
    property; the CLI reports `outbox_unavailable` rather than an empty queue.

---

## 8. Open items carried forward

| Item | Severity | Target |
| --- | --- | --- |
| TLS termination and venue PKI | High — blocks LAN deployment | 05 |
| Rate limiting on agent and operator routes | High | 11 |
| Request size limits on ingestion | Medium | 11 |
| Agent transport, enrolment and heartbeat wiring | High — the agent cannot deliver events without it | 05 |
| `sqlx` 0.8 → 0.9.1 to clear both advisories | Medium — no reachable path today | 04 follow-up |
| `chrono` unmaintained (RUSTSEC-2026-0543) | Low — no fixed release; migration needs its own decision | 12 |
| Heartbeat latency investigation | Low (capacity is sufficient) | 12 |
| Remaining alert rules | Medium | 06 |
| Physical unplug, replug and port change on hardware | Medium — the software removal path is proven; only a cable is missing | 02 follow-up |
| Bluetooth identity resolution | Low | 03 follow-up |
| One-hour idle CPU measurement | Low | 12 |
| Outbox compaction or a documented high-water budget | Low | 12 |
| CI on GitHub | Medium | as soon as credentials allow |
| `cargo deny check` after dependency growth | Medium | next gate |

---

## 9. Next recommended task

**Stage 05 — Secure Agent Transport and Provisioning.** The server half of enrolment, heartbeat and
idempotent ingestion already exists and is tested (§4); the agent now has everything it needs to call
them: a durable queue, a configuration file, credentials storage to come, and a supervisor that
restarts it. Stage 05 connects the two halves over TLS with venue CA pinning, which is also the item
that makes a LAN deployment possible at all.

A physical unplug remains the only hardware gap in the detection engine: `Remove` and `Disable` both
exercise the notification and the decision, so one cable pulling a device out of the reference machine
would close the last two **Not tested** lines.

---

## 10. How this document is maintained

Updated at the end of every stage, before the stage report is written. A claim appears here only after
the corresponding check has actually run. When a claim can no longer be reproduced, it is removed or
downgraded rather than left standing.
