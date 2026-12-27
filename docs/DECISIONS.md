
---

## D-014: A single JSON error contract, enforced by a custom extractor

**Status:** Accepted · **Stage:** 04

**Context.** Axum's built-in `Json` extractor answers a malformed body with a plain-text 422 that
names the Rust type it was trying to build (`Failed to deserialize the JSON body into the target
type: RegisterRequest`). That is a different content type and a different shape from every other
failure the API produces, and it discloses internal type names to an unauthenticated caller.

**Decision.** Every handler that reads a body takes `JsonBody<T>` (`src/extract.rs`) instead. It
maps each `JsonRejection` onto the standard `ApiError` envelope with a stable code —
`malformed_payload`, `missing_content_type` or `invalid_request` — and a message that describes
the problem without describing the implementation.

**Consequences.**

- *Positive*: one contract; clients can branch on `code`; no internal type names leave the server.
- *Negative*: one more wrapper to remember when adding a handler. The compiler enforces it as soon
  as the handler signature is written, and the smoke script asserts it.

---

## D-015: Agent credential lookup is indexed, and liveness is written once per accepted request

**Status:** Accepted · **Stage:** 04

**Context.** Two defects were found by load testing rather than by reading the code.

1. `pcs.credential_hash` had no index. Authentication runs on every agent request, so each
   heartbeat performed a sequential scan of the fleet table. The cost grows with the fleet, which
   is the worst possible shape for a query on the hot path.
2. The `AgentAuth` extractor refreshed `last_seen_at` before the handler validated the body. A
   malformed or rejected request therefore counted as proof of life. Disconnected PCs could be
   held online by a client that never sent anything valid, and every rejected request cost a
   database write — the cheapest kind of denial of service.

**Decision.**

- `0002_credential_lookup.sql` adds `pcs_credential_hash_key` (unique, because a digest identifies
  exactly one PC) and a partial index on `last_seen_at` for online rows, which is the only set the
  offline sweep examines.
- The extractor resolves the credential with `find_agent_credential` (extended by D-069 to include the
  credential issue time), which performs no writes. Liveness is written by the handler, after
  validation, once per accepted request.

**Consequences.**

- *Positive*: authentication is an index lookup; rejected traffic cannot extend liveness; the
  sweep index keeps the offline transition proportional to the fleet, not to history.
- *Negative*: liveness semantics now live in handlers rather than in one place. Each agent handler
  has a test that a rejected request does not refresh `last_seen_at`.

---

## D-016: Integration tests run against real PostgreSQL, one schema per test

**Status:** Accepted · **Stage:** 04

**Context.** SQL is checked at runtime (D-006), so a unit test cannot prove that a statement is
even syntactically valid against the schema, let alone that a constraint or trigger behaves as
designed. Mocks prove only that the mock agrees with itself.

**Decision.** Tests gated behind the `integration` feature connect using
`KRIDA_TEST_DATABASE_URL`, create a schema named after a fresh UUID, run the migrations into it via
`options=-c search_path=...`, and drop the schema on completion. Without the variable the tests
skip rather than fail, so a developer without Docker is not blocked, and CI sets the variable so the
tests always run where it matters.

**Consequences.**

- *Positive*: constraints, triggers and the append-only audit rule are exercised for real; tests
  run in parallel without interfering; nothing is left behind in the database.
- *Negative*: the suite needs a database to be meaningful. Skipping was originally silent, which
  made a run that proved nothing indistinguishable from one that proved everything; each affected
  binary now prints an explicit `skipped: ...` line.

---

## D-017: The login lockout has a growing, capped backoff

**Status:** Accepted · **Stage:** 04

**Context.** The throttle blocked an email for a fixed 15-minute window after five failures. A
fixed window is a fixed budget: an attacker who waits it out gets five more guesses, forever, and
the only cost of a wrong guess is patience. Meanwhile the honest operator who mistyped their
password five times waits the same 15 minutes and then gets five more.

**Decision.** The first lockout is one window. Each further refused attempt past the budget doubles
it — 15, 30, 60 minutes — and it is held at a one-hour cap. The check happens before the password
is verified, so holding a locked account down costs the attacker an attempt rather than extending
their own lock.

**Why a cap, when a cap is what an attacker exploits.** The counter lives in memory and a restart
clears it. That means the cap is not the attacker's limit — restarting the server already is. What
the cap protects is the operator: an uncapped backoff on an in-memory counter can lock a venue
owner out for a day with no recovery the software tells them about. Persisting the counter instead
would make a hostile LAN able to lock the owner out at will, which is a worse failure than a slow
guess rate.

**Consequences.**

- *Positive*: guessing becomes costlier than the value of a guess; the operator's worst case is
  measurable in one hour; unit tests pin the doubling, the cap and the interaction with pruning.
- *Negative*: a second consecutive lockout is long enough to disrupt a legitimate operator who is
  genuinely unsure of their password. This is a deliberate trade and is listed as a limitation.

---

## D-018: The USB serial number is read from the instance identifier, and port-derived segments are rejected

**Status:** Accepted · **Stage:** 02

**Context.** Identity needs the strongest evidence available, and a USB serial is the only evidence
that survives a move to another port. Windows exposes it in two places: inside the device instance
identifier (`USB\VID_046D&PID_C547\4F2A9C11`) and as the `DEVPKEY_Device_SerialNumber` property.
The instance identifier also carries a port-derived segment in the same position
(`USB\VID_413C&PID_301A\5&3B4F6E9B&0&6`), which is what an earlier draft would have taken for a
serial.

**Decision.** `serial_from_instance_id` reads the third segment of a `USB\…` instance identifier and
rejects anything that is not plausibly a manufacturer serial: the Windows location form (contains `&`
and `-`/hex groups), all-zero runs, known placeholder strings (`ToBeFilledByOEM`, `Default string`,
`0123456789ABCDEF`, …), and values shorter than four characters. The property-store route is not
used: for USB devices the descriptor string is the same one Windows embedded in the instance
identifier, so reading it again adds a second API path and a second failure mode for no new evidence.

**Consequences.**

- *Positive*: a device with a real serial keeps its key across ports; a device with the location form
  in that position falls to the topology tier instead of being handed a key that changes every time
  it is moved; the rule is a pure function with tests for both shapes.
- *Negative*: a manufacturer whose serial is genuinely short or contains an `&` is treated as having
  none. That produces a lower-confidence key, never a wrong one, and the tier is reported with the
  key so the UI can say so.

---

## D-019: A device is inventory only if it sits on a bus that leaves the machine

**Status:** Accepted · **Stage:** 02

**Context.** The first run of the probe on a real workstation reported 120 "peripherals" for a PC
with four things plugged in. The extra rows were ACPI firmware devices, the onboard audio codec,
software-enumerated audio endpoints, PCI root ports, root hubs, and — most tellingly — remote-desktop
redirection hubs (`UMB\…`) that Windows creates for a disconnected RDP session. Every one of them
classifies plausibly: a redirected hub is `USB`, a print queue is a device.

**Decision.** `assemble` drops a node when its enumerator is a known infrastructure enumerator
(`ACPI`, `PCI`, `ROOT`, `SCSI`, `STORAGE`, `SWD`, `HDAUDIO`, `DISPLAY`, `UMB`, …), when it is a root
hub or host controller, **or** when no ancestor in its parent chain sits on an external bus (USB,
Bluetooth, SD, IEEE 1394, WPD, USB printing). A hub's downstream device carries its own identifiers
and stays; a composite device's interface children are folded into their parent instead (§6.3).

**Consequences.**

- *Positive*: the inventory is what somebody can pick up — 4 rows on the reference machine instead of
  120 — and a rule that starts dropping real peripherals is visible because the examined and dropped
  counts are reported separately.
- *Negative*: a USB device soldered to the board (the internal card reader on the reference machine)
  is reported, because the bus alone cannot tell it from a peripheral. The owner can correct the
  classification; the dashboard is required to show it as a classification, not as ground truth.

---

## D-020: An announced removal and a silent disappearance are different evidence and get different timings

**Status:** Accepted · **Stage:** 02

**Context.** Two ways a device can stop being present: Windows says it left
(`DEVICEINSTANCEREMOVED`), or it is simply absent from the next enumeration and no notification
arrived. Treating them alike produces one of two failures. Use the short debounce for both and a
single missed enumeration becomes a theft alert; use the long one for both and a real unplug is
reported fifteen seconds late while the customer is already at the door.

**Decision.** The tracker records *why* a removal is in progress. A device Windows announced leaving
must stay away for `REMOVAL_SETTLE` (3 s) - longer than a driver restart, shorter than a person
closing a session. A device that merely stopped appearing gets `SILENT_DISAPPEARANCE_GRACE` (15 s).
An arrival must be stable for `ARRIVAL_SETTLE` (2 s). A device that comes back while its removal is
still being waited out cancels it and **nothing is announced**, because nothing was announced when it
left. A device that comes back after its removal was announced is a new arrival and goes through
`ARRIVAL_SETTLE` like any other.

**Why there is no separate verification window.** An earlier draft had a fourth duration: a device
that returned within ten seconds of a reported removal was announced as returned, and one that
returned sooner was treated as a hiccup. Two problems. First, the silent path could emit an arrival
for a device whose departure was never announced, which is a fact the dashboard cannot hold without
contradicting itself. Second, the outcome a verification window is for - not alarming on a reseated
cable, resolving an alert when the device comes back - is a policy decision, and the agent's job is
to report what it observed. The server already has the event history to correlate a return with a
recent removal (Stage 06); a constant here would only have pre-empted that decision with a delay.

**Consequences.**

- *Positive*: ordinary driver restarts and quick replugs are silent; a missed notification degrades
  into a delayed removal rather than a permanent blind spot; every announcement corresponds to an
  observation, so the event stream never says "arrived" without a preceding "removed"; the whole rule
  set is a pure function of (events, instant) and is tested without sleeping.
- *Negative*: three durations to reason about, and the silent path can be up to 15 s late. Both are
  configuration (`PresenceTiming`) and both are stated in the report rather than discovered in
  production.

---

## D-021: The hardware notification path is verified by a supervised device removal, not by a cable

**Status:** Accepted · **Stage:** 02

**Context.** The stage requires hardware evidence for the notification path, and the reference
workstation is administered remotely over Tailscale. Nobody can plug a device during an eight-second
window, and "verified later" is not a verification.

**Decision.** `scripts/smoke/device-notification-probe.ps1` changes the device tree from software
while the probe is watching: `Disable` (disable/re-enable), `Restart` (driver restart) or `Remove`
(`pnputil /remove-device` then `/scan-devices`). It refuses keyboard, mouse, HID, network, display
and system classes, restores the device afterwards, verifies the device is back, and asserts that a
notification arrived and that the probe's post-notification inventory diffed against the "before"
list. The inventory comparison is only judged when a removal notification was delivered, because
without one the probe never re-enumerates and the comparison would be evidence of nothing. Its output
is recorded verbatim.

**Consequences.**

- *Positive*: notification delivery and the wake-up path are proven on the real machine, without
  physical access and without risking the input or network path. The inventory diff is asserted by
  the script and is proven on the mock, so the first run that receives a removal notification will
  produce a real measurement rather than a new script.
- *Negative*, and recorded as a limitation: on the reference machine none of the three methods
  produced a `DEVICEINSTANCEREMOVED` notification - only start/enumerated - so the *removal*
  notification path and the physical unplug classification remain unverified on hardware and need a
  cable. The script says so in its output instead of passing, and the state machine that consumes a
  removal is covered by unit tests independently.

## D-022: Two notification filters are registered, because the device-instance filter never reports a removal here

**Status:** Accepted - **Stage:** 02

**Context.** The agent subscribed to `CM_NOTIFY_FILTER_TYPE_DEVICEINSTANCE` with
`CM_NOTIFY_FILTER_FLAG_ALL_DEVICE_INSTANCES` and treated `DEVICEINSTANCEREMOVED` as its removal
signal. On the reference machine that signal never arrived. A diagnostic build that logged every
Configuration Manager callback for 240 s, across `pnputil /disable-device`,
`pnputil /remove-device` and a driver restart, saw only action 7 (`DEVICEINSTANCEENUMERATED`) and
action 8 (`DEVICEINSTANCESTARTED`) - including for the device that had just been removed. Two
hypotheses fit: the driver does not raise the removal action for these operations, or the filter
does not deliver it. Either way, an agent that only listens to that filter has no removal signal on
this hardware, and would fall back to the fifteen-second silent grace for a device the operator had
already taken.

**Decision.** Register a second subscription, `CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE` with
`CM_NOTIFY_FILTER_FLAG_ALL_INTERFACE_CLASSES`, and map `DEVICEINTERFACEARRIVAL` to arrival and
`DEVICEINTERFACEREMOVAL` to removal. An interface notification carries a symbolic link
(`\\?\USB#VID_0BDA&PID_0328#2820…#{class}`) rather than an instance identifier, so it is normalised
to the instance form the inventory stores. Interface notifications are accepted only for external
bus enumerators; a software device or a display adapter changing interface says nothing about a
peripheral and would only add noise. Both registrations feed one bounded queue, so the rest of the
agent sees one stream. All interface classes are registered rather than a list of class GUIDs,
because the class differs per device type and a venue PC must not lose a removal to a vendor-defined
class nobody enumerated.

**Consequences.**

- *Positive*: removal notifications now reach the agent on the reference machine for
  `pnputil /disable-device` and `pnputil /remove-device` (probe output in `PROJECT_STATUS.md`
  §5.4), so the notified path is exercised on hardware rather than only in tests. A disabled device
  is still enumerated, so the monitor cancels the pending removal at the next snapshot and announces
  nothing - the operator disabled a device, they did not lose it.
- *Negative*: interface notifications arrive per interface, so one device can produce several
  notifications for one physical change (a composite device has an interface for the device and one
  per function). They are hints; the tracker's settle windows and the snapshot decide, so duplicates
  cost a dictionary lookup and nothing else. Two registrations are also two handles to close, so
  `Notifier` owns a list and closes each one on drop.
- *Not proven*: the same callbacks on other hardware. The interface filter is the documented general
  mechanism, and the device-instance filter is kept precisely because a machine where it does report
  removals loses nothing by having both.

---

## D-023: The agent's durable queue is `redb`, not SQLite

**Status:** Accepted · **Stage:** 03

**Context.** The roadmap specified `rusqlite` with the bundled SQLite feature for the outbox. When the
Stage 03 quality gate ran `cargo audit` on that dependency graph it reported **RUSTSEC-2026-0459**
against `libsqlite3-sys`, the C binding every SQLite crate in the workspace would share. The same crate
also claims the `links = "sqlite3"` slot, so no second SQLite user can ever be added: enabling sqlx's
SQLite feature later would have failed the build, not merely duplicated a dependency.

The outbox needs very little from a store. It appends one record, reads a bounded range in order,
deletes a range, and must survive `TerminateProcess`. It never needs SQL, joins, ad-hoc queries or a
query planner.

**Decision.** Use `redb` 2.6.4: a pure-Rust, single-file, ACID, MVCC key-value store with no C
dependency, no `links` declaration and no advisory against it. The queue is keyed by a monotonically
increasing sequence number so insertion order is read order, and every enqueue is its own committed
transaction.

**Consequences.**

- *Positive*: no C toolchain in the build, no advisory in the lockfile for the agent's store, and no
  conflict with `sqlx` in the server crate. The measured commit cost is **2.59 ms per event**
  (10 000 events in 25 919 ms on the reference machine, `outbox_write_throughput`), which at the
  expected rate of a handful of device events per minute is nothing.
- *Negative*: `redb` does not hand space back to the filesystem after a delete, so the file grows to
  a high-water mark and stays there — at the 50 000-event cap and 765 bytes per event that is roughly
  38 MB. (Post-1.0.0: the runtime now compacts the file at startup and hourly when it is mostly free
  space; D-070.) A file that must be opened by one process at a time also means `probe` cannot read the
  outbox while the service holds it; the CLI reports `outbox_unavailable` with the reason instead of
  pretending the queue is empty.
- *Revisit if*: a later stage needs a queryable local store. At that point the right answer is a
  second store, not turning this one into a database.
- *Post-1.0.0 note:* the `libsqlite3-sys` advisory that motivated the original choice was
  cleared by the sqlx 0.9.1 upgrade (D-079, §35). The decision stands on `redb`'s pure-Rust,
  single-file, no-C-link properties rather than on the advisory.

---

## D-024: The agent is configured by TOML, validated on load and written atomically

**Status:** Accepted · **Stage:** 03

**Context.** Someone at the venue — not necessarily a developer — has to be able to read and adjust
the agent's timings on a machine that may have no editor beyond Notepad. A JSON configuration has no
comments and punishes a missing comma in a way that is hard to diagnose in the field. The
configuration also decides where the agent writes, which makes it an attack surface: a tampered file
must not be able to redirect the outbox or the logs.

**Decision.** `%ProgramData%\KRIDA\agent.toml`, parsed with `toml` into a typed `Config`. Every section
is `#[serde(deny_unknown_fields)]` and defaulted, so a typo is a parse error rather than a setting that
is silently ignored. `data_dir` is required, must be absolute, must sit below a drive root and may not
contain a `..` component; `logging.directory` must resolve inside `data_dir`. Every numeric value has a
documented range and is range-checked. On first start the shipped example
(`crates/krida-agent/agent.toml.example`) is written through a temporary file in the same directory
followed by `fs::rename`, so a reader never observes a half-written file. A test parses the shipped
example, so it cannot drift out of date.

**Consequences.**

- *Positive*: one human-editable file with comments and a stated range per value; a hand edit cannot
  move the agent's state outside its own data directory; the atomic write also backs `health.json`.
- *Negative*: TOML is a smaller ecosystem than JSON in Rust, and every new field must carry a default
  or existing installations fail to parse. That cost is paid once per field and is the reason the
  example file is a test rather than documentation.

---

## D-025: The agent is one synchronous loop, not a Tokio runtime

**Status:** Accepted · **Stage:** 03

**Context.** The architecture originally gave the agent a two-worker Tokio runtime for sampling,
timers and (from Stage 05) the transport worker. Stage 03 had to build the loop, and the loop's work
turned out to be: drain a bounded channel of notifications, decide presence, enqueue events, sample the
host, check the configuration. All of it is CPU-bound and short; none of it waits on a socket yet.

**Decision.** Run one synchronous loop on the main thread with a 250 ms tick, sleeping in 50 ms slices
so a stop control is honoured promptly. No Tokio runtime, no async executor, no timer wheel in
`krida-agent`. Network work in Stage 05 gets its own thread with blocking I/O and a bounded queue,
which is what a service that must also run on a gaming PC actually needs.

**Consequences.**

- *Positive*: one owner of all mutable state, so there is no lock ordering to reason about and no
  async cancellation to leak a half-applied update. Idle cost measured at **0.54 % of one core** over
  95 s, 18.6 MiB working set. The stage report can state exactly which thread does what.
- *Negative*: the loop must never block for long — a slow disk write delays device handling by the same
  amount. The bound is enforced by keeping every step on the loop small and by pushing anything that
  can block onto its own thread.
- *Open*: the transport worker in Stage 05 adds a second thread and a queue; the rule that no blocking
  call returns to the loop still has to be held there.

---

## D-026: Reload applies what can be applied live and refuses what cannot

**Status:** Accepted · **Stage:** 03

**Context.** Re-reading the configuration on a schedule is cheap and useful: a technician can turn the
log level up to `debug` to diagnose a machine without stopping the monitoring. But two values are
structural. Changing `data_dir` while running would orphan the open outbox, and changing
`logging.directory` would split one day's log across two files with no record of the seam.

**Decision.** Presence timings, outbox limits, health interval, disk warning threshold and log level
apply on the next reload. A change to `data_dir` or `logging.directory` is logged as a warning naming
the requested and current value, and ignored until the service restarts. A file that fails to parse is
logged with the parse error and the running configuration stays in force. Nothing is ever
half-applied.

**Consequences.**

- *Positive*: no configuration edit can take a monitoring agent offline or silently lose queued
  events. Both refusals are verified live (`scripts/smoke/console-lifecycle.ps1`) rather than asserted
  in prose.
- *Negative*: a technician who changes `data_dir` sees no effect and must read the log to learn why.
  The warning is explicit and names both paths precisely because that is the failure mode.
- *Not*: there is no configuration versioning and no history of previous values. If the reload turns
  out to be misused in the field, the next step is a `config_history` file, not a different policy.

---

## D-027: The outbox never evicts a security event; it reports an overflow instead

**Status:** Accepted · **Stage:** 03

**Context.** A bounded queue must drop something when it is full, and the roadmap already said the
oldest low-value telemetry goes first. The risk is the case where the queue is full of the events that
matter: an agent that has been offline for a month while the venue ran normally is holding
disconnections, not heartbeats, and dropping the oldest of those would erase exactly the evidence
someone would later ask about.

**Decision.** `is_security_event` marks `DeviceDisconnected` and `UnknownDevice` as non-evictable. The
capacity check walks the queue oldest-first, evicts only low-value telemetry, and if it is still over
the cap afterwards it sets `overflowed` on the health sample. The condition clears on the next sample
once the operator raises `outbox.max_events` or the queue drains. Age-based purge applies the same
rule.

**Consequences.**

- *Positive*: an agent can be at its cap and honest about it, instead of quietly losing the two event
  kinds the product exists to deliver. The evidence survives a month offline.
- *Negative*: a venue with a permanently full queue of removals grows without bound until an operator
  acts. That is the intended trade: unbounded growth of security evidence is preferable to silent
  loss, and the health file makes the condition visible to the dashboard in Stage 07.
- *Verified*: unit tests cover eviction order, the protected class surviving the cap, and the overflow
  flag when nothing else is left.

---

## D-028: Logs are written synchronously, through a redaction filter

**Status:** Accepted · **Stage:** 03

**Context.** The usual structured-logging setup for a Rust service is `tracing_subscriber` with a
non-blocking writer and a `WorkerGuard`. That trades a bounded queue and a background thread for the
possibility that the last records before a crash are still in the queue. In an agent whose whole
purpose is to be evidence after an incident, the last lines before a crash are the ones worth keeping.
The other obligation is T-18: a log must never contain a secret, and the credential the agent will
hold from Stage 05 is the obvious candidate for an accidental `?credential` in a debug record.

**Decision.** A custom `tracing` writer that formats the record, runs `logging::redact` over the
rendered line, and appends it to a daily file, written synchronously on the calling thread. Rotation
keeps `logging.max_files` daily files and deletes the oldest. Redaction covers `password`, `passwd`,
`secret`, `token`, `authorization`, `api_key` and `credential`, in `key=value`, `key: value` and
`"key": "value"` forms, replacing the value with `[redacted]`.

**Consequences.**

- *Positive*: a `kill -9`/`taskkill /F` loses nothing that was already logged, and every record passes
  the filter on the way to the file rather than relying on every call site to be careful. The
  redaction tests include a JSON-shaped token and a URL with a query string.
- *Negative*: a log write is a filesystem write on the monitoring loop, so a slow disk delays device
  handling. Records are small and the volume is low; the measurement that matters is the idle CPU
  figure in D-025, which includes the health and log writes.
- *Not proven*: redaction is a lexical filter, not a guarantee. It catches secret-shaped assignments;
  it cannot catch a secret written as a bare word. Stage 11 repeats the review, including the server's
  logs.

---

## D-029: The service runs as `LocalService` and is granted its own directory at install

**Status:** Accepted · **Stage:** 03

**Context.** A monitoring agent that runs as `LocalSystem` on every gaming PC in a venue is a
privilege-escalation path waiting to be used: anything injected into that process owns the machine. The
agent needs to read device properties and write four files. SetupAPI enumeration and
`CM_Register_Notification` need no administrative rights, so the monitoring loop can run as an
unprivileged account; only registration and unregistration need elevation.

**Decision.** Install registers the service under `NT AUTHORITY\LocalService`. Because
`%ProgramData%\KRIDA` is not writable by that account by default, `install` grants
`*S-1-5-19:(OI)(CI)M` (LocalService, inherited to everything the agent creates) and
`Administrators:(OI)(CI)F`, and nothing else — no `Everyone`, no `Users` write ACE. `install` and
`uninstall` refuse to run without elevation. `icacls` output is captured and only its stderr is shown
on failure.

**Consequences.**

- *Positive*: a compromise of the agent yields a service account, not the machine. The outbox and logs
  are unreadable and unwritable by an ordinary user logged on to the PC, which is the property the
  outbox needs to be evidence.
- *Negative*: the ACL is granted by our installer and not by the operating system, so an administrator
  who repairs the directory by hand can break the agent. The failure is loud (the service stops with a
  recorded start-up failure) rather than silent.
- *Verified*: `Win32_Service.StartName` is `NT AUTHORITY\LocalService` after a real install and the
  effective ACL is captured in `PROJECT_STATUS.md` §6.3.

---

## D-030: The workspace MSRV is 1.88, and `time` is pinned to a patched release

**Status:** Accepted · **Stage:** 03

**Context.** The Stage 03 quality gate reported **RUSTSEC-2026-0009** against `time` 0.3.36, which the
`cookie` and `simple_asn1` paths pull in through the server's dependency graph. `cargo audit` has no
notion of a "later stage"; a vulnerable transitive crate is a failing gate now. Clearing it required a
`time` release that also raised its own MSRV above the workspace's declared 1.85.

**Decision.** Pin `time` to 0.3.55 and declare `rust-version = "1.88"` for the workspace, with the
toolchain still pinned in `rust-toolchain.toml`. The pin exists to hold the patched version until the
crates that depend on `time` accept it themselves; it is a version constraint, not a fork.

**Consequences.**

- *Positive*: RUSTSEC-2026-0009 is cleared and the advisory list in `SECURITY.md` §5.4.1 is shorter by
  one entry for a real reason. The declared MSRV now matches what the lockfile actually needs, so a
  contributor on 1.85 gets a clear message instead of a confusing generic-bound error.
- *Negative*: the workspace requires a toolchain newer than some distributions ship. The reference
  environment and CI both install the pinned toolchain, so this costs nothing in practice, but it is a
  real constraint on a contributor with a fixed environment.
- *Still open at Stage 03:* `cargo audit` remained **failed** for `libsqlite3-sys` (RUSTSEC-2026-0459) and `rsa`
  (RUSTSEC-2023-0071) in the **server's** graph. Those are fixed by the sqlx upgrade deferred to a
  Stage 04 follow-up (`SECURITY.md` §5.4.1). This decision does not touch them and does not claim to.
- *Post-1.0.0 update (D-079, §35):* the sqlx 0.9.1 upgrade cleared both advisories and raised the
  workspace MSRV from 1.88 to 1.94; the pinned toolchain is unchanged.

---

## D-031: The service's restart policy is configured through the SCM and read back

**Status:** Accepted · **Stage:** 03

**Context.** T-04 is "the customer stops the agent to hide a theft". Stopping it from the Services
console requires an administrator, but a crash or a failed start needs no adversary at all — and a
monitoring agent that stays down after one bad start is indistinguishable, from the server's point of
view, from one that was deliberately killed. The SCM's failure actions are the mechanism that makes
the difference.

**Decision.** `install` writes three `SC_ACTION_RESTART` actions with delays of 5 s, 30 s and 60 s, a
24-hour reset period, and sets `fFailureActionsOnNonCrashFailures` so a start-up failure that reports a
non-zero exit code is retried too. It then **reads the actions back** and fails the install if no
restart action survived. The registration is also `Automatic`, so a reboot restarts monitoring without
an operator.

**Consequences.**

- *Positive*: a configuration call that returns success but does not stick — which the SCM can do when
  the caller lacks `SERVICE_CHANGE_CONFIG` — turns into a failed install instead of a service that
  looks protected and is not. Three widening delays cover a transient fault without turning a broken
  configuration into a tight restart loop.
- *Negative*: a genuinely broken installation now restarts three times and then stays down until an
  administrator intervenes. That is the intended behaviour: a crash loop on a gaming PC would be
  worse than a stopped service plus an `agent_unresponsive` alert (Stage 06).
- *Access mask, measured.* The first version of this code asked `CreateServiceW` for
  `SERVICE_CHANGE_CONFIG | SERVICE_QUERY_STATUS` and the write failed with **ERROR_ACCESS_DENIED**.
  `sc.exe failure` succeeded against the same registration, so the parameters were fine and the handle
  was the problem. A probe against the same service narrowed it to one right: with
  `SERVICE_CHANGE_CONFIG` alone the call is refused, with `SERVICE_CHANGE_CONFIG | SERVICE_START` it
  succeeds. The SCM checks that the caller could start the service, because that is the action it is
  being asked to perform. `SERVICE_QUERY_CONFIG` is also requested, because the read-back needs it.
  Had the read-back not been there, this would have been a service that looked configured and was not.
- *Verified on hardware.* After `taskkill /F` the SCM restarted the service with a **new process id**
  after the 5 s delay, and the restarted process logged "no clean-shutdown marker: the previous run
  did not end in an orderly way" — the two halves of the crash story in one run
  (`PROJECT_STATUS.md` §6.2).
- *Uninstall lesson.* Deleting a service does not stop it: the SCM only marks the registration for
  deletion and the agent keeps running. `uninstall` therefore stops the service and polls for
  `STOPPED` before deleting, and a stop request that arrives while the service is still starting is
  retried rather than ignored. Returning success while a live agent remains would be the worst
  possible report.

---

## D-032: The venue issues its own CA and the agent trusts nothing else

**Status:** Accepted · **Stage:** 05

**Context.** A venue is a LAN, usually with no DNS name, no public certificate and no administrator
who can operate Let's Encrypt. The agent only ever talks to one server, so public trust is not merely
unnecessary — it is the wrong shape. If the agent trusts the Windows store, any CA that the store
trusts can impersonate the venue server to it, and a stolen agent credential handed to
`https://krida.example` is then readable by whoever owns the certificate. The threat this must stop is
on-path on the venue LAN (T-05) and a redirection of the agent to an attacker's server.

**Decision.** `krida-server init <dir>` generates a venue CA (`venue-ca.pem` / `venue-ca.key`, 10-year
validity) and a server leaf signed by it, valid for the names in `KRIDA_TLS_NAMES`. The default is
`localhost` alone, which is right for a development machine and wrong for a venue, so a LAN deployment
must set it (for example `localhost,krida.lan,127.0.0.1`) before generating. The private keys are created
empty, given an ACL that names only Administrators, SYSTEM and owner rights, and written afterwards, so a
key never exists under an inherited read permission. The server terminates TLS with `axum-server` +
`bind_rustls`, and refuses to listen on a non-loopback address in plaintext: `ensure_listener_is_safe`
makes "TLS on a LAN address" the only configuration that starts. The agent loads `server.ca_cert` and
builds its client with `tls_certs_only`, so the venue CA is its **only** root, and sets `https_only(true)`
for any non-loopback URL.

**Consequences.**

- *Positive*: an agent configured for one venue cannot be enrolled or redirected by a certificate from
  another CA, public or private. The smoke harness proves both directions: the operating system
  rejects the venue certificate (`SEC_E_UNTRUSTED_ROOT`), and an agent pinned to an unrelated CA never
  completes a handshake and never writes a credential (`PROJECT_STATUS.md` §7).
- *Negative*: certificate rotation is an operator action, and a venue CA private key is a high-value
  file on the server host. `init` refuses to overwrite an existing directory, applies a
  three-principal ACL to every private key, and never encrypts the key with a passphrase — a service
  account must be granted read access explicitly if the server does not run as the account that ran
  `init`. Losing the CA means re-enrolling every PC, which is documented rather than automated.
- *Rejected alternative*: trusting the public store plus hostname verification. It would let the venue
  run without managing a CA, but it moves the trust anchor to every CA on the internet, and a LAN
  venue has no public name to verify anyway.
- *Deferred*: mTLS with per-agent client certificates (D-004). The credential in D-033 identifies the
  PC; a client certificate would additionally bind the transport. The bearer credential is
  sufficient for 1.0 and mTLS remains an additive path.

---

## D-033: The agent credential is sealed with DPAPI and its file is restricted to the agent's account

**Status:** Accepted · **Stage:** 05

**Context.** The agent holds a bearer secret that is enough to write events as that PC. On a gaming
PC the people at the keyboard are the untrusted party, and the disk may be removed. A plaintext file
in `ProgramData` would be readable by any local user and by anyone who mounts the disk elsewhere. The
other half of the problem is the write itself: a crash mid-write must not leave a truncated credential
that the agent then reads as valid.

**Decision.** `credential.bin` is a small JSON document (`version`, `pc_id`, `secret`) sealed with
`CryptProtectData` and `CRYPTPROTECT_LOCAL_MACHINE`, so the ciphertext is bound to the machine and can
be unsealed by the service account without a logged-on user. The file is written to
`.<name>.<pid>.tmp` in the same directory, the ACL is set on the empty temporary file — `OWNER RIGHTS`,
`SYSTEM`, `Administrators` and `LOCAL SERVICE`, with inheritance removed — and only then is it
`fs::rename`d over the destination. Rename on the same volume is atomic, so a reader either sees the
old credential or the new one.

**Consequences.**

- *Positive*: copying the file to another machine yields nothing usable; copying it on the same machine
  requires the machine key, which requires local administrator or SYSTEM. The ACL is applied before any
  secret bytes exist in the file, so there is no window in which the content is protected by inheritance
  alone.
- *Negative*: DPAPI machine scope means an attacker who reaches SYSTEM on the box can unseal the
  credential. That is accepted: SYSTEM can already read the agent's memory, and the credential is
  revocable from the dashboard in one action.
- *Negative*: the sealed file is not portable across a re-image. Re-imaging a PC requires re-enrolment,
  which is the same action as a hardware replacement and is documented in the deployment notes.
- *Verified*: unit tests cover seal/unseal round-trip, a tampered ciphertext returning an error rather
  than garbage, and the credential store's save/load/delete. The smoke harness asserts that
  `credential.bin` on disk is not JSON (`PROJECT_STATUS.md` §7).

---

## D-034: Rotation is driven by file age, revocation replaces the digest, and `Rejected` is terminal

**Status:** Accepted · **Stage:** 05 · *extended post-1.0.0 by D-069 (server-driven ceiling)*

**Context.** Three lifecycle questions had to be answered together, because each one decides what the
agent does on the next poll: when does a credential expire, what happens to queued events when it is
revoked, and how does an agent stop being a load generator once it is no longer wanted.

**Decision.**

- **Rotation** is time-based and stateless on the agent: if `credential.bin`'s modification time is
  older than `server.rotate_after_hours` (default 720 h), the agent calls
  `POST /api/v1/agent/credential/rotate` at the start of its next poll. The server issues a new secret,
  stores only its SHA-256 digest, and returns the secret once. The agent seals it over the old file.
  No rotation counter or schedule is stored anywhere.
- **Revocation** sets `pcs.revoked_at` and overwrites `credential_hash` with the digest of a random
  secret that is immediately discarded. The old secret therefore cannot be found by any query, and
  every credential lookup filters `revoked_at IS NULL`, so the check does not depend on a code path
  remembering to look at a second column.
- **Failure is a state machine.** `Disabled` → `Unenrolled` → `Online`, plus `Rejected` when the server
  answers 401. `Rejected` is terminal: the agent deletes the sealed file, logs that enrolment is
  required, and stops calling. A 401 with no configured token is re-enrolment-impossible and therefore
  terminal too, rather than a retry loop. (D-069 adds one non-terminal 401: `credential_expired` keeps
  the credential and forces rotation instead of deletion.)

**Consequences.**

- *Positive*: a revoked PC goes quiet within one heartbeat interval instead of retrying forever, and
  the operator sees `revoked_at` in the fleet response. Rotation needs no new state and survives a
  restart, because the file's own timestamp is the schedule.
- *Positive*: because revocation replaces the digest rather than deleting the row, the PC keeps its
  history and its audit trail; the fleet still lists it, marked revoked.
- *Negative*: rotation is as coarse as the file's mtime. Copying the file resets the schedule, and a
  registry or backup tool that rewrites the file would trigger an early rotation — harmless, because
  rotation is cheap.
- *Negative*: a clock jump forward ages the credential and triggers a rotation; a jump backward delays
  one. Before D-069 neither broke authentication because the server did not expire the old secret on
  its own; now the server's independent `KRIDA_CREDENTIAL_MAX_AGE_HOURS` ceiling still forces rotation
  even if the agent's local clock is wrong.
- *Verified*: the smoke harness ages the file by two days, observes the rotation, confirms the server
  recorded `credential_rotated_at`, restores the pre-rotation file and observes the 401, the deletion
  and the absence of further heartbeats (`PROJECT_STATUS.md` §7).
- *Deferred (now implemented by D-069)*: a scheduled *server-driven* expiry (the server refusing a
  credential older than N days) was not built in Stage 05. Post-1.0.0 it is enforced by the server's
  credential age ceiling, with `POST /api/v1/agent/credential/rotate` still accepting an expired but
  unrevoked credential so the agent can recover without operator re-enrolment.

---

## D-035: Alert policy is rows in `alert_rules`, and the engine reads it on every evaluation

**Status:** Accepted · **Stage:** 06

**Context.** The roadmap asks for severity thresholds that a venue can configure. The tempting
alternative — a `match` on the alert kind inside the evaluator — makes severity a compile-time constant
and turns every policy tweak into a server release. The other tempting alternative — a config file — only
moves the constant into a file that needs a restart and leaves the dashboard with nothing to display.

**Decision.** The rule *is* a database row. `alert_rules` holds one row per `AlertKind`: `severity`,
`verification_secs`, `cooldown_secs`, `enabled`, and `updated_at`. The engine loads the row for the kind
it is about to raise, at the moment of the decision, and uses those values; it never falls back to a
hard-coded severity. `AlertKind::default_severity()` survives only as the seed value for migration 0004
and as the `default_severity` shown next to the live value, so an operator can see what they changed.
The mapping between the wire code in the row (`critical`) and the typed value (`Severity::Critical`) is
`Severity::from_code`/`code`; an unparseable code is treated as the kind's default and logged, because a
rule table must never be able to silence the engine by holding a typo.

**Consequences.**

- *Positive:* changing a venue's policy is `PATCH /api/v1/alert-rules/{kind}` plus an audit entry, with no
  restart. The change is visible to the operator the next time the rule fires — not "next release".
- *Positive:* `enabled = false` is a real off switch per rule, so a venue can turn off `unknown_device`
  noise without touching the removals that matter.
- *Negative:* every raise costs one small `SELECT` against `alert_rules`. It is a primary-key lookup on six
  rows and is dwarfed by the alert `INSERT`; the latency measurement in `PROJECT_STATUS.md` §8 confirms it.
- *Negative:* the engine's behaviour is no longer fully described by the source. That is the point, but it
  means the seeded defaults in migration 0004 are part of the contract and are documented in
  `ARCHITECTURE.md` §3.3.

---

## D-036: Removal is raised by the sweep after a verification window, and a hub's children are suppressed

**Status:** Accepted · **Stage:** 06

**Context.** A disconnection event means "the operating system says this device is gone **now**". It does
not mean "this device will still be gone in a moment". In a gaming centre the commonest disconnection is
a controller cable knocked out and pushed back in within seconds, and an alert for each one trains the
operator to ignore the queue — which is the failure that matters, because the queue also carries theft.
The second problem is arithmetic: unplugging a powered hub disconnects the hub and typically four to six
children in one notification burst, so a naive evaluator turns one theft into six alerts.

**Decision.**

- **Absence is a column, not an event.** `devices.absent_since` records when the server first saw the
  device missing; `set_device_presence(false)` sets it, and a return clears it. The removal rule raises
  from the sweep, not from ingestion, and only for rows whose `absent_since` is older than the rule's
  `verification_secs`. A device that returns inside the window is never in the candidate set, so there is
  nothing to raise *and nothing to withdraw*. The event is still stored as evidence in every case.
- **The window is a rule, not a constant.** Default 20 s (`peripheral_removed`), configurable 0–3600 s.
  Zero is meaningful: it means "raise on the next sweep", which is what the tests use rather than sleeping.
- **Hub correlation is a ten-second join.** When a candidate's PC also lost a device in the `hub` category
  within ±10 s, the candidate is suppressed. The hub itself is alertable — the rule is "protected
  category **or** hub" — so the operator gets exactly one alert that names the hub and, in its detail, the
  children that went with it. Ten seconds is the burst window of the Windows device notification, not a
  policy knob; a longer window would let an unrelated yanked keyboard silence a genuine removal.

**Consequences.**

- *Positive:* the "cable knocked out" case produces evidence and no alert, which is the behaviour that
  keeps the queue worth reading. Verified by `a_device_that_returns_before_the_window_raises_nothing`.
- *Positive:* one unplugged hub is one alert naming the hub, verified by
  `a_hub_removal_raises_one_alert_and_suppresses_its_children`.
- *Negative:* a removal alert can be up to one sweep interval plus the window late (15 s + 20 s by
  default). That is the deliberate cost of not crying wolf; the event timestamp, not the alert timestamp,
  is what the report shows.
- *Negative:* the correlation is by time and PC only. A hub removed and a keyboard removed by two
  different people eight seconds apart on the same PC collapses into one alert. The detail line lists both,
  so an operator can see it was two devices, but they get one ticket.

---

## D-037: Repetition is counted from the event log, and a closing alert must state why

**Status:** Accepted · **Stage:** 06

**Context.** A faulty peripheral produces a disconnection every few seconds, and a venue needs to know
that a *device* is failing rather than that six separate incidents happened. The obvious implementation —
a counter column on `devices` — is a second source of truth that drifts from the event log the first time
an event is stored by a path that forgets to increment it. Separately, an alert that closes itself must
say why, or the resolved tab becomes a list of questions.

**Decision.**

- **Counting is a query.** `repeated_removals` fires when `device_events` holds at least
  `REPEAT_THRESHOLD = 3` disconnections of one device inside `REPEAT_WINDOW_MINUTES = 10`. Nothing is
  incremented anywhere; the events are the count. Ingestion raises the alert the moment the third event
  lands, and the sweep closes it when the same query returns fewer than three.
- **Cooldown is a dedupe-key query.** Before raising, the engine asks whether an alert carrying the same
  `dedupe_key` was raised inside `cooldown_secs` (a primary-key lookup on the existing index). If so it
  does nothing. Dedupe keys are shaped `kind:subject`, e.g. `removed:{device}`, `repeat:{device}`,
  `unknown:{pc}:{key}`, `moved:{key}:{from}:{to}`, `pc_offline:{pc}`.
- **Every close carries a reason.** `alert_transitions` is append-only and every row has a non-empty
  reason of 3–500 characters (a `CHECK` constraint, mirrored by the API). Operator transitions store the
  operator's sentence; engine transitions store a generated sentence that states the measurement, e.g.
  "2 removals in the last 10 minutes, below the threshold of 3", not "auto-resolved".
- **The state column and the transition log are written together.** One data-modifying CTE updates
  `alerts.state`, inserts the transition and returns the previous state, under `SELECT … FOR UPDATE`. The
  caller gets `TransitionOutcome::{Applied{from}, Missing, Illegal{from}}`, which the HTTP layer maps to
  200/404/409 rather than reporting success for a move that did not happen.

**Consequences.**

- *Positive:* there is one write path for an alert state change, so the audit trail cannot miss a
  transition and a duplicate acknowledgement is a 409 instead of a silent second row.
- *Positive:* the repetition count is always exactly the number of stored disconnections; a backfilled or
  replayed event batch changes the count the next time the sweep runs, as it should.
- *Negative:* the count query runs per candidate device per sweep. With the `(device_id, occurred_at)`
  index that is cheap at venue scale (hundreds of devices) and is measured under a 200-event burst in
  `PROJECT_STATUS.md` §8. It would not be the right shape at ten thousand devices; that is a pooler and
  partitioning conversation, not a reason to add a drifting counter now.
- *Negative:* a resolved alert stays resolved until a new incident raises a new one; the engine does not
  reopen. An operator who resolves a still-present theft gets no second alert for it, which is correct —
  they have asserted it is handled — and the device row still says the device is absent.

---

## D-038: A PC is offline when its heartbeat lapses, and returning resolves the alert

**Status:** Accepted · **Stage:** 06

**Context.** The agent can fail in ways that are not a disconnection: the machine is switched off, the
service is stopped, the network drops, the credential is rejected. None of these produce an event, because
nothing is running to send one. Silence is the only signal.

**Decision.** Offline detection is derived from `pcs.last_seen_at` and the configured grace period
(`offline_after`, 45 s by default; the agent heartbeats every 15 s). The sweep marks silent PCs offline and,
for each PC that transitioned, calls `alerts::on_pc_offline`, which raises `pc_offline` under dedupe key
`pc_offline:{pc}` at the rule's severity. When a PC reports again — heartbeat, registration or an event
batch — the sweep resolves the live `pc_offline` alert with the reason that the PC is reporting again.
The alert therefore describes an outage interval, not a moment.

**Consequences.**

- *Positive:* the operator learns that a machine is unreachable even though the machine said nothing, which
  is the case that most often hides a real problem.
- *Positive:* the alert closes itself on return, so the queue shows current state without the operator
  having to remember to clear it.
- *Negative:* a network blip longer than 45 s raises and resolves an alert, and the pair is noise. The
  cooldown of 0 is deliberate here: a PC that flaps ten times in an hour is itself the finding, and
  suppressing the repeats would hide it. The transitions make the flapping visible as a count.
- *Negative:* the grace period is server-wide, not per PC. A venue with a slow wireless bridge needs the
  whole fleet's grace raised. Per-PC policy is deferred until there is evidence it is needed.

---

## D-039: The live channel is a ticketed socket that carries change notices, never data

**Status:** Accepted · **Stage:** 07

**Context.** The dashboard must show a new alert without the operator pressing refresh, on a venue LAN
where the server is the only thing that knows. Three shapes were possible. Polling every few seconds is
simple and always correct, but it puts a query per open tab on the server forever and makes the UI's
freshness an invisible constant. Authenticating the WebSocket with the session cookie is one line of
code, but a browser does not send a `SameSite=Strict` cookie on a cross-site handshake, and a cookie
accepted at the handshake is accepted for the entire life of the socket — there is no way to expire it.
Pushing the alert object itself over the socket is the third shape: it makes the socket a second source
of truth with its own staleness, its own consistency rules and its own copy of the query cache.

**Decision.** Three separate choices, made together because they only work together.

1. **The socket authenticates with a single-use ticket.** `POST /api/v1/auth/ws-ticket` needs the normal
   session and returns a 64-character secret plus its lifetime. The handshake presents it once in the query
   string. The server keeps only the SHA-256 digest, keyed by digest, and deletes the entry on redemption
   *before* checking the clock, so a replayed ticket is dead even if the legitimate client has not used it
   yet. The ticket lives 30 s; at most 1 024 may be outstanding and at most 64 sockets may be open.
2. **A message is a hint to refetch.** The server publishes `alert.created`, `alert.updated` and
   `resync`. The dashboard turns each one into `invalidateQueries` against the cache the screens already
   read, so an alert that arrives by push and an alert that arrives by a later fetch produce exactly the
   same screen. Nothing is rendered from a socket payload.
3. **A lagging subscriber is told to resync, not replayed.** The broadcast buffer holds 256 messages; a
   client that falls behind receives `resync` and refetches everything on screen. Replaying a gap would
   require a second, subtly different history implementation.

The pushed alert is an `AlertNotice`, not an alert row: identity, state and the display fields the
dashboard needs to decide what to refresh. That distinction is load-bearing and was learned the hard way —
see the consequences.

**Consequences.**

- *Positive:* a leaked socket URL is worthless after one use or thirty seconds, and a stolen session
  cannot be replayed as a socket because the ticket is not the session. The socket never holds a
  long-lived credential.
- *Positive:* the live path cannot show a number the REST API would not return. A dropped message costs a
  refresh, not a wrong value.
- *Negative:* every pushed alert costs a follow-up `GET`. At venue scale this is a handful of requests a
  minute; it is the cost of not maintaining a second rendering path.
- *Negative:* two shapes now describe an alert (`AlertNotice` for push, `AlertRow` for the API), and they
  can drift. This was not theoretical: the dashboard validated the notice against the row schema, so
  **every pushed alert was silently discarded** while the socket reported itself healthy — the badge said
  `Live`, the list did not move. Three guards now exist: the browser fixture in
  `web/src/lib/api/live.test.ts` pins the exact fields the server sends, the server test
  `an_alert_reaches_the_dashboard_as_it_is_raised_and_changed` asserts every key in the pushed notice also
  exists in the alert the REST API returns, and the stage smoke run drives a real browser against a real
  server.
- *Rejected alternative:* sending the full alert row and using it directly. It would remove the second
  shape, but it makes the UI render data of unverified age — the exact failure mode a monitoring tool
  must not have.

---

## D-040: The venue server serves the dashboard itself, and the policy is chosen by content type

**Status:** Accepted · **Stage:** 07

**Context.** The dashboard has to reach the browser from the venue server. Serving it from a separate
static host means CORS on every API call, a second thing to deploy and a second thing to be down.
Serving it from the API process means the dashboard and the API share an origin, which removes CORS
entirely — and then raises the question of which `Content-Security-Policy` applies to which response.

**Decision.** `Config.web_dir` (`KRIDA_WEB_DIR`, default `web/dist`) is served by the same Axum router as
`/api/v1`. Three rules hold:

1. **The policy follows the body.** A response whose content type is `text/html` gets the application
   policy — `default-src 'self'`, no `unsafe-eval`, `connect-src 'self'` for the socket,
   `style-src 'unsafe-inline'` for Radix's inline positioning, `frame-ancestors 'none'`. Every other
   response keeps the API policy, `default-src 'none'`, because JSON and a JavaScript asset have no
   business loading anything. Applying the application policy to an API response would permit a
   compromised script to reach further than the API needs.
2. **Hashed assets are immutable, the shell is not.** `assets/*` is `public, max-age=31536000, immutable`;
   `index.html` is `no-store`, so a reload always picks up a new build's asset names. A missing file with a
   file extension is a JSON 404 — a browser expecting a script must not be handed HTML — while a path
   that looks like a page falls through to the SPA shell so a deep link works on reload.
3. **No build means no lie.** If `web/dist` is absent the server answers `503 dashboard_not_built` rather
   than serving a blank page or a stale directory listing. The API is unaffected.

Path handling rejects absolute, parent and prefix-sibling traversal, rejects a doubled leading slash, and
is unit-tested against both.

**Consequences.**

- *Positive:* one origin, one deployment, no CORS configuration to get wrong, and the socket is
  same-origin so `connect-src 'self'` covers it.
- *Positive:* the strict API policy survives. The relaxed policy exists only for documents.
- *Negative:* the server now has a static-file path, which is a new attack surface. It is bounded by the
  traversal tests and by serving only files under `web_dir`.
- *Negative:* `dist/` is a build artefact the server depends on. A deployment that forgets `pnpm build`
  gets a 503, which is the loud failure rather than the silent one.
- *Deferred:* the server does not compress static assets. A cold load transferred 583 KiB uncompressed
  where the bundle is 173 KiB gzipped; on a gigabit LAN that is ~5 ms and on Wi-Fi it is noticeable. This
  is recorded as a limitation in `PROJECT_STATUS.md` §11 rather than fixed here, because it is a serving
  optimisation and not part of the stage's scope. **Resolved post-1.0.0:** dashboard assets now negotiate
  gzip; see D-067 and `PROJECT_STATUS.md` §23.

---

## D-041: The frontend toolchain is pinned one major behind its plugins, and the pins are deliberate

**Status:** Accepted · **Stage:** 07

**Context.** The dashboard was scaffolded with the newest of everything, and the newest of everything does
not agree with itself. TypeScript 6 was installed and `typescript-eslint` 8 supports `<6.1`, so type-aware
linting refused to load. ESLint 10 was installed and `@eslint/js` 9 does not export the shape ESLint 10
expects. Choosing "latest" produces a repository whose gate cannot run, which is worse than a version
behind.

**Decision.** TypeScript is pinned to `~5.9` (`5.9.3` resolved), ESLint to `9.39`, `@eslint/js` to `^9`,
and `typescript-eslint` to `8.76`. Vite, React, React Router, TanStack Query, Tailwind, Zod and the Radix
packages are current. The lockfile is committed and the pins carry a comment explaining the constraint.

**Consequences.**

- *Positive:* `pnpm typecheck` and `pnpm lint` are part of the gate and actually run, with the type-aware
  rules (`no-floating-promises`, `no-misused-promises`) that catch real defects.
- *Negative:* the project is one TypeScript minor behind, and upgrading is a deliberate act with a
  `typescript-eslint` release, not something that happens on `pnpm update`.
- *Verified:* the constraint is recorded here, in `DEVELOPMENT.md`, and in the dependency comment; the
  gate proves the combination works on every run.

---

## D-042: The bundle budget is a gate in gzipped bytes, and the entry chunk has its own ceiling

**Status:** Accepted · **Stage:** 07

**Context.** The dashboard is reloaded on a five-year-old office laptop in a venue office, not on the
developer's machine. "Keep it small" is not a rule anyone can enforce, and a warning from the bundler is
noise that gets ignored. A budget needs a number, a unit and a failure mode.

**Decision.** `web/scripts/check-bundle.mjs` gzips every emitted `.js` and `.css`, prints the table, and
fails the build when a ceiling is exceeded: 200 KiB of JavaScript, 20 KiB of CSS, and 180 KiB for the
hashed entry chunk specifically. The entry ceiling exists because total size can be reduced by splitting
the entry into chunks without reducing what a cold load downloads. The ceilings sit above the measured
build (185 / 6.8 / 167 KiB) with headroom for a change, not on top of it.

**Consequences.**

- *Positive:* adding a dependency that costs 40 KiB is a gate failure with a number attached, so the
  conversation happens before the complaint.
- *Positive:* screens are already split per route, so the first paint does not wait for the alert detail
  screen's dialog code.
- *Negative:* the ceilings are checked against unminified source size only at build time; they say nothing
  about runtime cost. Layout and rendering budgets are Stage 08's measurements, not this gate's.
- *Not claimed:* the gate does not prove a fast first paint on a venue LAN. That is measured separately
  and reported with its method in `PROJECT_STATUS.md` §9.5.

## D-043: An asset is a register row identified by its serial, and its observation is derived, never stored

**Status:** Accepted · **Stage:** 08

**Context.** The alert engine already knows what an agent *saw*: `devices` holds one row per
`(pc_id, stable_key)`. That is not the same question as "where is our keyboard". A device row belongs to a
machine and stops being reported the moment it is unplugged; a venue's inventory outlives the PC it was
plugged into. Asked as one table, "this keyboard is missing" is unanswerable — the row simply stops being
updated, which is indistinguishable from a deleted PC.

**Decision.** A separate `assets` table holds what the venue owns: label, category, serial, lifecycle
state (`in_stock` / `assigned` / `retired`, and back), and the PC the register says it belongs to. The link
to the fleet is the serial number, normalised into the same `serial:<SERIAL>` form the agent's identity
tier uses, so the match is a text comparison rather than a guess about ports. *Observation* — `in_stock`,
`in_place`, `missing`, `moved`, `plugged_in`, `retired`, `unobservable` — is computed by
`krida_core::asset::observe()` from the register row plus where the fleet reports the serial. There is no
observation column, and the API returns the computed value on every read.

**Consequences.**

- *Positive:* "assigned here, reported nowhere" and "in stock, plugged in somewhere" are expressible, and
  they are the two facts the screen exists to show.
- *Positive:* an observation cannot go stale, because nothing caches it; a device event changes what the
  next read answers without any writer touching the register.
- *Positive:* retire is a state, not a delete. The row, its history and its audit trail survive, and a unit
  retired by mistake is restored to stock.
- *Negative:* every inventory read pays for the join. That cost is real and was measured (D-046).
- *Negative:* a serial-less unit can never be confirmed by the fleet. It can be catalogued, and it reads
  `unobservable` rather than pretending; the fleet screen refuses to pre-fill one from a port-only device
  (`device_has_no_serial`).
- *Not claimed:* the serial is trusted as supplied by the agent. It is normalised and its placeholders are
  rejected, but a device that lies about its serial is an evidence problem, not a register problem.

## D-044: "Needs attention" is a filter, and its SQL predicate is written to agree with the domain function

**Status:** Accepted · **Stage:** 08

**Context.** The rows where the register and the fleet disagree are the reason the inventory screen
exists. They could be a badge the operator scans for, or a filter. A badge is cheap to render and useless
at 200 rows; the two interesting rows would be found by reading, which nobody does.

**Decision.** `GET /inventory?attention=true` returns exactly the rows where
`krida_core::asset::observe()` says attention is needed. The rule is encoded twice — once in Rust for the
badge, once in SQL for the filter — so the integration suite asserts the two agree: the filtered list must
equal the rows whose `needs_attention` is true, and a row must leave the filter once it is assigned where
it actually is. `count_assets` reuses the same join and the same predicate, so the pager cannot disagree
with the rows it is paging.

**Consequences.**

- *Positive:* the operator sees the disagreement in one click, and the filter is a URL, so the view is
  shareable and survives a refresh.
- *Positive:* the duplication is a test, not a comment. A change to one side that is not made to the other
  fails the suite by name.
- *Negative:* the predicate reads `seen`, so the count query cannot skip the lateral join even though it
  returns only a number. Drifting from that was the first bug caught here: the pager said 100 while the
  page showed 97 rows.
- *Not claimed:* `attention` is not a severity. It is a statement about two tables, not about risk, and it
  does not raise an alert — an operator who ignores it is not reminded.

## D-045: List endpoints share one paging extractor, sort codes are a fixed allow-list, and bad input is refused rather than clamped

**Status:** Accepted · **Stage:** 08

**Context.** Three screens now page and sort server-side, and the fourth would copy whichever of them is
easiest to read. Clamping a bad `limit` to the maximum is the common shortcut and it is wrong: a client
that asked for 10 000 rows and got 200 cannot tell, so the screen silently shows a page the operator did
not ask for. Ordering is also the one place where a query-string value could reach SQL text.

**Decision.** `krida-server::paging` owns the rules: `limit` defaults to 50 and is capped at 200, `offset`
must be non-negative, `dir` accepts only `asc` or `desc`, and every list answers
`{rows, total, limit, offset}`. A bad value is a `400` with a named code (`invalid_limit`,
`invalid_offset`, `invalid_direction`, `invalid_query`), never a clamp. Sort codes are parsed into an enum
whose `order_by()` returns a constant `ORDER BY` fragment from a match arm, so caller text never becomes
SQL, and every ordering ends with `id` so page boundaries are total.

**Consequences.**

- *Positive:* the three lists cannot drift in behaviour, and a client bug is visible instead of hidden.
- *Positive:* no injection surface exists on `sort`, because the value is looked up, not interpolated.
- *Negative:* `total` costs a count query per page. At 100 PCs the whole alert list answers in 23 ms
  (D-046's method), so it was accepted rather than replaced by a keyset cursor — which the fleet and
  inventory screens cannot use anyway, because their ordering is by mutable columns.
- *Negative:* a client that sends `limit=500` must handle the 400. The dashboard never does; the sentinel
  values (`all`) are dropped client-side before the request.

## D-046: The inventory serial lookup got its own partial index, after the measurement showed the page growing as assets × devices

**Status:** Accepted · **Stage:** 08

**Context.** The inventory page asks, for every registered peripheral, which PC currently reports its
serial. The first implementation had no index that could answer
`lower(d.stable_key) = 'serial:' || lower(a.serial)` — an equality between two expressions — so the plan
was a sequential scan of `devices` once per asset. The 100-PC / 100-asset fixture measured a **93 ms**
median for the unfiltered page against **31 ms** for the same page filtered by category, which is the shape
of a cost that scales with the dataset rather than with the page. The plan was inspected rather than
assumed: with index and bitmap scans unavailable to the planner, the lateral lookup is `Seq Scan on devices`
with `Rows Removed by Filter: 197` on each of 100 loops (35 ms of SQL); with the index it is an
`Index Scan using devices_stable_key_lower_idx`, one row per loop (19 ms of SQL).

**Decision.** Migration `0006_inventory_lookup.sql` adds `devices_stable_key_lower_idx` on
`lower(stable_key)`, partial on `present`. The partial predicate is safe because the lookup always filters
on `present`; absent rows are history and would only enlarge the index.

**Consequences.**

- *Positive:* the same fixture measures a **42 ms** median for the unfiltered page after the index, and the
  plan uses the index instead of the scan.
- *Positive:* the index is documented with the query that needs it, which is the rule this repository uses
  for every index.
- *Negative:* every device upsert now maintains one more index. Ingestion is the hottest path in the
  system, so this is a real cost paid to make a read page scale.
- *Not claimed:* 42 ms is a debug-build, loopback, single-machine number for 100 assets. A venue with 500
  assets and 1 000 devices will be slower, and the query has not been measured there.

---

## D-047: Health samples ride the heartbeat, and the server decides the bucket size

**Status:** Accepted · **Stage:** 09

**Context.** The dashboard needs CPU, memory and disk trends per PC. Three shapes were available: a
separate agent endpoint and request, a second batch inside `EventBatch`, or an optional field on the
heartbeat. The first adds a protocol round trip and a second failure mode to a path that already has to
work; the second makes a sample wait for an event to occur, so a quiet machine would report nothing; the
third costs four numbers on a message the agent already sends every fifteen seconds.

The chart then has to answer a second question: how many points does the browser receive? A 90-day window
at one sample per minute is 129 600 rows for *one* PC. Sending them, or asking the browser to reduce them,
puts the cost on the LAN and on the venue laptop.

**Decision.** `HeartbeatRequest.health` is an optional, additive `HealthSample`, validated with the same
`field_out_of_range` rules as the rest of the protocol. Rows are stored in `host_samples` keyed
`(pc_id, sampled_at)` and inserted with `ON CONFLICT DO NOTHING`, because the agent offers its latest
sample on every heartbeat (60 s sampling, 15 s heartbeat) and a duplicate must be inert.

The browser asks for one of seven range codes (`15m`, `1h`, `6h`, `24h`, `7d`, `30d`, `90d`) and never for
a bucket size. The server maps the code to a step — 60, 60, 300, 900, 3600, 21 600, 86 400 seconds — and
returns bucketed points with the step echoed in `bucket_secs`. The mapping is a constant table, not a
formula, so a new range is a deliberate addition rather than an arithmetic accident.

**Consequences.**

- *Positive:* the measured payload stays between 2 KiB and 23 KiB at every range against a 129 601-sample
  history, and the series median is 29–95 ms on the debug build (TESTING_STRATEGY §5.9).
- *Positive:* an old agent keeps working: the field is optional, and a heartbeat without it writes nothing
  rather than a row of zeroes.
- *Negative:* the bucket step is coarse at the wide end. `90d` reports daily averages, so a six-hour spike
  is invisible there — the operator is expected to widen the window *and then narrow it*; the chart is a
  trend, and the event log is the evidence.
- *Negative:* 2.7 million samples for a 100-PC venue over 90 days is 2.7 million rows, which is why the
  retention window is a sweep with its own index rather than a future problem (D-048).
- *Rejected:* letting the browser pass `bucket_secs`. It makes every caller a query planner and turns a
  bounded response into an unbounded one.

## D-048: Health and event history have configurable retention, enforced by the sweep, and disclosed in every response

**Status:** Accepted · **Stage:** 09

**Context.** History is useful and it grows without limit. A 100-PC venue at one sample per minute writes
144 000 health rows per day. Deleting history silently is worse than keeping it: an operator who sees an
empty chart cannot tell a quiet night from a deleted month.

**Decision.** Two windows, both environment-configured and validated to `1..=3650` at startup:
`KRIDA_HEALTH_RETENTION_DAYS` (default **90**) and `KRIDA_EVENT_RETENTION_DAYS` (default **365**). The
maintenance sweep purges rows older than each window, reusing the same sweep that already closes alerts.
Every response that is affected carries the window and the oldest row it still holds
(`oldest_sample_at`, `oldest_occurred_at`, `oldest_created_at`), and the screens render that as a sentence.

The audit trail is deliberately excluded: it has no window, no purge path, and its response says
`retention.days = null` so the UI cannot imply a deletion that never happens.

**Consequences.**

- *Positive:* an empty screen is now explainable in the product's own words ("the oldest sample kept is
  from …, history is retained for 90 days") instead of looking like a bug.
- *Positive:* the window is a deployment decision an owner can raise without a migration.
- *Negative:* a purge is a hard delete. The data is gone, and the sweep must therefore be tested on both
  sides of the boundary — it is (`retention_removes_only_history_older_than_its_window`).
- *Negative:* 90 days of samples is ~13 million rows for a 100-PC venue at the default interval. That is
  the deliberate trade; a venue that wants less sets a smaller window.

## D-049: Export is the filtered result, capped and permissioned separately from reading

**Status:** Accepted · **Stage:** 09

**Context.** Operators need the event log and the audit trail outside the dashboard, usually for a police
report or an insurance claim. Two mistakes were available: export the page in view (so the file depends on
where the operator had paged to), or export everything (so a permission that reads a screen becomes a
permission that removes the whole history from the building).

**Decision.** `/events/export` and `/audit/export` accept exactly the filters their screens accept and
ignore the paging parameters — the file is the filtered result. Both require `export_data`, which
technicians and viewers do not hold; the audit trail additionally requires `view_audit` to be read at all,
and the export writes an `audit.export` / `events.export` entry naming the filters used. Rows are capped
at 20 000, the response is `text/csv; charset=utf-8` with an `attachment` disposition, and every field is
RFC 4180 escaped with a guard that prefixes a leading `=`, `+`, `-`, `@`, tab or carriage return with a
quote.

**Consequences.**

- *Positive:* the file always matches what the screen said it would contain, and the download link is
  built from the same filter object the query used, so the two cannot drift.
- *Positive:* a PC named `=HYPERLINK(...)`, or a device name reported by an enrolled machine, cannot
  execute in the spreadsheet of the operator who opens the export.
- *Negative:* a filter matching more than 20 000 rows is truncated in the file. Both list
  responses carry `export_limit`, so the screens state the cap before the operator downloads, the
  audit screen names the shortfall when the current filter matches more rows than the file will hold
  (Stage 10 closed this), and the file itself ends with a visible `# TRUNCATED` marker row carrying
  the cap (D-076).
- *Rejected:* streaming the export. It removes the cap and the memory bound, and turns a reporting feature
  into an unbounded read against the busiest tables in the system.

---

## D-050: A session is a record of a rental, one per PC is a database constraint, and the policy never acts on the machine

**Status:** Accepted · **Stage:** 10

**Context.** A venue owner asks two questions the product could not answer: *who is sitting at PC-07 and
until when*, and *did that machine go quiet while it was rented*. The obvious answer — a "gaming session"
that the server can start, extend and enforce — collides with two standing constraints. There is no customer
identity in this product at all (no customer login, no customer account, no customer-facing interface), and
AGENTS.md §3.4 forbids the agent from having any controlling capability: no remote shell, no screen capture,
no input control. So a session cannot be something the customer holds or something the server enforces.

**Decision.** A session is a row saying *this PC was rented by this label between these times*.
`customer_sessions` holds `pc_id`, a free-text customer label, `started_at`, a nullable `planned_end_at`, and
on exit `ended_at`/`end_reason` (`customer_left` or `operator_ended`)/`end_note`. A partial unique index on
`pc_id` where `ended_at IS NULL` makes a second live session on one PC impossible; the handler maps the
unique violation to `409 pc_busy` naming the occupant. Reads reuse `view_fleet`; start/extend/end need the
new `Permission::ManageSessions` (owner, manager, technician) and are audited as `session.start`,
`session.extend`, `session.end`. The disconnection policy is a single `venue_settings` row, **off by
default**, evaluated server-side in the maintenance sweep by a pure function, and it raises alerts only: it
never ends a session, never refuses to start one, and never touches the PC. The desk check is taken once at
the start and stores `verified` / `missing` / `unverified`; only `missing` alerts.

**Consequences.**

- *Positive:* the race that matters is settled by the database, not by a read-then-write in a handler, so two
  front-desk stations cannot both start a session on PC-07.
- *Positive:* the third desk-check state is honest. A registered asset with no serial cannot be located by
  this product; recording it as `missing` would page the owner about an unverifiable catalogue entry, and
  recording it as `verified` would be a claim the fleet never made.
- *Positive:* the policy cannot be a covert restriction. It has no code path that ends a rental or reaches a
  machine, so "the product locked the PC" is not a failure mode it can have.
- *Negative:* a customer can walk away leaving the PC booked, and the product will only say so — someone has
  to end the session. That is the trade the no-remote-control rule requires.
- *Negative:* `end_reason` is a small closed set. A venue wanting "moved to another PC" today records a note
  instead of a code; the set can grow by migration without a table rewrite.
- *Rejected:* a `customers` table and a customer login. It is the requirement session management usually
  implies, and it is a different product: identity, consent, GDPR and a customer-facing surface, none of
  which exists here.
- *Rejected:* enforcing the end time (warning the customer, locking the screen, ending the session
  automatically). Each of those is a client-facing restriction, which D-010 requires to be explicit,
  auditable and opt-in — and the agent half does not exist yet.

---

## D-051: The bundle budget was reclaimed, then moved with a measured reason — not raised to pass a gate

**Status:** Accepted · **Stage:** 10

**Context.** Stage 09 closed at 198.8 of a 200 KiB JavaScript budget: 1.2 KiB of headroom for a stage that
adds two screens and five dialogs. Two dishonest options were available — raise the ceiling until the gate
went green, or drop the gate — and one honest one, which was to find out where the bytes went.

**Decision.** First, measure. A sourcemap build attributed the entry chunk: `zod` 361 KiB of raw sources,
`react-dom` 620, `react-router` 365, `@tanstack/query-core` 148, Radix menu/tooltip/dialog plus
floating-ui ~200 combined, `src` 277. Two reclaims were attempted and one landed:

1. **Landed:** the toast dependency was removed. `sonner` was providing two functions and a host for them;
   the replacement is `lib/toast.ts` (a module store) plus `components/Toaster.tsx` (the host), which is
   ~2 KiB of source with 11 unit tests, and it removed the dependency and its transitive weight.
2. **Rejected after trying:** binding Zod's constructors by name (`import { object, string } from "zod"`)
   in place of `import { z } from "zod"`, to drop the JSON-Schema converters that ride the classic entry.
   The namespace object was not the cost — the converters stayed reachable through
   `v4/classic/external.js` and the package's `exports` map exposes no `./v4/classic/*` subpath — and the
   measurement after the change was byte-identical. The code was reverted rather than kept for appearance.

The ceiling then moved from 200 to **210 KiB** for the JavaScript total, with the measurement above as the
reason: five new screens and dialogs cost real bytes, and a gate that the next feature trips on its first
commit stops being a signal. The entry and CSS ceilings (180 / 20 KiB) are unchanged, and the current build
measures 199.8 KiB, so the headroom is 10.2 KiB rather than 0.2.

**Consequences.**

- *Positive:* a dependency was removed by measuring rather than a budget being widened by assertion, and the
  rejected experiment is recorded so nobody repeats it.
- *Positive:* the gate still binds: 10 KiB of headroom does not absorb a chart library or a component kit.
- *Negative:* 210 KiB is a number chosen with judgement, not derived from a user-facing target. If the SPA
  grows past it the right response is another measurement, not another bump.
- *Rejected:* code-splitting the entry to hide bytes behind a lazy boundary. It would move the cost to the
  first navigation an operator makes and make the budget report look better than the product is.

---

## D-052: Request limits are per address, per class, and in a token bucket

**Status:** Accepted · **Stage:** 11

**Context.** The login lockout (D-017) answers one question: how many failures may one account absorb.
It says nothing about how many requests one caller may make. Before this stage a single loop could spend
the server's Argon2 cost on the login path as fast as the CPU allowed, and an authenticated client could
issue list and export reads without any ceiling at all. `request timeout` bounds how long one request may
take; it does not bound how many arrive.

**Decision.** A token bucket per `(class, source address)`, checked in middleware before the router:

| Class | Path | Budget per 60 s | Why this number |
| --- | --- | --- | --- |
| Login | `/api/v1/auth/login` | 10 | An operator signs in a few times a day; a guesser wants thousands. Ten leaves room for a typo and a shift change while the per-email throttle still decides what one account absorbs |
| Agent | `/api/v1/agent/*` | 300 | A 15 s heartbeat is four a minute; a flapping machine retrying for a while never reaches this |
| API | every other `/api/v1` path | 600 | Ten a second: far more than a dashboard that reads a page at a time generates. A ceiling for a broken client, not a quota for a busy one |

Details that are decisions rather than implementation:

- **Per address, not per account.** The limiter runs before authentication, so it cannot know an identity.
  It is a fairness and availability control; the per-email throttle remains the per-account control. Neither
  replaces the other, and D-052 does not change D-017.
- **The address is the socket's, never a header.** `X-Forwarded-For` is caller-controlled; trusting it would
  let one caller spend every budget at once. The same rule the audit trail follows.
- **Continuous refill, not a fixed window.** A fixed window lets a caller burst twice the budget across the
  boundary. A bucket caps at the budget and refills steadily, so a client that arrives one millisecond after
  a reset is not punished for the shape of the clock.
- **Unclassified paths are unlimited.** `/healthz` and the static assets are outside every budget: a
  supervisor must be able to ask whether the process is alive while a flood is being refused, and a large
  chunk must never make the product look down.
- **Bounded memory.** The map holds at most 4 096 entries and evicts fully-refilled buckets first, then the
  least recently seen. An address-rotating flood therefore costs the attacker the entries it needs, instead
  of growing the heap. The sweep prunes idle buckets.
- **A spent budget answers `429` with `Retry-After`** and the standard error envelope (`rate_limited`). The
  refusal carries the same security headers as any other answer, which is why the header middleware is
  outermost.
- **Fail open on a poisoned lock.** If another thread panics while holding the limiter's mutex, the limiter
  allows the request. Turning one panic into a total outage would be a worse failure than losing a budget.

**Consequences.**

- *Positive:* a flood now costs the server one map lookup instead of a password hash or a query, and it is
  answered immediately.
- *Negative:* the limiter is in-process. A second server process has its own budgets, and a caller that
  rotates addresses is not limited at all. The deployment this product targets is one server per venue, and
  the risk is recorded as accepted in `SECURITY.md` §15 rather than implied away.
- *Rejected:* a shared counter (Redis or a table). It buys correctness for a topology the product does not
  have, at the cost of a network hop on every request and a new failure mode when the counter is down.
- *Rejected:* limiter state in the database. A row update per request turns a read API into a write API and
  makes the limiter itself a denial-of-service amplifier.

---

## D-053: Authorisation is one table, enforced before the body is parsed

**Status:** Accepted · **Stage:** 11

**Context.** Stage 04 wrote a permission test per route, which is the right test but the wrong shape: a
route added later is covered only if someone also remembered the test. Stage 11 was asked to produce a
complete matrix, and a matrix needs a single list of routes to iterate. While building it, the matrix found
two real defects in the existing arrangement:

1. A handler's `require` call runs in the handler body, which is *after* every extractor. A manager sending
   `{}` to `POST /api/v1/users` therefore received `400 malformed_payload` — the body parser answering
   before the permission. An unauthorised caller could learn a route's body schema before being refused.
2. Inside a nested router axum rewrites the request `Uri` to strip the `/api/v1` prefix. A catalogue lookup
   must read `OriginalUri`, or it silently matches nothing and enforces nothing.

**Decision.** `crates/krida-server/src/routes/catalogue.rs` declares every endpoint as data: method, full
path, and `Access` (`Anonymous`, `Session`, `Permissions(&[...])`, `Agent`, `Ticket`). The declaration is
enforced in `AuthUser::from_request_parts`, which is the earliest extractor on every authenticated route, so
a caller that lacks a permission is refused before any body is parsed. Handlers keep their `require` call as
a second, local statement of intent: the table can only add a refusal, never remove one, so a lookup that
fails to match widens nothing.

Three tests make the arrangement hold:

- `the_catalogue_and_the_router_declare_the_same_routes` reads every `.route(...)` out of `src/routes`,
  builds the full path, and compares both directions; a multi-line declaration fails loudly instead of being
  silently skipped.
- `every_route_enforces_the_access_the_catalogue_declares` drives all 45 routes × four roles × anonymous and
  asserts `401`/`403`/not-refused per declared access, and that no catalogued method answers `405`.
- `every_route_recognises_its_own_probe_url` and the path-matching unit tests pin the matcher: segment-wise,
  method-sensitive, `{param}` matching exactly one non-empty segment, and a longer path never inheriting a
  shorter route's rule.

**Consequences.**

- *Positive:* the matrix is generated from the same table the server enforces, so "every route is covered"
  is a property of the build rather than a claim about a list.
- *Positive:* the two defects above are now regression-tested, which they were not before.
- *Negative:* the table duplicates the path strings the routers declare. A rename must touch both, and the
  drift test is what makes that safe; the alternative (deriving routes from the table at runtime) would mean
  a table of handler pointers, which is less readable than a `Router` and cannot be reviewed as easily.
- *Rejected:* a middleware layer that enforces the table for all routes. It would need to resolve the session
  before the handler's own extractor (a second lookup per request) or cache it in request extensions (a hidden
  coupling); the extractor already runs before parsing and needs no extra state.
- *Rejected:* removing the handler `require` calls once the table enforces them. They cost nothing and keep
  the intent visible where the work happens.

---

## D-054: HSTS is sent only when this listener terminates TLS

**Status:** Accepted · **Stage:** 11

**Context.** `Strict-Transport-Security` tells a browser to refuse plaintext for a year. Sent by a plaintext
listener it is not a hardening measure but a self-inflicted outage: the venue has one address, and the header
would instruct the browser never to use it.

**Decision.** The response header middleware is state-aware and reads `config.tls.is_some()`. On a TLS
listener it sends `max-age=31536000`; on a plaintext listener it sends nothing. `includeSubDomains` is
deliberately absent: the venue's certificate covers one host, and other names on the LAN are not this
listener's to pin. `preload` is absent for the same reason plus the fact that removing a preload entry is a
multi-month process.

**Consequences.**

- *Positive:* the header is truthful. The alternative — always sending it, on the theory that production uses
  TLS — would break every development browser that touched the server once.
- *Positive:* the policy is a pure function (`harden_headers(headers, tls)`) with unit tests, so the decision
  is verified without a certificate.
- *Negative:* a venue that adds TLS later must restart the server for the header to appear. That is the same
  restart that installs the certificate, so no extra operational step is introduced.
- *Not tested:* no TLS listener was started in this stage, so the header has been unit-tested but not
  observed over a real TLS connection. Recorded as `Not tested` in `SECURITY.md` §12.1.

---

## D-055: The load model is the real agent binary with a `simulate` subcommand

**Status:** Accepted — **Stage:** 12

**Context.** The roadmap requires load tests at 10, 30, 50 and 100 agents driven by the real agent binary
against the mock device source. A bespoke traffic generator (the Stage 04 `scripts/perf-load` path) skips
serialisation, the outbox and TLS, which is exactly where the unanswered Stage 05 latency questions live.
Launching one hundred separate agent processes would be slow to start, hard to tear down cleanly and would
leave one hundred independent data directories to collect. Two practical obstacles also exist: every agent
needs its own single-use enrolment token and its own machine name, and one hundred simulated PCs sharing
`127.0.0.1` would hit the Stage 11 per-address agent budget (300 req/min) even though a real venue puts each
PC on its own address.

**Decision.** `krida-agent simulate` runs N instances of the real [`Runtime`] with `MockDeviceSource`, one OS
thread each, inside one process. Each instance gets its own `sim-NNN` data directory, configuration, sealed
credential, single-use token from a tokens file, and its own mock devices with unique instance IDs. Two
general `ServerConfig` fields make that possible without special-casing the simulator: `machine_name` (the
optional fleet label, defaulting to the host name) and `local_address` (an optional source IP passed to
reqwest's `ClientBuilder::local_address`). The simulator requires the loopback base address and refuses one
that would overflow the last octet, so a simulation can never bind a routable address by accident. A
`--toggle-ms 0` mode disables device events and measures heartbeats alone.

**Consequences.**

- *Positive:* the load path is the shipping path: enrolment, TLS pinning, outbox, batching, backoff and
  heartbeats are the same code the venue runs. A fault found under load is a product fault, not a harness
  fault.
- *Positive:* each simulated PC presents a distinct loopback address, so the server's per-address limiter is
  exercised as designed rather than bypassed or tripped by the harness.
- *Positive:* the `machine_name` override has a real operational use beyond the simulator: a cloned venue
  image can name its PCs deterministically.
- *Negative:* the simulator shares one process and clock. It does not measure service start, SCM control,
  DPAPI custody across separate users, or network contention between hosts; those remain hardware/Stage 13
  questions. It is also compiled into `krida-agent` (a small amount of extra code in the binary), rather
  than a separate crate, because it shares the private runtime modules directly.
- *Rejected:* a standalone traffic generator. It would measure an idealised request loop, not the agent.
- *Rejected:* one process per simulated agent. Startup, teardown and artefact collection would dominate a
  30-second load level, and the process count would measure the test host rather than the server.
- *Not tested by this decision:* actual device notifications through `MockDeviceSource` are model-driven
  and remain no evidence about Win32 SetupAPI behaviour (unchanged from Stage 02).

---

## D-056: The Windows agent ships as a WiX MSI that preserves its configuration

**Status:** Accepted — **Stage:** 13

**Context.** The agent already had an `install`/`uninstall` CLI that registered `KRIDAAgent` and wrote a
default configuration, but it required a developer at the keyboard with the binary in hand. A gaming PC
needs a package that can be copied, hash-verified, installed silently and removed cleanly without
discarding the venue's `agent.toml` on repair or upgrade. The agent's `install` CLI also registers only
the service; the package must additionally seed configuration with an ACL and create an Add/Remove
Programs entry.

**Decision.** `deploy/windows/agent/KridaAgent.wxs` declares a per-machine x64 MSI built by
`scripts/package/build-agent-msi.ps1` with WiX Toolset 3.14 (`candle`/`light`, `WixUtilExtension`), which
is deliberately not vendored. The package:

- installs `C:\Program Files\KRIDA Agent\krida-agent.exe` from the release build;
- registers `KRIDAAgent` as an automatic `NT AUTHORITY\LocalService` service (fully qualified account
  name — `LocalService` alone is refused by `CreateService` with error 1923) with restart-on-failure
  actions configured through `util:ServiceConfig` (three restarts at 5 s, reset 24 h);
- starts the service on install, stops it on both install and uninstall, removes the service and binary
  on uninstall;
- seeds `C:\ProgramData\KRIDA\agent.toml` from `crates/krida-agent/agent.toml.example` with
  `NeverOverwrite="yes"` and `Permanent="yes"`, so an upgrade or uninstall never replaces or deletes
  venue configuration;
- grants `LocalService` modify/delete/create-child and `Administrators` full control on the data
  directory;
- uses `MajorUpgrade` with `AllowSameVersionUpgrades="yes"`.

**Consequences.**

- *Positive:* the package was built warning-free and verified by `test-agent-msi.ps1` in an elevated run
  on Windows: silent install, service account/start path/failure actions (`sc qfailure`), seeded config
  and ACL, health sample and log written by the running service, silent uninstall, service/binary gone,
  `agent.toml` preserved.
- *Positive:* rebuilding the MSI is a single script invocation and the embedded executable and config
  hashes match the release binary and example file.
- *Negative:* WiX is an external prerequisite and the MSI is **not digitally signed**. Operators must
  verify the published SHA-256 sidecar before installing, and SmartScreen/Defender may warn until a
  signing certificate exists (Stage 15).
- *Not tested:* the `-UpgradeMsiPath` in-place major-upgrade path was not driven; only clean install and
  clean uninstall ran. The test asserts the configuration preservation mechanism statically through the
  MSI's `NeverOverwrite`/`Permanent` attributes.
- *Rejected:* a self-extracting script or custom EXE installer. It would duplicate the Windows Installer
  service/repair/rollback semantics and cannot be audited as a declarative package.

---

## D-057: KRIDA Server runs as a LocalService Windows service reading an ACL-protected `server.env`

**Status:** Accepted — **Stage:** 13

**Context.** A venue server must start without a console and without a developer. The console server read
all configuration from process environment variables, which works for `cargo run` but not for a service:
machine-wide environment variables are shared with every local process and are stored in the registry,
including the database password. Logs went only to stdout, which the Service Control Manager discards.
Stopping and replacing a running executable also requires deregistering the service first.

**Decision.** `krida-server` gained a `service` subcommand family
(`install|uninstall|start|stop|status|run`) backed by `crates/krida-server/src/service_host.rs`.
`service install` registers `KRIDAServer` as an automatic `NT AUTHORITY\LocalService` service with
launch arguments `service run`, restart actions at 5 s, 30 s and 60 s, a 24 h reset period and failure
actions enabled on non-crash exits. `service run` dispatches through the SCM and loads its configuration
from `%ProgramData%\KRIDA-Server\server.env` via `Config::from_file`. The file parser shares one lookup
and validation path with `Config::from_env`; blank lines and `#` comments are ignored, keys are restricted
to `[A-Z0-9_]+`, values are taken verbatim after the first `=` (no quoting), and any validation failure
stops the service. `KRIDA_LOG_DIR` adds daily rolling files through `tracing-appender`; failures before
logging starts are appended to `logs\startup-error.log` by the service wrapper. `scripts/deploy/install-server.ps1`
performs the deployment: stops/uninstalls a previous service and waits up to 30 s for it to disappear,
copies binaries and web assets, reuses an existing venue PKI or generates one with `krida-server init`,
sets ACLs (Administrators/SYSTEM full, `LocalService` read/execute on data and PKI, modify on logs, read on
the server leaf cert/key; the CA key is never readable by `LocalService`), writes `server.env` with
Administrators/SYSTEM full and `LocalService` read, creates a `LocalSubnet`-scoped inbound firewall rule
naming the installed executable, and starts the service. `uninstall-server.ps1` is the inverse and keeps
the data directory unless `-RemoveData` is passed.

**Consequences.**

- *Positive:* the database password lives in one ACL-protected file instead of machine environment
  variables; the service runs with least privilege; logs survive a detached console; re-running the
  installer is an upgrade that preserves the venue CA and enrolled agents.
- *Positive:* the full deployment path was verified elevated on Windows, including service account,
  failure actions, ACLs, `server.env`, TLS `/healthz` with the pinned venue CA, plaintext refusal,
  daily log, reinstall preserving PKI hashes, and uninstall removing the service, rule, binaries and data.
- *Negative:* the service is Windows-only; a Linux service unit is not provided because the target venue
  server is Windows. `server.env` is rewritten on every install, so manual edits are lost on upgrade. A
  manual `rotate-server` rewrites `server.key` with the generator ACL and requires regranting
  `LocalService` read (or re-running `install-server.ps1`) — documented in `DEPLOYMENT.md`.
- *Rejected:* storing configuration in registry environment variables or command-line arguments — both
  are readable by other local principals or process listings.

---

## D-058: The server service host is the second permitted `unsafe` boundary

**Status:** Accepted — **Stage:** 13

**Context.** The workspace denies `unsafe` at the crate level. The `windows-service` crate's
`define_windows_service!` macro expands to an `extern "system"` entry point with raw pointers and FFI
registration, which cannot compile under a blanket denial. The agent already had a narrow opt-in for its
Windows platform module.

**Decision.** `crates/krida-server/src/service_host.rs` opts in with `#![allow(unsafe_code)]`; the module
header states that the macro is the only generated unsafe boundary and references this ADR. The rest of
the workspace remains denied. `AGENTS.md` §6 and `DEVELOPMENT.md` §7.1 name this file as the second
permitted exception.

**Consequences.**

- *Positive:* the service host uses the maintained `windows-service` crate instead of hand-written SCM
  FFI, while the exception stays confined to one documented file.
- *Negative:* an `allow` on the whole module also covers any `unsafe` later added to it. Review of changes
  to this file must check that only the macro's boundary remains. A future refactor could narrow the
  attribute to the macro invocation if the crate supports it.

---

## D-059: Close the packaging dependency policy with a licence allow-list entry and a reviewed advisory ignore

**Status:** Accepted — **Stage:** 13

**Context.** Stage 12 left `cargo deny check` failing on two supply-chain policy questions while the task
was performance work: `CDLA-Permissive-2.0` (the licence of `webpki-root-certs` and `webpki-roots`, pulled
transitively by `sqlx-core`) was not on the licence allow-list, and `chrono` 0.4.45 triggers
RUSTSEC-2026-0543 (unmaintained, informational, no fixed release). Both must be settled before packaging
produces release artefacts.

**Decision.** `deny.toml` adds `CDLA-Permissive-2.0` to the licence allow-list with a review note, and
ignores `RUSTSEC-2026-0543` with a note that the advisory is informational and the `chrono` migration
(`krida-core` timestamp type plus `sqlx` integration) is a cross-cutting follow-up outside the deployment
stage. `cargo deny check` then exits 0 with advisories, bans, licences and sources passing. `cargo audit`
remains unchanged — its three entries were already reachability-triaged in `SECURITY.md` §5.4.1: the
`libsqlite3-sys` and `rsa` advisories are outside the built graph and `chrono` has no fixed release.

**Consequences.**

- *Positive:* the packaging gate is green and reproducible; the decision and its rationale live in version
  control rather than in an operator's shell history.
- *Negative:* the `chrono` advisory is suppressed, not fixed. Removing the ignore requires the planned
  timestamp migration; the entry is tracked in `PROJECT_STATUS.md` §19.
- *Negative:* `CDLA-Permissive-2.0` is accepted for the root-certificate data crates; if a future crate
  introduces the licence for code, the allow-list comment must be revisited.

---

## D-060: Run the Stage 14 acceptance scenario with five real agent runtimes and scripted mock devices on one host

**Status:** Accepted — **Stage:** 14

**Context.** The Stage 14 acceptance scenario in the product brief names five gaming PCs and a mouse
disconnect on PC 03. The reference environment has one Windows host, no second physical PC, no switched USB
hardware and no Firefox, WebKit, NVDA or TalkBack installation. Skipping the scenario would leave the
release pipeline unexamined; claiming physical hardware evidence that does not exist would violate
`AGENTS.md` §3.1 and §7.

**Decision.** The acceptance harness lives outside the workspace in `scripts/e2e/`:

- `scripts/e2e/agent` is a standalone Rust crate (`krida-e2e-agent`, own workspace and lockfile) that runs
  one real `Runtime<MockDeviceSource>` per PC with three serial-bearing mock peripherals (mouse, keyboard,
  headset) and a loopback TCP control channel (`unplug`, `plug`, `state`, `shutdown`). Each PC is its own
  process with its own outbox, credential, TLS pinning, enrolment and heartbeat.
- `scripts/e2e/browser-acceptance.mjs` drives the built dashboard in installed Chrome or Edge over the
  Chrome DevTools Protocol with no third-party packages; it signs in through the login form, keeps the
  Alerts screen open and asserts live rows arrive by WebSocket without a reload.
- `scripts/e2e/run-acceptance.ps1` creates a scratch PostgreSQL database and fresh venue PKI, starts the
  release `krida-server.exe` over TLS, runs all thirteen steps against the real server API and the real
  browser UI, and writes timestamps, assertions, logs and screenshots to a work directory. The scratch
  database is dropped and recreated at the start; the development database is never touched.

Three interpretations and tolerances are fixed for the demonstration:

1. KRIDA has no separate PC-create API. Step 2 issues five single-use enrolment tokens through
   `POST /api/v1/enrollment-tokens`; the five PC rows are created when the five agents enrol in step 3.
   That is the product's only registration workflow.
2. Step 4 registers the fifteen peripherals through `POST /api/v1/inventory` (the endpoint the dashboard
   Register dialog calls), using the serials the agents report.
3. The harness shortens presence settle times in its own generated agent configuration
   (`arrival_settle_ms`/`removal_settle_ms` 150 ms, `silent_grace_ms` 1000 ms) and starts the server with
   `KRIDA_HEARTBEAT_SECS=5` and `KRIDA_OFFLINE_AFTER_SECS=10` so a run completes in minutes. Production
   defaults are unchanged, and the built-in `peripheral_removed` alert rule (20 s verification, 300 s
   cooldown) is left untouched so the alert timing exercises the real rule.

**Consequences.**

- *Positive:* the release server, five real agent runtimes, TLS pinning, enrolment, outbox queueing/drain,
  alert lifecycle, WebSocket live push and the dashboard were exercised together reproducibly, with one
  command, on one host.
- *Negative:* the run proves the software pipeline from device decision to dashboard, not SetupAPI
  notification delivery, a physical USB unplug, replug or port change, a real five-PC venue LAN, or
  hardware timing. Those remain explicitly **Not tested** in `PROJECT_STATUS.md` §16.
- *Negative:* the browser run covers Edge (159) in the primary run and Chrome (158) in a supplementary
  run (both Chromium-based). Firefox, WebKit/Playwright, NVDA and TalkBack are **Not tested** on this host
  and remain in the open-items table. The CDP driver launches the browser with
  `--ignore-certificate-errors` because the ephemeral venue CA is not installed in the test account's
  trust store, so browser-side certificate validation is **Not tested**; agent TLS pinning and the
  harness's `curl.exe --cacert` API calls verify the chain instead.
- *Neutral:* the harness is a test script, not a product feature; it is not in the workspace members, not
  packaged into any installer and not reachable from the product binaries.

---

## D-061: Version 1.0.0 uses semantic versioning with a separate protocol version and forward-only migrations

**Status:** Accepted - **Stage:** 15

**Context.** The first commercial release needs a version number that operators can reason about during
upgrades and rollback, and a clear boundary between the product version and the agent/server wire contract.
The repository already carries a `PROTOCOL_VERSION` in `krida-core::meta`, an automatically applied sqlx
migration chain with no down migrations, and several files that must agree on a version (`Cargo.toml`,
`Cargo.lock`, `web/package.json`, the MSI build script default).

**Decision.** The product version starts at **1.0.0** and follows Semantic Versioning. All version sources
are updated together and `scripts/release/build-release.ps1` fails if they disagree. `PROTOCOL_VERSION`
stays a separate integer constant; 1.x releases keep protocol 1 unless a MAJOR release deliberately changes
it. Within 1.x, additive API/config/WebSocket changes are allowed; schema migrations are forward-only, so
rollback requires restoring the matching pre-upgrade database backup rather than running old binaries
against a newer schema. The upgrade order is server first, then agents (MSI), with PKI reuse and no agent
re-enrolment; rollback and deprecation rules are documented in [VERSIONING.md](VERSIONING.md).

**Consequences.**

- *Positive:* one documented source of truth and an automated consistency check; operators have explicit
  upgrade and rollback expectations; the agent protocol is not accidentally coupled to UI/docs releases.
- *Negative:* a breaking protocol or schema change still requires a coordinated MAJOR release and new
  release notes; migration rollback is backup/restore, not a down-migration script.
- *Neutral:* pre-release/RC versions may be used for testing but are not supported releases.

---

## D-062: Release artefacts are deterministic unsigned bundles verified by SHA-256 checksums

**Status:** Accepted - **Stage:** 15

**Context.** Stage 15 asks for release artefacts and checksums. No code-signing certificate is available
and the MSI is already documented as unsigned. Operators still need to detect corrupted or modified
downloads and confirm that a bundle corresponds to a commit and version. A zip is not reproducible if it
records build timestamps or arbitrary file ordering, so rebuilding from the same tree could not be
compared.

**Decision.** `scripts/release/build-release.ps1` packages the built release binaries, built dashboard,
agent config template, deployment/packaging/verification scripts, WiX source and top-level docs into
`dist/release/krida-v<version>-windows-x64/`, writes a `RELEASE-MANIFEST.json` (product, version, tag,
protocol version, target, git commit, source date epoch, dirty flag), a sorted `SHA256SUMS.txt` covering
every file except itself, and a deterministic zip with fixed entry timestamps and sorted paths plus a
`.sha256` sidecar. The script refuses a dirty tree, version mismatches, missing inputs and forbidden
key/certificate/database/env/log files. `scripts/release/verify-release.ps1` verifies the zip sidecar and
entry paths, every checksum, unlisted/missing files, manifest fields, required files, forbidden file types
and private-key markers. Release notes live under `docs/releases/` and are deliberately outside the bundle
to avoid a circular hash dependency; they record the published zip SHA-256 after the bundle is built from a
clean committed tree. Bundles and sidecars are attached to tags/releases and never committed (`/dist/`
ignored). Authenticode/signing is **not implemented**; the documented integrity boundary is the SHA-256
sidecar obtained through a trusted channel.

**Consequences.**

- *Positive:* two builds from the same committed tree produce the same zip SHA-256; tampering, missing or
  extra files and forbidden artefacts are rejected by an executable verifier; the release is small and
  reproducible without WiX installed.
- *Negative:* unsigned binaries/MSI may trigger SmartScreen/Defender warnings; checksum verification relies
  on the sidecar/zip being distributed together over a trusted channel and does not prove publisher
  identity.
- *Negative:* the manifest records the commit that was checked out at build time; the release commit that
  adds `docs/releases/v<version>.md` is a child of that commit and changes only un-packaged release notes.
  This is stated in the release notes and verification instructions rather than hidden.
- *Neutral:* rebuilding the MSI is a separate WiX 3.14 step from the same release commit; it is unsigned
  and has its own `.sha256` sidecar.

---

## D-063: Release documentation is split by task, and the Stage 15 review uses an unprivileged release-bundle deployment

**Status:** Accepted - **Stage:** 15

**Context.** Stage 15 requires administrator, installation and troubleshooting guides plus a demo
environment definition, reviewed against a real deployment. `DEPLOYMENT.md` is already a detailed
deployment runbook (topology, ports, PKI, scripts, verification). The reference host has no elevation in
the Stage 15 session, no WiX installation and no native PostgreSQL server; only the existing Docker
development container and loopback release binaries are available.

**Decision.** Task-oriented guides are added: `INSTALLATION.md` (install path + portable evaluation path),
`ADMINISTRATION.md` (roles, API workflows for accounts/tokens, daily operations, retention, backup/PKI,
maintenance), `TROUBLESHOOTING.md` (symptom-driven diagnosis) and `RELEASES.md` / release notes; existing
`DEPLOYMENT.md` stays the deep deployment runbook and is cross-linked. The demo environment is defined in
`DEMO_ENVIRONMENT.md` as the Stage 14 scripted acceptance harness plus a portable release-bundle evaluation
path. For the Stage 15 documentation review, the guides are exercised on Windows against a **fresh
unprivileged release-bundle deployment** (extracted release bundle, scratch PostgreSQL database, fresh
`krida-server init` PKI, foreground release server on loopback TLS, `krida-bootstrap.exe` owner, real
`krida-agent.exe console` enrolment with a copied CA, health/login/dashboard/API checks, and backup via the
Docker transport where applicable). The elevated service/MSI and native PostgreSQL procedures in the
guides remain grounded in the Stage 13 elevated evidence and are reported as **Blocked** for re-review in
Stage 15, not claimed as re-executed.

**Consequences.**

- *Positive:* an operator has a clear install-to-maintenance path without reading a single runbook; the
  simple evaluation/demo flow is reproducible on any workstation without admin rights.
- *Negative:* the Stage 15 review does not re-run elevated install/uninstall/MSI or native PostgreSQL
  backup/restore; those limitations stay visible in [PROJECT_STATUS.md](PROJECT_STATUS.md) and
  [SUPPORT.md](SUPPORT.md).
- *Neutral:* `krida-cli` remains a planned layout name only; administration workflows use
  `krida-bootstrap.exe`, the server CLI, the HTTP API and the dashboard.

---

## D-064: v1.0.0 support is best effort with explicit exclusions

**Status:** Accepted - **Stage:** 15

**Context.** The product is being released commercially for the first time while several capabilities are
deliberately absent or unverified (notifications, user-management UI, password reset, mobile app, signing,
multi-machine LAN evidence, physical USB evidence, native PostgreSQL path, AT/cross-browser coverage). A
support statement that implied more would mislead venues and create expectations the small team cannot
meet.

**Decision.** `SUPPORT.md` states: current release and immediately preceding MINOR line supported best
effort; no SLA or response commitment unless separately agreed in writing; non-security issues via GitHub
issues and security reports privately via GitHub Security Advisories; v1.0.0 exclusions are listed
explicitly and reference `PROJECT_STATUS.md` known limitations. `SECURITY.md` disclosure text is updated
for v1.0.0 with a best-effort acknowledgement target (five business days) and no public issue path.
Known limitations remain part of the supported baseline until release notes state otherwise.

**Consequences.**

- *Positive:* expectations match what was built and tested; operators know which workflows are API-only and
  which deployment/verification paths were not exercised on the reference host.
- *Negative:* some venue requests (SMS/e-mail alerts, mobile app, password reset, signing) will receive a
  "not in v1.0.0" answer and may require a later stage or separate agreement.
- *Neutral:* no contractual commitment is created by the documentation.

---

## D-065: Mobile companion is a design-only future consumer of the existing API

**Status:** Accepted - **Stage:** 15

**Context.** Stage 15 asks for a documented future mobile architecture with **no application built or
claimed**. The server's auth, RBAC, TLS pinning model and LAN-first constraint directly shape what a phone
client can and cannot do; in particular a private venue CA is not automatically trusted by mobile apps,
mobile push requires internet/cloud services contrary to the product principle, and customers have no
accounts.

**Decision.** [MOBILE_ARCHITECTURE.md](MOBILE_ARCHITECTURE.md) documents the future companion as an
owner/manager consumer of the existing `/api/v1` REST and WebSocket contracts with server-side RBAC
unchanged. It records two unselected client options (thin native/cross-platform app vs responsive/PWA),
venue-CA pinning and certificate-fingerprint confirmation, OS-keystore session storage, no embedded
secrets, no customer app, no remote-control/hidden capability, no background push claim without internet,
phased delivery (design, read-only, alert triage, sessions, hardening), open questions and the explicit
status that **nothing is implemented or claimed**.

**Consequences.**

- *Positive:* future mobile work has a security and compatibility starting point without expanding v1.0.0
  scope; no mobile-only server endpoints or cloud dependencies are introduced.
- *Negative:* there is no mobile alerting while an app/browser is closed; venues must keep watching the
  dashboard for v1.0.0.
- *Neutral:* choosing native vs PWA and any non-cookie auth flow requires a future roadmap stage and
  security review.

---

## D-066: The dashboard refresh uses a self-hosted design system, and accessibility fixes are verified in a browser

**Status:** Accepted - **Stage:** post-1.0.0 dashboard refresh

**Context.** The dashboard was functionally complete but used a generic dark palette and system fonts.
A browser accessibility audit and visual review surfaced concrete defects: the mobile sidebar was an
unlabelled `aside` with no modal semantics or focus containment, dialogs opened from controlled React
state returned focus to `document.body`, the login screen lacked a single `<main>` landmark, and the
account menu's accessible name did not match its visible text. Adding bundled variable fonts also
risked a silent CSP regression: Vite inlined small font subsets as `data:font/woff2` URLs while the
server policy allows `font-src 'self'` only. The request also asked for a professional README with
screenshots and explicit test and audit evidence.

**Decision.**

- Adopt a "night desk" visual system: dark default plus a complete light theme, teal/mint accent,
  shared tokens and primitives, and bundled self-hosted `Manrope Variable` + `JetBrains Mono Variable`
  through `@fontsource-variable/*`. Set `build.assetsInlineLimit: 0` so every font subset is emitted
  as a same-origin file and the CSP stays unchanged (no `data:` fonts, no `unsafe-inline`).
- Keep all data, authorisation and business rules server-authoritative. The refresh changes
  presentation and accessibility only; no API contract or route permission changed.
- Fix accessibility findings at the primitive: the login screen wraps both panels in one `<main>`;
  `Menu` takes an optional `label`, and the account trigger uses its visible text plus an `sr-only`
  "Account menu" suffix; `Dialog` captures its opener when mounted from controlled state
  (`useInsertionEffect`) and restores focus in `onCloseAutoFocus`; the mobile drawer is a labelled
  `role="dialog" aria-modal="true"` element with initial focus on close, a Tab trap, Escape/overlay/close
  dismissal and focus return to the menu button.
- Add unit tests for controlled and triggered dialog focus return and for the modal mobile drawer.
- Refresh `README.md` with a full screen gallery sourced from `docs/screenshots/` (23 optimised WebP
  images, about 1.2 MiB) and record the browser audit method and limitations.

**Consequences.**

- *Positive:* 17 dashboard states have 0 axe-core violations (WCAG 2.0/2.1 A/AA, WCAG 2.2 AA and
  best-practice rules) and 0 unexpected runtime console errors in headless Chrome against the release
  server; 18 keyboard/focus/theme checks pass; the UI suite is 14 files / 124 tests; the bundle stays
  within budget (203.7 KiB JS, 9.7 KiB CSS, 162.3 KiB entry); screenshots are captured from the release
  server over loopback TLS with API-seeded demo data.
- *Negative:* the browser audit and capture harnesses were scratch tooling run manually against a
  seeded local release server, not part of `pnpm test`; the manual procedure is recorded in
  `TESTING_STRATEGY.md`. Firefox/WebKit and NVDA/TalkBack were unavailable and remain **Not tested**.
- *Neutral:* `axe-core` is a devDependency only; the two font packages add to the dependency graph and
  shipped assets, not to runtime network calls. A future browser-test CI job would formalise the
  current manual harness.

---

## D-067: Dashboard assets are gzip-compressed at the same origin, and only marked assets

**Status:** Accepted · **Post-1.0.0** (2026-12-16)

**Context.** D-040 deferred compression because it was not a Stage 07 requirement, leaving a cold
dashboard load around 583 KiB where the gzipped bundles were around 173 KiB. On a venue LAN or Wi-Fi
that is the largest remaining daily-use cost of the dashboard. A generic compression layer applied to
every response would change the API response contract (framing and `Content-Length`), add
`Vary: Accept-Encoding` to dynamic responses and spend CPU compressing data that is not beneficial
(already-compressed fonts and images) or, worse, dynamic authenticated content.

**Decision.** Enable `tower-http` `CompressionLayer` with the `compression-gzip` feature and a predicate
that requires both `SizeAbove::new(web::MIN_COMPRESS_BYTES)` (256 bytes) and `web::should_compress`.
`web::asset_response` attaches a `CompressibleAsset` marker extension; `should_compress` checks that
marker and a text, JSON or SVG content type. `index.html`, `theme-init.js`, JavaScript, CSS, SVG and
source maps are therefore eligible; `.woff2`, images, API JSON and error bodies are not. The layer sits
inside `security_headers` so every defensive header remains outermost, and `tower-http` sets
`Content-Encoding: gzip` plus `Vary: Accept-Encoding` only when gzip is negotiated. Clients that omit
`Accept-Encoding` or offer only another coding receive identity bytes.

**Consequences.**

- *Positive:* built dashboard transfer is gzip-negotiated without a reverse proxy. A headless Chrome
  cold load over loopback TLS against the release server moved 623,610 bytes decoded to 202,541 bytes
  encoded (document plus recorded resource entries, including `/api/v1/auth/me` and the font).
- *Positive:* API responses remain unencoded with their existing framing, so the API contract does not
  change and no dynamic authenticated response is compressed (no BREACH-style compression oracle).
- *Positive:* immutable cache and security headers are unchanged; `Vary: Accept-Encoding` keeps shared
  caches from serving a gzip representation to a client that cannot decode it.
- *Negative:* only gzip is enabled (no Brotli), and assets below 256 bytes stay identity because gzip
  overhead exceeds the saving.
- *Tested:* unit predicate test plus an integration test that decodes gzip with `flate2`, checks
  identity negotiation for absent, `identity` and `br`, checks the shell and asset headers, and asserts
  fonts, tiny files, `/healthz` and missing-asset 404s stay unencoded.

## D-068: Dashboard administration and password change stay server-authoritative, and Zod runs jitless under the strict CSP

**Status:** Accepted · **Post-1.0.0** (2026-12-16)

**Context.** The §20 daily-operation gap left operator accounts and enrolment tokens API-only and gave an
operator no way to change their own password. Closing it touches three sensitive areas: account
administration (a place where a UI could be tempted to decide access), session lifecycle (a password
change must not leave a stolen session alive), and password verification cost (Argon2id is deliberately
expensive and must not become an unthrottled oracle for a stolen session). Separately, browser
verification during this scope found that Zod 4 probes `new Function` once at schema parse time to enable
its JIT; under `script-src 'self'` the probe is caught and falls back to the interpreter, but the browser
still reports a CSP violation for it, so a clean CSP console was impossible without a change.

**Decision.**

- Add `POST /api/v1/auth/password` with `Access::Session` and body `{current_password, new_password}`.
  The new password is validated to 12-256 characters before any expensive work and must differ from the
  current one (`password_unchanged`). The current password is required even with a valid session, is
  verified against Argon2id, and failures use the same per-email login throttle as sign-in so a stolen
  session cannot guess faster than a login attack. Success updates the hash and deletes every other
  session for that account in one transaction while keeping the calling session, then writes
  `user.password_change` with `{revoked_sessions}`. Both fields are redacted in `Debug`. The route is
  classified `RateClass::Login`, sharing the per-address login CPU budget.
- Add the lazy-loaded `/administration` screen, split by permission rather than role name: the
  **Operator accounts** card requires `manage_users`, the **Enrolment tokens** card requires
  `manage_devices`, and the sidebar entry is shown when either is held. The server enforces every
  endpoint; the UI only avoids showing controls the caller cannot use. Self and inactive rows have no
  deactivate control (the server also refuses self-deactivation), operator email is trimmed and
  lower-cased before sending, and a new token is shown once in a reveal dialog whose plaintext is
  discarded from React state on close. **Change password** is in the account menu for every signed-in
  operator.
- Configure `z.config({ jitless: true })` before any schema parse in `web/src/lib/api/schemas.ts` so
  Zod never probes `new Function`. The CSP is unchanged (`script-src 'self'`, no `unsafe-eval`).
- The shared table scroll wrapper becomes a keyboard tab stop (`tabIndex={0}` with a focus ring) so a
  keyboard user on a narrow screen can reach columns past the right edge; axe flagged the scrollable
  region otherwise.
- In the HTTP authorisation matrix test, give the harness a larger login budget for that test only:
  the matrix probes every login-class route per role and anonymously on top of its four sign-ins, and
  the assertion is about authorisation, not the flood limiter (which has its own test).

**Consequences.**

- *Positive:* accounts, enrolment tokens and self-service password change are operable in the dashboard
  without weakening server authority; deactivation and password change revoke other sessions
  immediately; a stolen session alone cannot change the password.
- *Positive:* the dashboard and its dialogs run under the unchanged strict CSP with zero CSP reports;
  schema responses are still validated through the same Zod schemas, only the JIT fast path is
  disabled, which is immaterial at dashboard response sizes.
- *Negative:* there is still no administrative password reset, email recovery, account reactivation,
  role-edit screen or manual token revocation; deactivation is one-way through the API, and a
  deactivated account keeps its email reserved. These are listed as known limitations rather than
  hidden.
- *Negative:* password change adds another Argon2id path; it shares the per-email login throttle and
  per-address login budget, so a shared-NAT venue with heavy failed password changes can hit the same
  10-per-minute login class as sign-in.
- *Tested:* server unit tests (`ChangePasswordBody` redaction, rate-limit classification), HTTP
  integration tests for password change (wrong current password, unchanged password, weak password,
  session revocation keeping the caller, audit entry) and the full role/route matrix; web Vitest suite
  15 files / 149 tests; headless Chrome CDP harness 35/35 checks covering operator create, duplicate
  refusal, deactivation and live-session revocation, one-time token reveal discarded from DOM, password
  change error and success, other-session revocation, audit entries and 390 px mobile layout; axe-core
  0 violations on the six new states (23 states across audits); separate CSP probe 0 violations on
  `/administration` and its dialogs, `/settings` and `/inventory`. Bundle: JS 207.6 KiB (budget 210),
  CSS 9.7 KiB (budget 20), entry 166.0 KiB (budget 180).

---

## D-069: The server enforces a credential age ceiling and accepts an expired credential only for rotation

**Status:** Accepted · **Post-1.0.0** (2026-12-16)

**Context.** D-034 left rotation entirely to the agent's local `credential.bin` file age, with the server
never expiring an agent credential. That covers a compliant agent with a sane clock, but a stopped agent,
a clock jump, or an operator wanting to force rotation on a schedule had no server-side enforcement. A
plain 401 is not enough to add expiry: the agent treats every 401 as a revoked/unknown credential,
deletes its sealed file and stops or re-enrols, so expiring a credential without a distinct signal would
turn a routine rotation into fleet-wide re-provisioning. Conversely, accepting an expired credential on
every route would make the ceiling meaningless.

**Decision.**

- Add `KRIDA_CREDENTIAL_MAX_AGE_HOURS` (default **1440 h / 60 days**, validated at startup to `1..=8760`;
  `Config.credential_max_age`). The agent's own default rotation remains 720 h (30 days), so the server
  ceiling leaves one full missed agent rotation before it intervenes. The installer writes the variable
  from its `-CredentialMaxAgeHours` parameter (default 1440).
- Compute credential age from a server timestamp only: `COALESCE(credential_rotated_at, enrolled_at)`,
  selected together with the PC id by `store::find_agent_credential` for an unrevoked credential. A
  credential is expired when `now - issued_at >= max_age`; the boundary counts as expired, and a future
  timestamp caused by server clock skew is not treated as expired. No agent-supplied time is involved.
- `AgentAuth` (heartbeat, events and any future ordinary agent route) rejects an expired credential
  with `401` and the distinct stable code `credential_expired` (`ApiError::CredentialExpired`).
  Extraction still performs no writes, so an expired or otherwise rejected request cannot refresh
  `last_seen_at`.
- `AgentCredential` is the unexpired-agnostic extractor that requires a valid, unrevoked credential and
  returns its issue time; only `POST /api/v1/agent/credential/rotate` uses it. An expired but unrevoked
  credential may therefore rotate, proving possession of the secret it is replacing. A revoked or
  replaced credential remains `401 unauthorized` and cannot rotate.
- The agent's transport parses the exact `credential_expired` code into
  `TransportError::CredentialExpired`, distinct from `Unauthorized`: it is not retryable in the network
  sense but is not terminal — `needs_enrolment()` is false. `Link` keeps the credential and sets
  `rotation_required`; the next poll (after a one-second pause) forces `try_rotate` regardless of the
  local file clock. A successful rotation clears the flag, replaces the sealed file and installs the
  new secret; a failed rotation leaves it set for retry. Revoked/unknown credentials keep the existing
  delete-and-re-enrol or terminal `Rejected` behaviour.

**Consequences.**

- *Positive:* an operator can force rotation by lowering the ceiling without waiting for agent clocks,
  while a compliant agent rotates itself first and never notices the ceiling. Existing enrolled PCs
  older than the ceiling recover by rotating on their next poll rather than needing re-enrolment.
- *Positive:* the ceiling does not weaken revocation: every lookup still filters `revoked_at IS NULL`,
  and a revoked credential cannot rotate. Refused calls cannot fake liveness.
- *Positive:* no schema migration was needed; `pcs.enrolled_at` and `pcs.credential_rotated_at` already
  carry the server-side issue time.
- *Negative:* a stolen credential remains a bearer secret until revoked; expiry bounds its lifetime only
  to the configured ceiling and does not detect a clone in use alongside the real agent (T-05).
- *Negative:* a tighter ceiling than the agent's `rotate_after_hours` causes one refused heartbeat or
  batch per rotation (one-second pause, then rotation, then the next call succeeds). That is deliberate
  and test-pinned.
- *Tested:* server unit tests for the expiry boundary/config validation/401 code, agent unit tests for
  code classification and `Link` rotation-not-rejection, and a real-PostgreSQL HTTP integration test
  proving an expired credential is refused on heartbeat and ingest with `credential_expired`, does not
  refresh `last_seen_at`, may rotate, stops working after rotation, and yields a working fresh credential
  even though `enrolled_at` stays old.

---

## D-070: The runtime compacts the outbox hourly when `redb` reports mostly free space

**Status:** Accepted — **Post-1.0.0** (2026-12-16)

**Context.** D-023 recorded that `redb` reuses freed pages but does not return tail space after a
delete, so the outbox keeps its high-water file size. Stage 12 quantified the growth at roughly 38 MiB
for the default 50 000-event cap. That is acceptable while the queue is full, but a gaming PC that
queues through a long outage and then drains would keep that footprint until the file is deleted. `redb`
2.6.4 provides `Database::compact(&mut self)`, which moves pages down and truncates trailing free space,
but it requires exclusive database access and rewrites the file; running it on every tick, or on a
freshly created file whose fixed layout is already about 1.5 MiB, would waste I/O without reclaiming
anything.

**Decision.**

- Add `Outbox::compact(&mut self) -> Result<CompactionReport, AgentError>` wrapping
  `Database::compact()`. The report records `before_bytes`, `after_bytes` and whether `redb` performed
  a pass; `redb` can report a pass even when the file cannot shrink further.
- Add `Outbox::compact_if_needed(&mut self)`. It skips files smaller than **4 MiB**. For a larger file,
  it reads `DatabaseStats` through a write transaction that is aborted without writing, and compacts
  only when `fragmented_bytes > stored_bytes * 2 + 512 KiB`. The floor and slack absorb `redb`'s fixed
  metadata, geometric growth and mostly-live pages, so a queue near its cap is not rewritten hourly.
- The runtime checks compaction on an hourly timer (`COMPACTION_CHECK_SECS = 3_600`), with the first
  check on the startup tick, immediately after the transport poll has closed its transactions. A
  compaction counts in `Counters::compactions` only when `after_bytes < before_bytes`; a no-op pass is
  silent. A failed check logs a warning and is retried at the next hourly check without stopping
  monitoring or delivery.
- No configuration knob, schema change or protocol change is introduced.

**Consequences.**

- *Positive:* a file that grew during a backlog returns close to its layout floor after the queue drains,
  while data still queued is preserved byte-for-byte and sequence numbering continues after reopen.
- *Positive:* a fresh, small or mostly-live outbox is not rewritten; startup and hourly checks cost a
  metadata read in the common case.
- *Negative:* a file below 4 MiB or with fragmentation under the threshold keeps its high-water mark.
  Compaction pauses the single runtime loop during the rewrite; that pause was not measured at the full
  50 000-event cap.
- *Tested:* `outbox::tests::compaction_reclaims_space_after_acknowledgement_and_keeps_remaining_events`
  grows the file past the threshold with 32 large events, verifies a fully-live file is not compacted,
  acknowledges all but one, asserts the sparse file shrinks below half and under 4 MiB, verifies the
  remaining event and next sequence number, and reopens the database;
  `outbox::tests::compaction_does_nothing_for_a_small_outbox`; and
  `service::tests::the_runtime_compacts_a_sparse_outbox_on_its_first_tick` verifies the first-tick
  compaction, data preservation and hourly deferral. `PROJECT_STATUS.md` §26 records the gate.
- *Revisit if:* a release measurement at the 50 000-event cap shows the compaction pause is material, or
  operators need to tune the threshold.

---

## D-071: Concurrency guarantees are verified by holding the database lock and observing queued HTTP requests

**Status:** Accepted — **Post-1.0.0** (2026-12-16)

**Context.** Stage 08 implemented asset assignment under `SELECT … FOR UPDATE` and Stage 10 settled
one live session per PC with the partial unique index `customer_sessions_active_pc_key`, but both
were verified only by sequential tests. The §19 open items recorded the assignment race and concurrent
session start as not driven. Two requests fired at the same instant without synchronisation do not
prove an overlap: the first may finish before the second begins, so the test would pass even if the
lock or index were removed.

**Decision.**

- Hold the relevant lock in a test transaction: the asset row with `SELECT … FOR UPDATE`, or
  `LOCK TABLE customer_sessions IN SHARE MODE` for session starts.
- Spawn two HTTP requests against the in-process router and wait, bounded at 10 seconds, for
  `pg_stat_activity` to report both request backends in `wait_event_type = 'Lock'` running the expected
  statement. Observe through a separate pooled connection, not the blocker's transaction.
- Release the blocker and assert the resulting HTTP statuses, stored row, active-session list and audit
  trail: both assignments succeed with `previous_pc_id` chaining from `null` to the first PC and then
  from the first PC to the second, or one session start succeeds and the other returns `409
  session_active` with one live row and one `session.start` audit entry.
- Keep both tests in the real-PostgreSQL HTTP integration suite behind `KRIDA_TEST_DATABASE_URL`; no
  production code, schema, protocol, permission or client-side rule changes.

**Consequences.**

- *Positive:* the tests fail if the row lock or the partial unique index is removed, and they do not
  depend on sleeps or request timing. The overlap itself is observed in PostgreSQL before either
  request is allowed to proceed.
- *Positive:* no new dependency, configuration knob or mock is introduced; the tests use the product's
  HTTP router and real SQL.
- *Negative:* the tests depend on the PostgreSQL test role being able to read `pg_stat_activity` for
  the other backends and on the expected SQL text. If the observation role cannot inspect other
  sessions, the query must move to `pg_locks`.
- *Negative:* two operators ending one session at once, and the live-channel/socket races, remained
  untested by this decision; the live-channel caps were subsequently driven by D-073 and the
  session-end race by D-074. These tests cover only the two §19 items.
- *Tested:* `concurrent_assignments_of_one_peripheral_are_serialised` and
  `concurrent_session_starts_on_one_pc_leave_one_active_session`; `TESTING_STRATEGY.md` §6.5 and
  `PROJECT_STATUS.md` §27 record the gate.
- *Revisit if:* PostgreSQL permissions or the session-start SQL shape make the `pg_stat_activity`
  observation unstable, or if an integration layer replaces the direct HTTP router calls.

---

## D-072: Fleet-change announcements are verified at the server socket boundary

**Status:** Accepted — **Post-1.0.0** (2026-12-16)

**Context.** Stage 08 added `fleet.changed` to the live channel: inventory, session, settings and PC
routes call `live::announce_fleet` after a successful mutation, and the dashboard invalidates its query
caches on receipt. The client parser was pinned by `web/src/lib/api/live.test.ts`, and alert delivery was
covered end to end by `an_alert_reaches_the_dashboard_as_it_is_raised_and_changed`, but the §19 open
item recorded that no test drove a subscribed socket through a `fleet.changed` mutation.

**Decision.**

- Add `fleet_changes_reach_a_subscribed_dashboard_socket` to the real-PostgreSQL HTTP integration suite.
  It opens a ticketed WebSocket through the real router on an ephemeral loopback port, consumes `hello`,
  and drives asset registration, assignment, a refused duplicate registration, a session start, a policy
  update and a PC revocation through HTTP.
- Assert the next frame on the same socket matches the exact `fleet.changed` JSON and scope for each
  successful mutation (`assets`, `sessions`, `settings`, `pcs`), and place the refused mutation before
  the session start so any erroneous frame from it would arrive ahead of `sessions` and fail.
- Keep the check server-side and deterministic rather than adding a second browser tab or a timing
  sleep; the existing client test pins the parse contract, and the channel carries no row payload to
  compare beyond `type` and `scope`.
- No production code, schema, protocol, route permission, configuration or dependency changes.

**Consequences.**

- *Positive:* the server-side round trip from mutation to subscribed frame is now exercised for every
  defined scope, and a broken `announce_fleet` call or misplaced publish becomes a failing test rather
  than a missing refresh in a real tab.
- *Positive:* the failed-mutation ordering check catches an announcement made before validation or on
  an error path without relying on a timeout.
- *Negative:* the test still does not watch a second browser tab, so React Query invalidation on frame
  receipt remains covered only by the client unit test and code review.
- *Negative:* live-channel socket/ticket caps under load remained untested in §19 when this was written;
  D-073 closed that item.
- *Tested:* `fleet_changes_reach_a_subscribed_dashboard_socket`; `TESTING_STRATEGY.md` §6.6 and
  `PROJECT_STATUS.md` §28 record the gate.
- *Revisit if:* a second dashboard browser scenario is added to the automated end-to-end harness, or
  if `fleet.changed` gains a payload that needs contract assertions beyond `type` and `scope`.

---

## D-073: Live-channel ticket and socket caps are enforced with stable 503 refusals and verified at their bounds

**Status:** Accepted — **Post-1.0.0** (2026-12-16)

**Context.** Stage 07 bounded the live channel at 1 024 outstanding tickets and 64 open sockets and
wrote those bounds into `LiveHub`, but no test drove either bound. `issue_ticket` returned an untyped
`anyhow::Error`, so `POST /api/v1/auth/ws-ticket` mapped a full ticket store to `500 internal_error`
along with entropy and lock failures, conflating capacity with a server defect. The §19 open item
recorded the caps as unverified bounds.

**Decision.**

- Give ticket issuance a typed `TicketError { Capacity, Poisoned, Entropy }` and add
  `ApiError::ServiceUnavailable`, mapped to HTTP `503` with the stable code
  `live_ticket_capacity` and a safe message; lock and entropy failures remain `500 internal_error`.
  The existing socket-cap refusal stays `503 live_at_capacity`.
- Drive the ticket bound through the real router and WebSocket upgrade in
  `the_live_ticket_cap_is_enforced_and_released`: seed 1 023 tickets directly inside one 30-second TTL
  window, race four `POST /api/v1/auth/ws-ticket` requests for the last slot, assert one `200` and three
  `503 live_ticket_capacity`, redeem the admitted ticket on a real socket, verify replay returns `401`
  while saturated, verify redemption frees one slot and the next issuance succeeds, then refill and
  verify `503` again.
- Drive the socket bound in `the_live_socket_cap_is_enforced_and_released`: open 64 real ticketed
  sockets, consume each `hello`, attempt four concurrent extra handshakes and assert all are refused
  with `503 live_at_capacity` without changing the connection count, deliver `fleet.changed` to all 64
  sockets, close one and verify its permit is released and a replacement connects, then close all and
  verify the count returns to zero.
- Keep the over-cap handshake consuming its single-use ticket (ticket redemption still precedes the
  connection permit check); the tests request fresh tickets after refusals, and the documentation
  records the client obligation. No schema, protocol frame, route permission, configuration or
  dependency changes; the only HTTP contract change is that over-cap ticket issuance becomes
  `503 live_ticket_capacity` instead of `500 internal_error`.

**Consequences.**

- *Positive:* capacity is now distinguishable from a server fault with a stable `503` code and safe
  message, and both bounds, their refusal paths and their release paths are exercised through real
  HTTP/WebSocket upgrades against PostgreSQL.
- *Positive:* replay semantics remain `401` even while the ticket store is saturated, and delivery to
  all 64 sockets proves they are subscribed rather than merely counted.
- *Negative:* the tests run on a debug build over loopback with server-side clients and do not combine
  the caps with simulated-agent ingestion; sustained churn and latency at a full channel remain
  unmeasured.
- *Negative:* 1 023 tickets are seeded directly through `LiveHub::issue_ticket` rather than over HTTP to
  keep all tickets inside one TTL window; the last-slot race, refusal, redemption and downstream
  issuance all traverse the HTTP route.
- *Tested:* `capacity_maps_to_503_with_a_stable_code`,
  `the_live_ticket_cap_is_enforced_and_released`,
  `the_live_socket_cap_is_enforced_and_released`; `TESTING_STRATEGY.md` §6.7 and
  `PROJECT_STATUS.md` §29 record the gate.
- *Revisit if:* the ticket TTL or caps change, the channel gains a shared/distributed store, or an
  integration test starts driving browser clients alongside agent load.

---

## D-074: Session-end concurrency is verified by holding the row lock and observing queued HTTP ends

**Status:** Accepted — **Post-1.0.0** (2026-12-16)

**Context.** `sessions::end` reads the session, computes the desk snapshot, then calls
`store::end_customer_session`, whose `UPDATE ... WHERE ended_at IS NULL` decides the race in PostgreSQL.
D-071 left two operators ending one session at once untested. Firing two ends without synchronisation
would not prove both requests reached the update while the row was still live, nor that only the winner
wrote a desk snapshot and audit entry.

**Decision.**

- Add `concurrent_session_ends_leave_one_winner_and_one_audit_entry` to the real-PostgreSQL HTTP
  integration suite. It enrols a PC with one registered and attached keyboard, signs in two technicians,
  starts a session, and locks its `customer_sessions` row with `SELECT id ... FOR UPDATE` in a blocker
  transaction.
- Spawn two `POST /api/v1/sessions/{id}/end` requests carrying different valid reasons and notes, wait
  through `pg_stat_activity` until both request backends are blocked on `UPDATE customer_sessions`
  (10 s bound), then release the row.
- Assert one `200` and one `409 session_ended`; the winner's response, stored `end_reason`, `end_note`
  and `ended_by`, and the single `session.end` audit row all name the winner's input and operator; the
  desk snapshot has one `verified` entry; and the active-session list reports total `0`.
- Keep the test in the integration suite behind `KRIDA_TEST_DATABASE_URL`; no production code, schema,
  protocol, route permission, configuration or dependency changes.

**Consequences.**

- *Positive:* the conditional update, desk-snapshot write and single audit entry are now exercised under
  a proven overlap; removing the `ended_at IS NULL` guard or the loser's conflict response fails the
  test.
- *Positive:* reuses the deterministic lock-observation harness from D-071 without sleeps or mocks.
- *Negative:* the test runs on the debug build over loopback against the in-process router, not through
  two real browser sessions or multiple server processes.
- *Negative:* it relies on the PostgreSQL test role reading `pg_stat_activity` and on the blocked SQL
  text; a restricted role would need the observation moved to `pg_locks`.
- *Tested:* `concurrent_session_ends_leave_one_winner_and_one_audit_entry`;
  `TESTING_STRATEGY.md` §6.5 and `PROJECT_STATUS.md` §30 record the gate.
- *Revisit if:* the end handler changes transaction boundaries or side effects, or an integration layer
  replaces the direct HTTP router calls.

---

## D-075: Dropped TCP and live-ticket reconnect are covered at the transport boundary, with a generation guard on the dashboard client

**Status:** Accepted — **Post-1.0.0** (2026-12-16)

**Context.** The §19 item recorded that the Stage 12 recovery drills killed the server process or stopped
PostgreSQL, but never dropped a TCP connection while the process stayed healthy, and that a dashboard
socket reconnect racing ticket redemption was unexercised. `LiveClient` fetched a single-use ticket
asynchronously; if `stop()` and `start()` occurred while that fetch was in flight, the old fetch could
resume after the restart, open a second socket beside the new one, or schedule a retry for a dead cycle.

**Decision.**

- Add an explicit start/stop generation to `web/src/lib/ws/client.ts`. Every await continuation, socket
  callback and retry timer checks the generation, so an abandoned ticket fetch or old socket cannot
  create a socket or retry after `stop()`/`start()`.
- Add Vitest coverage in `web/src/lib/ws/client.test.ts` for a fresh ticket when a handshake drops
  before opening, a stale ticket fetch resolving after stop/restart (no second socket), and a stale
  ticket fetch rejecting after stop/restart (no transport error or retry).
- Add `a_dropped_live_tcp_connection_frees_its_permit_and_a_fresh_ticket_reconnects` and
  `concurrent_redemptions_of_one_live_ticket_admit_exactly_one_socket` to
  `crates/krida-server/tests/http.rs`: drop a live WebSocket's TCP stream without a close frame while
  the server is healthy, assert the permit returns to zero, old-ticket replay is `401`, `/healthz`
  remains `200`, and a fresh ticket's socket receives `hello` and a later `fleet.changed`; race four
  redemptions of one ticket and assert exactly one socket and three `401` refusals.
- Add `crates/krida-agent/tests/dropped_tcp.rs`, which drives the real `reqwest` transport and `Link`
  scheduler against a loopback TCP listener that reads the complete event batch, stays up and closes
  the connection before any response; assert one retry after backoff, two events delivered once, the
  outbox drained, and the failure/batch counters. `rcgen` is added only as an agent dev-dependency to
  generate the placeholder CA PEM the transport constructor requires.
- No schema, protocol, route permission or production dependency changes; the only production change is
  the `LiveClient` generation guard.

**Consequences.**

- *Positive:* the client can no longer double-connect after a rapid stop/start during a ticket fetch;
  the server proves dropped-socket permit release and single-use redemption under a concurrent race;
  the agent's real transport proves retry and outbox retention when a healthy listener drops TCP.
- *Positive:* `rcgen` was already in `Cargo.lock` for `krida-server`; adding it as a dev-dependency
  introduces no new crate version and no new advisory.
- *Negative:* the agent test uses a loopback plain-HTTP listener and a generated placeholder CA, not
  the full release server and TLS; the server tests run on the debug build over loopback; the browser
  tests use a fake socket. A release-binary, multi-agent dropped-TCP drill with database row deltas
  remains **Not tested**.
- *Tested:* `a_dropped_tcp_connection_is_retried_and_queued_events_are_delivered_once`,
  `concurrent_redemptions_of_one_live_ticket_admit_exactly_one_socket`,
  `a_dropped_live_tcp_connection_frees_its_permit_and_a_fresh_ticket_reconnects`, and the `LiveClient`
  client tests; `TESTING_STRATEGY.md` §6.8 and `PROJECT_STATUS.md` §31 record the gate.
- *Revisit if:* `LiveClient` gains another asynchronous step in the connect path, the live socket stops
  using single-use tickets, or a release-build network-drop drill is added.

---

## D-076: A capped export asks for one extra row and marks a shortened CSV file

**Status:** Accepted — **Post-1.0.0** (2026-12-16)

**Context.** `/events/export` and `/audit/export` are capped at 20 000 rows and both screens warn
before download, but the downloaded file itself carried no sign that it was incomplete. A file copied
to a police report or an insurance claim could circulate without the warning that existed only on the
screen that produced it. The cap's exact boundary had also never been exercised: an export query
asked for exactly 20 000 rows, so it could not distinguish a complete 20 000-row result from a
truncated one.

**Decision.**

- Both export handlers request `MAX_EXPORT_ROWS + 1` rows from the same bounded store query. If the
  extra row is present, they keep the first 20 000 rows and append one CSV marker row whose first cell
  is `# TRUNCATED` and whose second cell states the cap and tells the operator to narrow the filter.
  The marker row has the same column count as its header (six for events, seven for audit), is passed
  through the same RFC 4180/formula-guard CSV writer, and is never added to a complete file.
- The `events.export` and `audit.export` audit records include `rows` (the rows actually written) and
  `"truncated": true|false`, so the server records what it produced.
- Add a real-PostgreSQL HTTP test that seeds 20 001 matching events for one PC and 20 001 matching audit
  entries, exports both, and asserts the header, exactly 20 000 data rows, the final marker row and
  its column count, plus the audit metadata. A unit test fixes the marker shape for both headers.
- Update the dashboard cap warnings to say a shortened file ends with a `TRUNCATED` row.

**Consequences.**

- *Positive:* a truncated export now says so in the file, in its server audit entry and on the screen
  that offered the download; a complete 20 000-row file has no marker.
- *Positive:* the cap boundary is exercised with both endpoints through the real router, database and
  CSV serializer.
- *Negative:* the export query reads one row beyond the old cap (20 001 instead of 20 000); callers
  that parse CSV mechanically must recognise the final marker row when `# TRUNCATED` appears in its
  first cell. Latency at 20 000 rows under concurrent load remains **Not tested**.
- *Tested:* `an_export_past_the_cap_stops_at_the_limit_and_marks_the_file_truncated`,
  `truncation_marker_has_the_same_columns_as_the_header`; `TESTING_STRATEGY.md` §6.9 and
  `PROJECT_STATUS.md` §32 record the gate.
- *Revisit if:* the export cap changes, an endpoint gains a different column count, or streaming
  exports replace the cap.

---

## D-077: Alert rules carry separate severities outside and during a customer session

**Status:** Accepted — **Post-1.0.0** (2026-12-16)

**Context.** Stage 06 left session-scoped severity blocked because no customer-session domain existed.
Stage 10 added sessions and linked them to its own alerts, but every event-driven rule still used one
`severity` per kind. The same peripheral removal therefore looked equally urgent on an idle bench and
during a paid rental, and an operator could not distinguish "went quiet overnight" from "went quiet
mid-rental" without changing the rule for everyone. `AlertKind::default_severity()` had kept the old
shipped values, including `critical` for `peripheral_removed` and `repeated_removals`.

**Decision.**

- Each `alert_rules` row carries two severities: `severity` (no live customer session on the PC) and
  `session_severity` (a customer session with `ended_at IS NULL` exists on that PC). Migration
  `0009_session_alert_severity.sql` adds the column, updates untouched seeded rows (`updated_by IS NULL`
  and still carrying the old seed severity) to the new defaults, copies the existing severity for every
  remaining row, then makes the column `NOT NULL` with a `CHECK` constraint. Operator-calibrated rules
  keep their value in both contexts unless the operator changes each context separately; an untouched
  row whose updating operator was later deleted also keeps a non-seed severity.
- New built-in defaults: `peripheral_removed`, `repeated_removals`, `unknown_device`, `pc_offline` and
  `peripheral_moved` are `warning` outside a session and `critical` inside one. `session_interrupted`
  stays `warning`, `session_disconnected` stays `critical`, `session_equipment_missing` stays
  `warning`, and `tamper_suspected` stays `critical` in both contexts.
- `alerts::raise` asks `store::active_session_for_pc` after its cooldown check, picks
  `AlertRuleRecord::severity_for(in_session)`, records the live session id in `alerts.session_id`, and
  includes `session_id` in the `alert.created` audit metadata. An alert created with the same dedupe key
  before a session started stays open and keeps the severity it was created with, matching the rule
  that changing policy never rewrites existing alerts. The session layer's own shortfall and policy
  alerts use the in-session severity and remain linked to their session.
- `GET /api/v1/alert-rules` returns `severity` and `session_severity` with `default_severity` and
  `default_session_severity`. `PATCH /api/v1/alert-rules/{kind}` accepts `session_severity`, validates
  both severities against the same values, audits both values and accepts `session_severity` alone.
- The dashboard settings table shows both columns, and `RuleDialog` edits both contexts; the dialog
  description states the built-in pair. Zod schemas and the API client require the two new fields.
- Tests cover the core defaults, migration backfill and constraint (isolated schema with legacy rows),
  engine behaviour for the same removal on a rented and an idle PC plus the linked session and audit
  fields, HTTP rule persistence/validation/audit, the session-equipment shortfall using the in-session
  severity, the schema boundary and the rule dialog.

**Consequences.**

- *Positive:* a removal or offline PC during a live rental pages as `critical` by default while the same
  event outside a session stays `warning`, without duplicating rules or asking the agent for context.
- *Positive:* every alert now records the session that was live when it was raised, and the rule API
  and UI expose both contexts with their built-in defaults.
- *Negative:* an untouched venue upgrading through 0009 adopts the lower outside-session default for
  `peripheral_removed` and `repeated_removals`; an operator that relied on the old always-critical
  behavior must set `severity` back to `critical` explicitly. This is a deliberate default change, not a
  silent per-kind override. The session lookup adds one database query only to alert creation, after
  cooldown suppression.
- *Negative:* a session that ends between the alert's condition being observed and the alert being
  raised is treated according to the row state at creation time; the engine does not retroactively
  re-severity an alert when a session starts or ends.
- *Tested:* `theft_class_alerts_are_critical_in_session_and_lower_outside`,
  `every_kind_has_an_in_session_default`,
  `session_severity_migration_updates_untouched_seeds_and_keeps_calibrated_rules`,
  `severity_follows_whether_a_customer_session_is_live_and_links_the_alert`,
  `session_alerts_use_the_in_session_severity`,
  `alert_rules_are_data_and_changing_one_needs_settings_permission`,
  `requires_both_session_contexts_on_an_alert_rule`,
  `sends both session contexts when updating an alert rule`, and the `RuleDialog` tests;
  `TESTING_STRATEGY.md` section 6.10 and `PROJECT_STATUS.md` section 33 record the gate.
- *Revisit if:* a venue needs more than two session contexts, rules gain a per-rule time window, or a
  schema change makes the untouched-seed predicate unreliable for a fresh migration.

---

## D-078: Venue CA rollover uses a cross-signed overlap and staged replacement

**Status:** Accepted — **Post-1.0.0** (2026-12-16)

**Context.** Every agent pins `venue-ca.pem` as its only trust root (`tls_certs_only`, D-032). Replacing
the venue CA therefore made every enrolled agent fail TLS until the whole fleet was reconfigured or
re-enrolled. Stage 13 documented `rotate-server` for leaf renewal and custody, and left automated CA
rollover open as a Medium §19 item. Two implementation facts shaped the fix: Rustls verifies a presented
certificate chain against the pinned root but does not check that an issuer's private key matches its
certificate before signing, so operator error with a swapped key or malformed transition certificate must
be refused before live material is replaced; and a crash or failure partway through replacing the five
PKI files must not leave a key or certificate partially written.

**Decision.**

- `krida-server rotate-ca` generates a new CA key and a new self-signed root with a distinct subject
  (`KRIDA Venue CA <16-hex suffix>`), so webpki cannot confuse the old and new trust anchors. It
  cross-signs the new CA certificate with the old CA into `venue-ca-cross.pem` (the new CA's constraints
  and key usages, with an authority key identifier naming the old CA key), replaces `venue-ca.pem` with
  the new root and `venue-ca.key` with the new key, signs a new server leaf/key under the new CA, and
  writes `server.pem` as the leaf followed by the cross-signed CA. Agents pinned to the old root validate
  leaf → cross-signed CA → old root; agents given the new root validate the leaf directly. The command
  prints both CA fingerprints and refuses to run while `venue-ca-cross.pem` exists or when the CA key
  does not match its certificate.
- `krida-server rotate-server` keeps the cross-signed CA in `server.pem` while `venue-ca-cross.pem`
  exists, so a leaf renewal during the overlap does not drop old-root trust.
- `krida-server retire-ca` validates that the current root is a self-signed CA, that
  `venue-ca-cross.pem` matches its subject and public key and is not self-signed, that the server leaf is
  issued and signed by the current root, and that `server.pem` is either leaf plus that exact
  cross-signed certificate or already leaf-only (recovery after a partial retirement). It rewrites
  `server.pem` leaf-only and removes `venue-ca-cross.pem`; restarting the server then ends old-root trust.
  Agents still pinned to the old root fail the handshake until given the new `venue-ca.pem` and restarted,
  without re-enrolling.
- Every replacement is staged in the same directory: private keys are written through `write_private`
  (ACL tightened before bytes are written), existing targets are renamed to per-target backups, staged
  files are renamed into place, a failure restores the backups, and backups are deleted only after every
  target is installed. A rewritten `server.key` loses its `LocalService` read grant and must be re-granted
  or fixed by re-running `install-server.ps1`.
- Distribution of the new `venue-ca.pem` to gaming PCs and owner trust stores and restarting
  agents/browsers remain operator steps; there is no automatic fleet push. Operators must back up `pki`
  before `rotate-ca`, because the old CA key is replaced.
- `x509-parser` becomes a direct server dependency (with certificate verification) for rollover
  structural checks; the loopback handshake tests use a blocking `reqwest` rustls dev-dependency.

**Consequences.**

- *Positive:* the venue CA can be replaced without re-enrolling the fleet, with an explicit overlap
  window and an explicit retirement step; both old-root and new-root trust are proven with real loopback
  TLS handshakes, including leaf renewal during the overlap and refusal of an unrelated root.
- *Positive:* malformed or mismatched rollover state, a second rotation before retirement, unknown
  intermediates and a failed staging write are refused without corrupting existing files, and a partial
  retirement can be re-run.
- *Negative:* the overlap is operator-driven and has no expiry or fleet inventory check; a gaming PC
  missed during distribution keeps working until `retire-ca` and then fails TLS until it receives the new
  root and restarts. A second `rotate-ca` is refused while the cross file exists. The elevated service
  ACL re-grant and installed-service restart flow was not exercised in this unprivileged session, and
  the handshake tests use the debug build over loopback rather than a multi-machine LAN.
- *Tested:* the 17 `pki::tests` unit tests, including
  `rollover_keeps_old_root_trust_while_new_root_also_validates`,
  `rotating_the_server_during_a_rollover_preserves_both_roots`,
  `retiring_the_rollover_removes_old_root_trust_and_keeps_new_root`,
  `retire_recovers_when_the_server_chain_is_already_leaf_only`,
  `a_second_ca_rotation_is_refused_until_the_first_is_retired`,
  `rollover_refuses_a_ca_key_that_does_not_match_the_certificate`,
  `recovery_helpers_refuse_malformed_or_mismatched_rollover_state`,
  `retire_refuses_a_server_chain_with_an_unknown_intermediate`,
  `ca_commands_refuse_missing_state` and `failed_staging_leaves_existing_files_untouched`;
  `TESTING_STRATEGY.md` §6.11 and `PROJECT_STATUS.md` §34 record the gate.
- *Revisit if:* the fleet gains automated certificate distribution, the rollover needs multiple
  generations or an overlap deadline, or the PKI format moves beyond a single cross-signed intermediate.

---

## D-079: `sqlx` 0.9.1 upgrade raises the workspace MSRV to 1.94 and asserts audited static SQL

**Status:** Accepted · **Post-1.0.0** (2026-12-17)

**Context.** Two `cargo audit` vulnerabilities remained in `Cargo.lock` though outside the compiled
graph: `libsqlite3-sys` 0.30.1 (RUSTSEC-2026-0459) and `rsa` 0.9.10 (RUSTSEC-2023-0071), both pulled
in by optional `sqlx` 0.8.6 backends. The fix required a breaking upgrade of the server's data layer
to `sqlx` 0.9.1. That release renames the runtime/TLS features, raises its declared MSRV to Rust 1.94,
and refuses owned dynamic SQL strings where a `SqlSafeStr` is expected. The server assembles some
statements from fixed fragments (select lists, a shared predicate and a closed-enum `ORDER BY`), and
the integration tests assemble schema create/drop statements around generated schema names.

**Decision.**

- Upgrade `sqlx` to 0.9.1 with `default-features = false` and features `runtime-tokio`,
  `tls-rustls-ring-webpki`, `postgres`, `chrono`, `uuid`, `migrate`, `macros` and `json`. Raise the
  workspace `rust-version` from 1.88 to 1.94; the toolchain remains pinned to 1.100.1 in
  `rust-toolchain.toml`.
- Enable the `std` feature on `argon2` explicitly so salt generation with `OsRng` does not depend on
  transitive feature unification after the cryptographic dependency update.
- Wrap each assembled statement in `sqlx::AssertSqlSafe` only after auditing every interpolated
  fragment: all are `&'static str` fragments from a select list, a fixed predicate, an `ORDER BY`
  tail chosen by a closed enum, or a generated test schema name; every caller value remains a `$n`
  bind parameter. The `store.rs` module documentation records this rule, and the 15 call sites plus
  the three test schema helpers are the complete list.
- Regenerate `Cargo.lock`: `libsqlite3-sys` resolves to 0.40.0 and `rsa` is absent. Re-run
  `cargo audit` and `cargo deny check` against the final lockfile.

**Consequences.**

- *Positive:* `cargo audit` exits 0 with 0 vulnerabilities and only the reviewed `chrono`
  unmaintained warning (RUSTSEC-2026-0543); `cargo deny check` exits 0; both lockfile advisories that
  blocked the dependency gate since Stage 02 are closed.
- *Positive:* the dependency graph and data layer remain compatible with PostgreSQL; migrations,
  engine, HTTP, security and doctest suites pass unchanged against PostgreSQL 16 with `argon2` salt
  generation exercised by the login tests.
- *Negative:* the workspace MSRV rises to 1.94, so a contributor on an older stable receives Cargo's
  MSRV refusal; `chrono` remains unmaintained under the reviewed ignore until a later timestamp
  migration.
- *Negative:* `sqlx::AssertSqlSafe` is a manual assertion, not compiler enforcement. The static-
  fragment rule lives in `store.rs` documentation and review; a future dynamic fragment must be
  audited before it is wrapped.
- *Tested:* `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --features
  krida-server/integration -- -D warnings`, the full workspace test suite with
  `KRIDA_TEST_DATABASE_URL` (433 passed, 0 failed, 3 ignored), `cargo build --workspace --release`,
  `cargo audit`, `cargo deny check`, `cargo tree -i libsqlite3-sys` / `-i rsa`, the release script
  suite and the web gate; `TESTING_STRATEGY.md` §6.12 and `PROJECT_STATUS.md` §35 record the run.
- *Revisit if:* a dependency raises the MSRV further, a future query needs caller text in a SQL
  string, or the `chrono` timestamp migration is scheduled.

---

## D-080: Timestamps move from `chrono` to `time` and the advisory ignore is removed

**Status:** Accepted · **Post-1.0.0** (2026-12-17)

**Context.** `chrono` 0.4.45 carried the `unmaintained` advisory RUSTSEC-2026-0543 with no fixed
release. Stage 13 (D-059) recorded a reviewed `deny.toml` ignore because the advisory was
informational, but the dependency sits in the compiled graph of `krida-core`, the server and the
agent. Clearing the advisory requires moving the domain timestamp type, its serde encoding,
sqlx bindings and rcgen certificate dates to a maintained crate. The wire contract, CSV exports,
pagination cursors, database `timestamptz` columns and existing tests all depend on RFC 3339
timestamps in UTC with `chrono`'s variable fractional-second precision; changing that representation
would be a protocol change rather than a dependency change.

**Decision.**

- Replace the workspace `chrono` dependency with `time` 0.3.55 using the `formatting` and
  `parsing` features, and switch `sqlx`'s backend feature from `chrono` to `time`. The agent, core
  and server crates use `time::OffsetDateTime` for timestamps. `scripts/e2e/agent` drops its
  direct `chrono` dependency and uses `krida_core::timestamp`.
- Add `crates/krida-core/src/timestamp.rs` as the single timestamp boundary: `now()`,
  `parse()` (RFC 3339 with any explicit offset, normalised to UTC), `format()` (RFC 3339 in UTC),
  `filename_stamp()`, `elapsed_secs()` and `elapsed()` (both floored at zero for backwards clock
  steps), plus `rfc3339` and `option` serde adapters for struct fields. `format()` deliberately
  reproduces the previous `chrono` serde encoding: no fraction for a whole second, otherwise 3, 6
  or 9 digits for millisecond, microsecond or nanosecond precision.
- Annotate every serialisable timestamp field with the adapters and route raw `serde_json::json!`
  timestamp values through `timestamp::format`, including list/detail responses, export audit
  metadata, CSV cells, cursors and live frames. Event, health, session, alert and CSV values remain
  the same UTC RFC 3339 strings.
- Convert rcgen's certificate date construction to `time`: `date_time_ymd(now.year(),
  u8::from(now.month()), now.day())` and `time::Duration::days(...)`, preserving the existing
  certificate validity windows. Replace chrono duration arithmetic in scheduling, retention,
  policy and cookie expiry with `time::Duration`.
- Remove the `RUSTSEC-2026-0543` ignore from `deny.toml` (`ignore = []`) and regenerate both
  `Cargo.lock` files. No database migration is required: PostgreSQL `timestamptz` values and their
  UTC instant semantics are unchanged.

**Consequences.**

- *Positive:* `chrono` is absent from both lockfiles and the compiled graph; `cargo audit` exits 0
  with 0 vulnerabilities and 0 warnings, `cargo deny check` passes `advisories`, `bans`, `licenses`
  and `sources`, and D-059's advisory exemption is closed by removing the dependency rather than
  suppressing the warning.
- *Positive:* timestamp parsing, formatting and arithmetic are centralised in `krida-core` and
  covered by unit tests for whole and fractional seconds, offset normalisation, filename stamps,
  backwards clocks and required/optional serde fields.
- *Negative:* the wire format is pinned by a hand-written formatter rather than the previous
  dependency's serializer; future format changes must update the helper and its tests together.
  `time` is only a dependency of the workspace crates, not a replacement for platform clock or
  calendar support outside this scope.
- *Tested:* `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  the full workspace suite with `krida-server/integration` and `KRIDA_TEST_DATABASE_URL` (442
  passed, 0 failed, 3 ignored), `cargo build --workspace --release`, `cargo audit`,
  `cargo deny check`, `cargo check --locked` for `scripts/e2e/agent`, the release script suite and
  the web gate; `TESTING_STRATEGY.md` §6.13 and `PROJECT_STATUS.md` §36 record the run.
- *Revisit if:* a timestamp consumer needs a wire precision or offset other than UTC RFC 3339,
  `time` gains a security advisory, or a later database or protocol change alters timestamp
  storage or rendering.

---

## D-081: Asset register gains filtered CSV export and atomic CSV import

**Status:** Accepted — **Post-1.0.0** (2026-12-17)

**Context.** The register could only be filled one unit at a time through the register dialog or
`POST /api/v1/inventory`; a venue with existing stock had to enter each peripheral by hand, and there was
no way to take a filtered copy of the register for stocktaking or an insurance list. Stage 09's CSV
machinery (`events.rs`: RFC 4180 field escaping, formula guard, truncation marker, export audit, body
cap) provides the precedent for a filtered export, and the asset validators already centralise the
register's field policy. The open §19 item asked for bulk entry, import and export.

**Decision.**

- Add `GET /api/v1/inventory/export`, sharing the list's validated filter/sort parser
  (`InventoryQuery`), ignoring `limit`/`offset`, capped at `events::MAX_EXPORT_ROWS = 20_000` (asking
  for cap + 1), writing `# TRUNCATED` when cut, auditing `assets.export` with filter metadata, and
  requiring `view_fleet` + `export_data`. The list envelope now also returns `export_limit: 20000`
  (an additive field) so the screen warns from the server's own number.
- Export columns are `label,category,serial,notes,state,pc,observation,registered_at`, escaped by the
  shared `events::csv_row` (including the leading-formula guard).
- Add `GET /api/v1/inventory/import-template` returning a header-only `text/csv` template and
  `POST /api/v1/inventory/import` accepting a raw UTF-8 `text/csv` body (a new `CsvBody` extractor
  validates the content-type essence before reading and uses the existing 512 KiB body cap). Both
  require `manage_devices`; the route catalogue lists the static paths before `/inventory/{id}` so the
  access check and router agree on precedence.
- Import accepts only the five authorable columns `label,category,serial,notes,pc`; `label` and
  `category` are required, case-insensitive header names are trimmed, unknown/duplicate/blank headers
  are refused by name, and derived export columns are not accepted (the export is a report, not a
  backup). The RFC 4180 parser accepts BOM, CRLF/LF, doubled quotes, quoted commas/line breaks and blank
  rows, and strictly refuses NUL, stray quotes, text after a closing quote and wrong column counts.
  Product limit: 1 000 data rows per file (`400 too_many_rows`).
- Each row is validated by the same register functions (trimmed label, canonical category, normalised
  non-placeholder serial, trimmed bounded notes); duplicate serials within one file are refused
  case-insensitively. `pc` is matched trimmed/case-insensitively against all enrolled PC names; no
  match or more than one match is a row error. Row problems are aggregated into one `400 invalid_import`
  message naming the rows, capped at 20 displayed problems.
- `assets::import` runs the whole batch in one transaction: it checks live serial conflicts with the
  same predicate as registration, inserts all rows via `insert_asset_tx`, writes one `assets.import`
  audit with `{imported, assigned, with_serial}` in the same transaction, and rolls back on any error
  or unique-index race (`409 serial_taken`). It only creates rows; it never edits existing assets or
  reuses an id. `fleet.changed` (`assets`) is announced only after commit.
- Dashboard: `assetsSchema` pins `export_limit`; a new import result schema, `inventoryExportPath`
  (dropping paging), `inventoryTemplatePath` and `api.importInventory` (raw `text/csv` body) are added;
  the Inventory screen shows an **Export CSV** link for `export_data`, an **Import CSV** dialog and
  template download for `manage_devices`, and an over-cap warning using `export_limit`. The dialog reads
  the file strictly as UTF-8, sends it unchanged, shows row errors in place and invalidates inventory/PC/
  overview caches on success. No client-side authorisation is introduced; the server remains the gate.

**Consequences.**

- *Positive:* a venue can seed its register from a spreadsheet in one atomic operation and download the
  current filtered register as a CSV; rejected batches leave no partial rows and no audit entry; every
  export is attributable and marked when truncated; formula injection, NUL bytes, malformed quoting and
  wrong content types are refused.
- *Negative:* import only adds new peripherals (no bulk update, no bulk assignment of existing stock);
  it is capped at 1 000 rows per file and 512 KiB, so larger migrations need splitting. `pcs.name` is not
  unique, so duplicate PC names must be fixed before a file can reference them. The export is not a
  round-trip backup because of derived columns and the formula guard. No browser-driven import/export
  flow was exercised in this scope; the dialog is covered by jsdom unit tests and the HTTP behaviour by
  in-process router tests against PostgreSQL in Docker (debug build). The dashboard bundle grew to
  209.6 of 210 KiB, leaving 0.4 KiB headroom before a budget or splitting decision is needed.
- *Tested:* workspace unit/integration/HTTP/security suites (459 passed, 0 failed, 3 pre-existing
  ignored; 118 server unit tests, 61 HTTP tests), `cargo fmt --all -- --check`, clippy with
  `krida-server/integration`, `cargo build --workspace --release`, `cargo audit`, `cargo deny check`,
  and web `typecheck`/`lint`/`test`/`build`/`bundle:check` (17 files, 163 tests); `TESTING_STRATEGY.md`
  §6.14 and `PROJECT_STATUS.md` §37 record the run.
- *Revisit if:* venues need bulk edits or migrations above 1 000 rows, the export needs streaming or a
  higher cap, serial or PC identity matching changes, or dashboard additions approach the bundle
  budget.

---

## D-082: Event batches persist in one set-based transaction

**Status:** Accepted — **Post-1.0.0** (2026-12-17)

**Context.** The open §19 item "Ingestion round trips per event" recorded that a single validated batch
cost an upsert device, a presence update and an event insert per event, plus one liveness update per
batch, all in separate statements: a 200-event batch meant up to 601 round trips, and the Stage 05 smoke
run answered batches in 16–508 ms without isolating the cause. It was also the last place the server
contradicted itself in documentation: `ARCHITECTURE.md` §7.3 said the batch was not atomic because each
event committed separately, while §9 described ingestion as transactional. A database failure part-way
through left a prefix of events and device state committed and returned 500.

**Decision.**

- Add `store::ingest_event_batch` (`crates/krida-server/src/store.rs`) and call it from the ingestion
  handler. Validation of protocol version, batch size, per-event shape and the foreign `pc_id` check stay
  before the transaction, so a rejected batch still writes nothing, including liveness.
- Inside one transaction: update `pcs.last_seen_at`/`status` once; collapse device snapshots per stable
  key in a Rust `BTreeMap` (last snapshot wins, final `present` from the last event, `saw_present` tracks
  whether any event reported the device present so a connect-then-disconnect resets `absent_since`);
  write devices with one `jsonb_to_recordset` upsert ordered by stable key, preserving `first_seen` and
  the old absent-since coalesce rule; deduplicate event IDs in Rust keeping the first occurrence; insert
  events with one set-based statement ordered by id using `ON CONFLICT (id) DO NOTHING RETURNING id`;
  commit. `accepted` is the number returned as inserted, `duplicates` is `events.len() - accepted`
  (including repeated IDs inside the batch), matching the old response contract.
- Liveness now commits or rolls back with the batch rather than in its own statement. This is an
  intentional strengthening: a failed batch must leave no proof that the PC reported.
- Run `alerts::on_event` after commit, in request order, only for events whose IDs were actually
  inserted, using the batch's resolved device id. A duplicate or replay still raises no second alert and
  a rule failure still costs an alert, not the stored event. Because all events are committed before
  rules run, count-based rules see the whole batch: `repeated_removals` raises on the **first** qualifying
  disconnect in request order (with a detail counting all disconnects in the batch) rather than the
  third event of the old per-event loop. This change is explicit, tested and documented; `tests/engine.rs`
  continues to drive the sequential store functions for rule-level tests.
- Order the set-based device and event inserts by stable key / id so concurrent transactions contend on
  rows in a consistent order; same-PC batches also serialise on the liveness row update. No migration,
  wire-format change, new route or new dependency is introduced.

**Consequences.**

- *Positive:* the per-event handler loop is gone. On the debug test profile with an in-process router
  and loopback PostgreSQL 16, 200-event HTTP batches (5 samples) fell from 15.10 / 15.56 / 13.24 ms per
  event to 1.57 / 2.23 / 0.25 ms per event for keyboard disconnect, keyboard toggle and storage-connect
  bursts respectively (9.6×, 7.0× and 53×). A database failure mid-batch now rolls back events, device
  state and liveness together, and `ARCHITECTURE.md` §7.3 is reconciled with §9.
- *Positive:* event payloads, device links, idempotency, per-PC scoping and the alert-only-on-stored
  contract are preserved and covered by six new HTTP tests; an injected trigger failure proves rollback
  and successful retry.
- *Negative:* the post-commit alert path still runs per stored event and dominates alertable bursts
  (1.57–2.23 ms/event versus 0.25 ms/event for non-alertable storage connects); batching alert evaluation
  is a separate follow-up. The `repeated_removals` evidence event changes from the threshold event to
  the first event of a committed batch — behaviour that only matters when a single batch crosses the
  threshold. The whole batch is held in memory (bounded by `MAX_BATCH_EVENTS = 200`).
- *Tested:* fmt, clippy with `krida-server/integration`, workspace suite against PostgreSQL 16 in Docker
  (465 passed, 0 failed, 4 ignored; 118 server unit, 19 engine, 67 HTTP with 6 new, 1 migration, 5
  security, 1 doctest), release build, `cargo audit`, `cargo deny check`, release script suite; the
  ignored `tests/ingest_measurement.rs` records the before/after numbers. `TESTING_STRATEGY.md` §6.15,
  `PERFORMANCE.md` §10 and `PROJECT_STATUS.md` §38 record the runs.
- *Revisit if:* alert-path cost needs its own batch evaluation, per-batch p50/p95 under Stage 12 fleet
  load or a release build is required, the ingestion concurrency/retry model changes, or an evidence
  consumer depends on which event ID a threshold-crossing batch alert points at.

---

## D-083: Per-batch latency uses a bounded agent histogram and merged load percentiles

**Status:** Accepted — **Post-1.0.0** (2026-12-17)

**Context.** The open §19 Medium item "Per-batch latency distribution under load" recorded that the
Stage 12 load runs proved batches completed with no loss, but no per-batch p50/p95 was collected under
load; the transport only logged `elapsed_ms` per call at `debug`. §38 then removed the per-event write
loop in the server (D-082) but measured it on a debug in-process router without TLS or fleet concurrency.
A long-running agent must be able to report latency without retaining every sample, and a fleet
distribution must not be computed by averaging per-agent percentiles.

**Decision.**

- Add `LatencyHistogram` and the serialisable `LatencySummary` in `crates/krida-agent/src/latency.rs`.
  The histogram is fixed-size (about 18 KiB of counters per link): exact one-microsecond buckets below
  64 µs, then 64 sub-buckets per power-of-two octave (about 1.6 % maximum bucket width) with the final
  octave covering up to roughly 25 days and larger samples sharing the final bucket. Minimum, maximum,
  sample count and sum are exact. Percentiles are nearest-rank, reported at the bucket's conservative
  upper edge clamped to the exact maximum (at most about 2 % overstatement for values above 64 µs). An
  empty histogram summarises to zeroes.
- In `Link::try_deliver`, time `api.send_batch` with `Instant::now()` and record the elapsed duration in
  the link's histogram only on `Ok`. Failed attempts are not latency samples; they remain counted in
  `LinkCounters::failures`, so `samples == batches` for accepted batches. `Link::batch_latency()`
  exposes the summary on the public link API; a crate-internal accessor exposes the full histogram for
  merging. The timed interval covers request serialisation, the pinned TLS/loopback round trip, server
  handling and response decoding; outbox selection/acknowledgement and the 250 ms polling cadence are
  outside it.
- In `simulator::run`, merge per-agent histograms bucket-by-bucket into `Totals.batch_latency` and keep
  each agent's summary in `AgentSummary.batch_latency`. Additive `#[serde(default)]` fields preserve
  existing summary JSON consumers. Append `batch_p50_ms`, `batch_p95_ms`, `batch_p99_ms` and
  `batch_max_ms` to the `simulate` one-line output, and add `batch_latency_samples`, `batch_min_ms`,
  `batch_mean_ms`, `batch_p50_ms`, `batch_p95_ms`, `batch_p99_ms` and `batch_max_ms` to the
  `scripts/perf/run-load.ps1` result JSON. Existing fields, wire formats, routes, permissions, database
  schema and dependencies are unchanged.
- Rejected alternatives: retaining per-call samples in the agent (unbounded memory and oversized load
  summaries); averaging per-agent percentiles (does not equal the fleet percentile); measuring only in a
  test harness (does not exercise the real agent path under fleet load); and recording failed calls in
  the throughput histogram (mixes failure latency with accepted-batch round trips, while failures are
  already counted).

**Consequences.**

- *Positive:* the agent records the release-path event-batch distribution with bounded memory, and every
  load run reports fleet percentiles in its existing summary and result JSON. On 2026-12-17, release
  build over pinned loopback TLS with PostgreSQL 16 in Docker, 30 s runs at 10 / 50 / 100 simulated PCs
  gave merged p50 19.199 / 13.311 / 14.335 ms and p95 48.639 / 39.935 / 63.487 ms with zero failures,
  duplicates or dropped events; a 60 s 100-agent confirmation gave p50 11.519 ms, p95 32.255 ms, p99
  151.551 ms and max 207.471 ms. The 100-agent 30 s p99/max varied between repeats (548.863–696.319 ms
  and 644.236–886.936 ms), so the extreme tail is reported with that spread rather than as a stable
  capacity figure.
- *Negative:* percentiles above 64 µs are conservative bucket-upper estimates (≤2 % relative error), the
  distribution covers accepted event batches only (heartbeat, enrolment and rotation calls are not
  distributed; failed calls are counted in `failures`), and the timed interval does not separate server
  database time from transport time. The 100-agent simulator starts all agents in one process at once,
  so the 30 s tail includes startup and host scheduling contention and is loopback-only; real-LAN
  transport and multi-hour soak remain **Not tested** (the one-hour idle CPU window was later measured in
  §40, D-084).
- *Tested:* five histogram unit tests (exact small samples, bucketed precision and ordering, merge,
  empty, JSON field names) and one Windows link test (failed call records no sample; accepted call
  records one and matches the histogram summary). Full suite: 471 passed, 0 failed, 4 ignored (six new
  tests over §38). fmt, clippy with `krida-server/integration`, release build, `cargo audit`,
  `cargo deny check`, release script suite, web gates, release TLS loopback load runs at 10/50/100 agents
  (30 s) and 100 agents (60 s) all passed; `TESTING_STRATEGY.md` §6.16, `PERFORMANCE.md` §11 and
  `PROJECT_STATUS.md` §39 record the runs.
- *Revisit if:* heartbeat/register or per-connection handshake latencies need distributions, the load
  model is split across hosts or a real venue LAN, a staggered-start or warm-up option is needed to
  isolate the tail, or a consumer needs different percentile precision or bucket bounds.

---

## D-084: Idle agent CPU meets the budget over a full hour without changing the tick

**Status:** Accepted — **Post-1.0.0** (2026-12-17)

**Context.** The open §19 Low item "One-hour idle CPU measurement" recorded that Stage 12 sampled the
release console agent for only 808.5 s (13.5 min) and measured 0.52 % of one core, 0.02 points above the
0.5 % budget; an earlier 95 s window had measured 0.54 %. Both shorter windows were slightly over budget,
but 13.5 minutes was not enough to justify changing the 250 ms service tick, the 60 s health interval or
the SetupAPI device enumeration. The budget requires a full hour with no device changes and the measured
window disclosed. `scripts/perf/measure-idle.ps1` already sampled process CPU, working set, private bytes
and thread count every 5 s.

**Decision.**

- Run the existing `scripts/perf/measure-idle.ps1` unchanged for 3 600 s at a 5 s interval on the
  reference host: release `krida-agent.exe` in console mode, fresh data directory, generated default
  configuration (`server.url = ""`, link disabled, no network traffic), real Windows SetupAPI source with
  four unchanged devices, tree `eca4fd4`. No runtime code, configuration default, script or dependency
  was changed.
- Use the full-hour mean of the 5-second CPU samples (and its equivalent from total CPU seconds over the
  window) as the budget metric; report the maximum 5-second sample, the startup sample and the periodic
  pattern rather than excluding them, and retain the result JSON, 719-sample CSV and agent data directory
  under `%TEMP%`.
- Keep the 250 ms tick, 60 s health sampling and polling-based device enumeration: the hour measured
  0.471 % of one core, below 0.5 %, and the working set/private bytes stayed within the 40 MiB agent RAM
  budget. The tick/enumeration review remains a revisit trigger if a future run or configuration exceeds
  budget.
- Rejected alternatives: changing the tick or moving to event-driven enumeration without a failing
  measurement (risk to presence settle timing and tests for no measured need); accepting the 13.5-minute
  or 95 s windows as the budget result (does not answer the one-hour requirement); excluding the startup
  sample from the mean (would hide real startup cost; it is disclosed separately instead).

**Consequences.**

- *Positive:* the one-hour idle CPU budget is **Passed** and the §19 item is closed with no runtime
  change. Over 3 600.3 s (719 samples), the release console agent used 16.906 CPU-seconds: **0.471 % mean
  of one core** (0.039 % of 12 logical CPUs; 0.47 % from total CPU seconds over the window). Working set
  averaged 17.07 MiB, peaked at 17.43 MiB and ended at 17.10 MiB; private bytes peaked at 8.74 MiB;
  threads ranged 1–4. Final `health.json` recorded 4 devices, outbox depth 5 and no overflow.
- *Negative:* the maximum 5-second sample is 14.885 % at process startup (4.993 % excluding the first
  sample), and short 3.7–5.0 % samples recur roughly once per minute, matching the 60 s health interval.
  The measurement is one host, one run, console mode with the link disabled and no server traffic,
  sampled at 5 s (shorter spikes are not visible); the outbox was not drained (startup enqueued the
  `agent_started` and four `device_connected` events) and the script force-stopped the process at the end
  of the window (`stopped_by_script: true`; record `exit_code: -1` is the forced-stop code). Installed
  service idle, networked idle, real venue LAN and multi-hour soak remain unmeasured.
- *Tested:* `measure-idle.ps1` exited 0 with `window_secs: 3600.3`, `samples: 719`,
  `cpu_seconds: 16.906`, `mean_cpu_core_pct: 0.471`, `average_cpu_core_pct: 0.47`,
  `max_cpu_core_pct: 14.885`, `max_ws_mb: 17.43` and `max_private_mb: 8.74`; the agent log held only the
  fresh-directory warning and start record, stderr was empty. Documentation-only change: no runtime or
  test code changed. The final-tree quality gate passed: fmt, clippy with `krida-server/integration`,
  workspace suite against PostgreSQL 16 in Docker (471 passed, 0 failed, 4 ignored), release build,
  `cargo audit`, `cargo deny check`, web gates and release script suite (24/24). `PERFORMANCE.md` §12,
  `TESTING_STRATEGY.md` §6.17 and `PROJECT_STATUS.md` §40 record the run.
- *Revisit if:* the installed service, a networked idle agent, a changed tick/health interval or a changed
  device-enumeration path is measured over a full hour and exceeds 0.5 %, or a multi-hour / real-LAN soak
  shows growth. A future sampler that captures sub-5-second peaks should recheck the maximum.

---

## D-085: Two-hour mixed and idle soak closes the §19 soak item with a slow server memory drift disclosed

**Status:** Accepted — **Post-1.0.0** (2026-12-17)

**Context.** The open §19 Low item "Multi-hour soak (mixed and idle)" recorded that Stage 12 ran only a
10-minute mixed soak (9 146 events, server working set 16.4–18.7 MiB) and that §40 later measured the idle
console agent for one hour (0.471 % of one core, 17.43 MiB peak working set) but not a multi-hour mixed
soak. The existing `scripts/perf/run-load.ps1` and `scripts/perf/measure-idle.ps1` already supported longer
windows; no runtime change was needed to run a multi-hour observation.

**Decision.**

- Run the existing load and idle harnesses unchanged for 7 200 s on the reference host with release
  binaries from the unchanged `eca4fd4` runtime tree: fresh scratch PostgreSQL database `krida_s41_soak`,
  fresh venue PKI, release TLS server on `https://127.0.0.1:18444` (loopback, heartbeat 15 s, offline
  threshold 45 s, `KRIDA_COOKIE_SECURE=false` as a harness-only setting), 30 fresh single-use tokens, 30
  simulated agents (`--toggle-ms 2000 --tick-ms 250`) with 4 mock devices each, and a concurrent independent
  release console idle agent through `measure-idle.ps1` (4 real SetupAPI devices, generated default
  configuration with the link disabled, 5 s sampling). A temporary orchestrator outside the repository
  provisioned the scratch state and reconciled database counts; no repository script, runtime code,
  configuration default or dependency was changed.
- Use exact reconciliation (`enqueued = events_delivered + outbox_depth`, database `device_events` delta =
  `events_delivered`, 0 failures/duplicates/dropped), peak working set/private bytes against the existing
  300 MiB server and 40 MiB idle-agent budgets, and a post-warm-up trend check as the acceptance criteria.
- Treat the concurrent idle CPU figure as stability evidence only; §12/D-084 remains the clean-host
  full-hour budget reference.
- Close the §19 "Multi-hour soak (mixed and idle)" item as a completed two-hour soak with the memory trend
  disclosed, and carry a new Low item for a month-long stability run to establish whether the slow
  post-warm-up server working-set drift is bounded. Rejected alternatives: reporting the memory as flat
  (the post-warm-up 10-minute block means rose from 27.40 to 28.33 MiB and halves differed by +0.58 MiB);
  declaring a leak or changing runtime code without a longer observation; leaving the soak item open solely
  because the month-long run needs different elapsed time.

**Consequences.**

- *Positive:* the multi-hour soak ran for 7 201.23 s with 108 027 batches, 14 219 heartbeats and 30
  enrolments (16.98 req/s, 15.02 events/s): 108 176 enqueued = 108 146 delivered + 30 outbox, 0 failures,
  0 duplicates, 0 dropped; database `device_events` +108 146, `pcs` 30, `devices` 120, `host_samples`
  3 600, `alerts` 90 `repeated_removals`, `audit_log` 152. Accepted batch latency: min 7.209, mean 22.814,
  p50 20.735, p95 42.495, p99 53.247, max 495.665 ms. Server CPU 4.2 % of one core (300.36 CPU-s; 0.3 % of
  12 logical CPUs); server WS peak **28.70 MiB** (private 10.80 MiB), far below 300 MiB. Idle agent ran the
  full 7 200 s without early exit: 34.891 CPU-s = **0.485 %** of one core from total CPU time (0.476 %
  sample mean; max sample 15.791 % at startup, 15.289 % at 5 288.2 s), WS peak **23.76 MiB**, private peak
  8.70 MiB, below the 40 MiB idle budget. Server log had 124 INFO, 1 harness startup WARN and 0 ERROR;
  stderr empty.
- *Negative:* after the first 10-minute warm-up the server working-set 10-minute block means rose slowly
  from 27.40 to 28.33 MiB (+0.93 MiB over 110 minutes; post-warm-up halves 27.49 → 28.07 MiB, +0.58 MiB;
  private 9.76 → 10.26 MiB, +0.50 MiB). "No sustained upward memory trend" is therefore **Partially
  implemented**, not conclusively met; there is no step or runaway growth and the peak is far below
  budget, but whether the drift is bounded beyond two hours is **Not tested**. The soak was one host,
  loopback, one run, mock devices, concurrent idle agent sharing the host, 1 s/5 s sampling; real-LAN
  transport, dashboard/live-channel under load, installed-service/networked idle and month-long stability
  remain untested. The idle sampler CSV has 27 terminal zero-CPU boundary rows at rounded 7199.9–7 200 s
  (1 463 rows counted; excluding them 1 436 rows average 0.485 %), and its agent was force-stopped at the
  end (`stopped_by_script: true`; result `exit_code: -1`).
- *Tested:* no runtime or test code changed; the soak harnesses exited 0 and reconciliation residuals were
  0; the final-tree quality gate passed (fmt, clippy with `krida-server/integration`, workspace suite
  against PostgreSQL 16 in Docker 471 passed / 0 failed / 4 ignored, release build, `cargo audit`,
  `cargo deny check`, web gates and release script suite 24/24). `PERFORMANCE.md` §13,
  `TESTING_STRATEGY.md` §6.18 and `PROJECT_STATUS.md` §41 record the result.
- *Revisit if:* a multi-day or month-long soak shows the server working set continuing upward toward the
  budget, or a later single-host soak shows a different drift; if a real venue LAN or dashboard load
  changes the steady-state memory picture.

---

## D-086: The dashboard adopts the "arcade after dark" identity and a geometric K tile mark

**Status:** Accepted — **Post-1.0.0** (2026-12-21)

**Context.** The owner rejected the post-1.0.0 "night desk" look (dark navy surfaces with a teal/mint
accent) and the shield icon used as the project mark, asking for a visibly different panel and dashboard
plus a new logo. The web bundle has only 0.4 KiB of JavaScript headroom under the 210 KiB gzip ceiling,
so the restyle could not add an animation or UI library, and the existing tests assert the login and
account strings, the single login `main` landmark, the shell's roles and intersection behaviour, and
WCAG AA contrast for every token in both themes. The server, API, RBAC and data model needed no change:
this is presentation only.

**Decision.**

- Replace the palette with a warm **obsidian + electric tangerine + ivory** system. Token names stay
  `--krida-*` and both `:root` (dark default) and `[data-theme="light"]` palettes are complete; the
  light background moves to `#f7f3ec` and dark to `#0b0a0f`, synced through `theme.tsx`,
  `public/theme-init.js`, `index.html` and the theme test.
- Replace the shield mark with a geometric **K** monogram on a tangerine gradient tile: the shared
  `BrandMark` component paints the glyph with `currentColor` so it works in both themes without a
  second asset, and `web/public/favicon.svg` carries the same tile. The SVG path is a single element to
  keep the entry bundle inside the JS ceiling.
- Restructure the shell into a floating glass sidebar rail with a brand lockup, pill navigation and a
  compact server status card; the top bar carries a live badge, theme toggle and account menu. Keep
  the existing labels, roles and mobile modal drawer behaviour unchanged.
- Redesign the overview as a command-center layout: status hero card with a CSS `conic-gradient`
  fleet-pulse ring instead of an SVG gauge, six bento metric cards, and the alert/fleet lists in glass
  panels. Keep all API calls, permissions and counts untouched.
- Redesign the sign-in screen as a split-screen panel with an editorial headline, three numbered
  highlights (hidden below the `sm` breakpoint so the form stays reachable on phones) and the glass
  sign-in card. Preserve the exact heading, labels, button text and error toast strings asserted by
  the auth tests.
- Restyle shared primitives (card, button, badge/stat, input/textarea, table, dialog, menu, toolbar,
  states, page header) and move the six list tables onto the shared `.panel` surface. Keep all effects
  CSS-only (gradients, backdrop blur, a pulse keyframe) and inside the existing `prefers-reduced-motion`
  override; add an autofill palette override that keeps the focus ring via an outline.
- Update `README.md`, this ADR and `PROJECT_STATUS.md` §42; the screenshot gallery predates the restyle
  and is labelled as such rather than silently left stale.

**Consequences.**

- *Positive:* the login, overview, alerts and light-theme captures show a distinct warm identity with
  the new K mark; theme pre-paint, contrast and accessibility constraints still hold; no runtime
  dependency, API contract or server authorization changed. Web gate passes: typecheck, lint, 17 test
  files / 163 tests, build, and bundle check at **209.6 KiB JS** (210), **11.0 KiB CSS** (20) and
  **166.3 KiB entry** (180); the lazy-loaded overview/login route chunks add no dependency cost.
- *Negative:* JavaScript headroom is again at ~0.4 KiB (same as before the restyle), so a future
  feature needs its own budget decision; the README screenshot gallery is only partially reflective of
  the new palette until it is recaptured; browser captures were made on a scratch preview server with
  offline simulator data rather than the release TLS harness.
- *Neutral:* the visual system deliberately borrows glass/bento patterns from the referenced UI
  libraries without importing them, preserving the self-hosted, offline-first CSP posture.
- *Revisit if:* the owner wants a different direction for the logo or palette, or a future stage
  regenerates the screenshot gallery / raises the bundle ceiling.

---

## D-087: The dashboard adopts the "signal room" identity with bundled Geist and motion primitives

**Status:** Accepted - **Post-1.0.0** (2026-12-21)

**Context.** The owner rejected the tangerine "arcade after dark" look delivered in D-086 as still
feeling AI-made and asked for a professional palette, sizes and effects, more motion, a custom
toast animation, a branded loading animation, animated numeric displays and a stronger homepage.
The dashboard is still presentation-only over the existing API and RBAC. The web bundle sat at
209.6 KiB against a 210 KiB JavaScript ceiling, so a new UI or animation dependency was not
appropriate; the existing tests continue to pin the login strings/single `main`, toast roles and
dismiss label, shell drawer behaviour and WCAG AA contrast for every `--krida-*` token in both
themes.

**Decision.**

- Replace the palette with carbon/ink surfaces, an acid-lime signal accent and warm bone text.
  Dark background becomes `#080a09` and light `#f4f3ed`, synced through `theme.tsx`,
  `public/theme-init.js`, `index.html` and `theme.test.tsx`. Both palettes remain complete and AA
  contrast-tested; `.text-gradient` gains a darker light-theme variant.
- Replace Manrope/JetBrains Mono with self-hosted **Geist Variable** (interface) and
  **Geist Mono Variable** (identifiers/numerics) from `@fontsource-variable/*`; imports stay in
  `web/src/main.tsx`, and fonts remain same-origin files compatible with the CSP `font-src 'self'`.
- Reduce the glass/glow language: smaller radii, crisper hairline panels, subtle noise and fine
  grid, with two slow-drifting aurora orbs and animated sweep lines as ambient motion. All motion
  is CSS-only or small React helpers and remains disabled by the global `prefers-reduced-motion`
  override.
- Add motion primitives without a dependency:
  - `CountUp` (`web/src/components/ui/count-up.tsx`) animates every numeric `Stat` and the
    fleet-pulse percentage (`requestAnimationFrame`, cubic ease-out; reduced-motion, test and
    no-rAF environments render the final value immediately).
  - `Toaster` gains a type-coloured rail, icon shell, spring pop (`.toast`/`@keyframes toast-pop`)
    and a draining lifetime progress bar matched to the store's pause-on-hover/focus lifetime
    (`TOAST_LIFETIME_MS`, exported from `lib/toast.ts`). Existing roles, labels and lifetimes are
    unchanged.
  - `FullScreenLoader` (session check and lazy route `Suspense` fallback) shows the K tile inside
    a dashed orbit with a pulsing ping and sweeping indeterminate bar; `Spinner`/`LoadingState`
    and skeletons were restyled to match. `App.tsx`/`ProtectedLayout.tsx` now reuse it.
- Redesign the homepage (`OverviewPage.tsx`): animated status hero with sweep-line top edge,
  live-signal equalizer bars, conic fleet-pulse ring with a rotating `.ring-sweep` highlight,
  six metric cards with count-up values, and upgraded alert/fleet panels. The sign-in page keeps
  the split-screen layout with the animated gradient headline, signal bars in the LAN badge,
  sweeping card edge and an orbiting decorative ring. Shell/topbar/sidebar polish keeps the same
  labels, roles, focus trap and mobile drawer behaviour.
- Raise the documented JS gzip ceiling from 210 to 214 KiB (`web/scripts/check-bundle.mjs`) to
  cover the new motion/loader/toast code while keeping headroom small; entry (180) and CSS (20)
  ceilings are unchanged. Recolour the dependency-free `web/public/favicon.svg` to match and
  update `web/src/components/Brand.tsx` documentation.

**Consequences.**

- *Positive:* the console has a distinctive, restrained professional identity with visibly richer
  interaction feedback (numbers, toasts, loaders, ambient motion, page transitions) in both themes
  and on mobile; no runtime dependency beyond two self-hosted font packages was added; API, RBAC
  and server behaviour are untouched. Web gate passes: typecheck, lint, 17 files / 163 tests,
  build and bundle check at **211.1 KiB JS** (214), **13.3 KiB CSS** (20), **167.2 KiB entry**
  (180). Headless Chromium Playwright captures verified login/overview (dark, light, mobile),
  toast, loading screen and alerts; axe-core reported 0 violations on login, overview, alerts and
  settings in both themes.
- *Negative:* JavaScript headroom is ~2.9 KiB, so the next UI feature needs its own budget
  decision; the README screenshot gallery still predates D-086/D-087 and is labelled as such;
  captures used the LAN preview server with offline simulator data, so the fleet-pulse ring shows
  0% online in those images. Firefox/WebKit and NVDA/TalkBack remain **Not tested**.
- *Neutral:* `@fontsource-variable/geist` and `@fontsource-variable/geist-mono` replace the
  previous font packages in `web/package.json`; both are OFL-1.1.
- *Revisit if:* the owner rejects this direction or wants a different palette; a future feature
  needs more JavaScript budget; or the screenshot gallery is recaptured from the release harness.

---

## D-088: The dashboard adopts the "ledger desk" identity and removes decorative AI tells

**Status:** Accepted - **Post-1.0.0** (2026-12-22)

**Context.** The owner rejected the D-087 "signal room" look (`3fbe646`) as still reading as
AI-made and asked for polished, deliberate colouring. The tells were visible: a near-black
background with a bright acid-lime accent, tracked-out uppercase micro-labels, monospace
eyebrows, numbered `01/02/03` cards, repeated identical rounded tiles, glow shadows and
decorative orbit/grid/aurora/signal-bar effects. The frontend remains presentation-only over
the existing API and RBAC; no route, permission, server contract or security control changed.

**Decision.**

- Replace the palette in `web/src/styles/index.css` with the "ledger desk" system named
  around the venue front desk:
  - **Dark (default):** green-ink background `#0e1513`, surface `#141d1a`, raised surface
    `#1b2723`, hairline border `#283630`, strong border `#3e5049`, text `#eef3f0`, muted
    `#9baaa4`, and a muted petrol accent `#86c5b0` (`#a3d7c5` hover, dark text `#0b1a15`).
  - **Light:** cool porcelain background `#f3f5f4`, white surface, `#e9eeeb` raised surface,
    `#d8e0dc` border, `#15201c` text, `#58665f` muted, deep petrol accent `#1d5b51`
    (`#15463e` hover, white accent text).
  - **Status-only hues:** rust/coral critical, amber warning, denim info and sage success,
    each with a soft tint used only for badges, alerts and states. Both palettes remain
    complete in `contrast.test.ts` for WCAG AA and sync `theme.tsx`, `public/theme-init.js`,
    `index.html` and `theme.test.tsx`.
- Typeface: replace Geist Variable with self-hosted **Schibsted Grotesk Variable** for the
  interface (one font family carries headings, body, labels and controls) and keep
  **Geist Mono Variable** only for identifiers and numeric code. Both stay same-origin under
  CSP `font-src 'self'`; package scripts and the bundle gate are unchanged.
- Remove the decorative vocabulary from the CSS and components: aurora orbs, grid
  backdrops, hero grid, sweeping lines, rotating orbit rings, equalizer bars, glow shadows,
  gradient text, `rise`/`stagger` entrance delays and tracked uppercase micro-labels.
  Surfaces are flat with 1px borders, 10-12px radii, a quiet 1px shadow, and readable
  sentence-case labels (`12.5px` medium) instead of mono eyebrows. Meaning still never
  relies on colour alone.
- Recompose the two hero screens:
  - `LoginPage.tsx` is a two-column layout: brand, promise and a plain ruled list of three
    facts on the left; a clean bordered sign-in panel on the right with the same heading
    (`Operator sign-in`), field labels, show/hide password control, button text and
    cookie note asserted by tests. No third decorative column.
  - `OverviewPage.tsx` is a composed operations view: a status panel with alert-queue and
    sessions actions plus a plain fleet-availability bar (no conic ring), a single divided
    metric strip for the six counters, then the existing alert and fleet panels. Data
    fetching, counts, links and empty/error states are unchanged.
- Restyle shell and primitives consistently (`BrandMark`, `AppShell`, `PageHeader`, buttons,
  badges/`Stat`, cards, inputs, fields, tables, toolbars, dialogs, menus, toasts, tooltip,
  pagination, loaders and states). Motion is limited to quick opacity/transform fades,
  count-up numbers, toast progress and the full-screen loader ring/bar, all disabled by the
  global `prefers-reduced-motion` override. The accent tile mark and flat recoloured
  `favicon.svg` remain the only brand ornament.
- No new dependency and no budget change: D-087's 214 KiB JS, 20 KiB CSS and 180 KiB entry
  ceilings remain in force (`web/scripts/check-bundle.mjs`). `README.md`, D-088 and
  `docs/PROJECT_STATUS.md` §44 record the change; the existing screenshot gallery remains
  pre-restyle and is labelled accordingly.

**Consequences.**

- *Positive:* the console reads as a calm, cohesive venue operations desk in both themes and
  at mobile width, without the generic dark-plus-neon/gradient/micro-label kit; secondary
  CSS drops from 13.3 KiB to 9.3 KiB gzip and JS to 209.1 KiB, leaving 4.9 KiB of JS headroom.
  Web gate passed: typecheck, lint, 17 files / 163 tests, build and bundle check (JS
  **209.1 KiB** / 214, CSS **9.3 KiB** / 20, entry **166.2 KiB** / 180). Headless Chrome
  captures of login, overview, alerts, sessions, fleet, inventory, events, audit, settings
  and administration in dark/light plus mobile login/overview were reviewed; axe-core 4.14.1
  reported 0 violations on login, overview, alerts and settings in both themes. No Rust
  source changed.
- *Negative:* `docs/screenshots/` still predates D-086/D-087/D-088 and is honestly labelled;
  screenshots were captured against the LAN preview server with simulator data and a scratch
  database, not the release harness; Firefox/WebKit and NVDA/TalkBack remain **Not tested**.
- *Neutral:* `@fontsource-variable/geist` (sans) leaves `web/package.json` while
  `@fontsource-variable/geist-mono` stays for identifiers/numerics; both remain OFL-1.1.
- *Revisit if:* the owner requests further visual changes, a future feature needs more
  JavaScript budget, or the screenshot gallery is recaptured.

---

## D-089: The dashboard gains an opening, loading and interaction motion system

**Status:** Accepted - **Post-1.0.0** (2026-12-23)

**Context.** After the D-088 "ledger desk" restyle removed the decorative motion vocabulary,
the owner reported the dashboard felt static: only a 200ms whole-page opacity fade and the
dialog/skeleton primitives remained visible. The console needed clear, polished opening,
loading and interaction feedback without reintroducing the rejected glow/orbit/signal-bar
kit, adding a UI or animation dependency, or breaking `prefers-reduced-motion`.

**Decision.**

- Add a CSS-only motion system in `web/src/styles/index.css` built on one smooth
  deceleration curve (`cubic-bezier(0.22, 1, 0.36, 1)` / spring for overlays):
  - **Opening:** `page-in` translates and scales the routed screen; `page-header` rises in;
    reusable `.reveal`, `.reveal-delay-1..5`, `.stagger`, `.list-stagger` and `.table-rows`
    animate page headers, overview panels, metric cells, alert/fleet rows and all data-table
    rows in a short sequence; the login screen choreographs brand, headline, copy, fact rows
    and the sign-in panel from the right; sidebar and top bar slide/fade in on shell mount.
  - **Loading:** `FullScreenLoader` gains a breathing brand tile, dual rotating/pulsing
    rings, sweeping progress bar and bouncing-dots label; `LoadingState` uses the same
    mini orbit plus staggered skeleton lines and dots; the toast lifetime rail and shimmer
    remain. `AppShell` shows a thin indeterminate top progress bar while any React Query
    request is in flight (`useIsFetching`), so route and live refreshes give visible feedback.
  - **Interaction/dismissal:** dialogs open with a centred scale/rise and close with a
    shorter reverse animation (using Tailwind's separate `translate` property so centring is
    preserved); menus, listboxes and tooltips pop open/closed; the mobile drawer slides in;
    toasts use a stronger 420ms spring; the active sidebar entry shows a sliding indicator
    and links nudge on hover; buttons press with a subtle scale; status dots ping and progress
    bars fill from the left; `CountUp` remains for numeric metrics.
  - **Accessibility:** the existing global `prefers-reduced-motion: reduce` override collapses
    all animation and transition durations to 0.01ms and iteration count to 1; focus rings,
    roles, labels and all test-asserted behaviour are unchanged.
- No dependency added and no budget change: D-087's ceilings remain JS 214 KiB, CSS 20 KiB
  and entry 180 KiB. `README.md`, D-089 and `docs/PROJECT_STATUS.md` §45 record the change.

**Consequences.**

- *Positive:* every screen and overlay now has visible opening/loading feedback while the
  palette and flat ledger-desk layout are untouched. Web gate passes: typecheck, lint, 17
  files / 163 tests, build and bundle check at **209.5 KiB JS** (214), **10.6 KiB CSS** (20)
  and **166.4 KiB entry** (180). Headless Chrome computed-style checks confirmed the
  animation names/durations on login, overview, alerts, dialogs, mobile drawer and
  reduced-motion collapse; mid-animation captures verified the visible motion and the dialog
  centring fix.
- *Negative:* the CSS payload grew by 1.3 KiB gzip (still 9.4 KiB under budget); more
  elements animate, so very low-end hardware may notice brief work during first paint, and
  Firefox/WebKit plus assistive-technology motion checks remain **Not tested**.
- *Neutral:* `Spinner` remains as a shared primitive even though `LoadingState` now uses the
  branded mini loader.
- *Revisit if:* the owner wants stronger or calmer motion, or a future change reintroduces
  layout-heavy animation.

---

## D-090: The dashboard adopts the "floor control" identity

**Status:** Accepted - **Post-1.0.0** (2026-12-23)

**Context.** After the D-088 "ledger desk" restyle and D-089 motion pass, the owner asked for
a more professional, cooler frontend that matched KRIDA's gaming-centre subject instead of a
generic admin panel. The tree also carried an uncommitted ledger-desk refinement (venue-floor
station grid, active-sessions panel on the overview and a signal-path block on sign-in). The
frontend remains presentation-only over the existing API and RBAC; no route, permission,
server contract or security control changed. The active-sessions panel uses the existing
read-only sessions endpoint already used by the Sessions screen.

**Decision.**

- Replace the palette in `web/src/styles/index.css` with the **"floor control"** system,
  named for a venue operations desk next to the gaming floor:
  - **Dark (default):** ink-navy background `#070b13`, surface `#0e1522`, raised surface
    `#162131`, border `#223147`, strong border `#3a4e6b`, text `#edf3fb`, muted `#94a6bf`,
    electric sky accent `#57c7ff` (`#8ad9ff` hover, dark text `#04141f`, soft `#102a3d`).
  - **Light:** cool paper background `#eef2f7`, white surface, `#e3eaf3` raised surface,
    `#d0dae8` border, `#0c1626` text, `#4f6078` muted, deep blue accent `#0b5fd0` (`#084aa5`
    hover, white text, soft `#dbeafe`).
  - **Status-only hues:** coral critical, amber warning, periwinkle info and emerald
    success, each with a soft tint used only for badges, alerts and live states. Both themes
    pass `contrast.test.ts` WCAG AA; `theme-color` is `#070b13` / `#eef2f7` across
    `theme.tsx`, `public/theme-init.js`, `index.html` and `theme.test.tsx`. The favicon is
    recoloured blue with a green status dot.
- Typography: replace `@fontsource-variable/schibsted-grotesk` with
  `@fontsource-variable/archivo` (`wdth.css`, weight 100-900 and width 62-125%, OFL-1.1),
  imported in `web/src/main.tsx`. One family now carries body text at normal width plus
  display roles through the width axis: `.type-display` (84% width, 700) for page titles,
  hero headlines and status headlines, `.type-title` (90%, 650) for section titles and
  `.type-stat` (78%, 700) for scoreboard numerals. Geist Mono Variable stays for identifiers
  and tabular code. Both remain same-origin under CSP `font-src 'self'`.
- Shell (`AppShell.tsx`): the sidebar becomes a solid control rail with the brand header,
  sentence-case navigation groups, an active accent rail and a hardware-style server card
  (version badge, Protocol and Scope rows). The sticky top bar adds an isolated local
  **venue clock** (`VenueClock`, one-second tick that re-renders only itself), live-channel
  badge, theme toggle and account menu. Mobile drawer roles, focus trap, dismissal and
  strings asserted by tests are unchanged.
- Sign-in (`LoginPage.tsx` + new `LoginFloorMap.tsx`): a two-column layout with a condensed
  headline, supporting copy and a **venue signal path** panel: an inline SVG floor schematic
  drawn from theme tokens with 24 gaming stations in three rows, one ringed alert station,
  one active session, a venue server rack, an operator desk, an animated LAN backbone, a
  legend and the three-step pipeline. Station tiles boot once on load and the wires flow;
  the panel is hidden below `sm` so the form stays reachable. The form heading, labels,
  show/hide password, button text, cookie note and single `main` landmark are unchanged.
- Overview (`OverviewPage.tsx`): status board with a status rail, condensed headline,
  actions and a panel-inset availability card using a **segmented LED-style meter**
  (`.level-meter`); six-cell metric strip with condensed numerals; a **Venue floor** station
  grid over all enrolled PCs (identity LED, device count or offline state, location, open
  alert rail/badge, legend, responsive 2-6 columns); the existing **Needs attention** queue;
  and a live **On the floor now** panel backed by `GET /api/v1/sessions?state=active&limit=6`
  using `sessionTiming`. Loading, empty, error and link targets are preserved.
- Shared primitives: condensed `PageHeader`; tighter card/`CardHeader` typography; primary
  button inner highlight; pill badges; scoreboard `Stat`; inset input/select fields; table
  header tint and row hover; toolbar, dialog (rounded-2xl with lightly blurred overlay),
  menu, tooltip, toast, pagination, loader and state panels all read the new tokens. Motion
  is retuned slightly, and the global `prefers-reduced-motion` override now also zeroes
  `animation-delay` and `transition-delay` so staggered rows and floor-map stations never
  wait invisible for reduced-motion users.
- No budget change: D-087 ceilings remain JS 214 KiB, CSS 20 KiB and entry 180 KiB.
  `README.md`, D-090, `docs/PROJECT_STATUS.md` §46 and the bundle-check comment record the
  change; the pre-refresh `docs/screenshots/` gallery remains labelled as such.

**Consequences.**

- *Positive:* the console has a distinct identity derived from the venue floor - condensed
  scoreboard type, blue/amber status lighting, a station-grid overview and a LAN floor
  schematic - in both themes and at mobile width. Web gate passes: typecheck, lint, 17 files
  / 163 tests, build and bundle check at **211.6 KiB JS** (214), **11.9 KiB CSS** (20) and
  **167.7 KiB entry** (180). Headless Chrome captures covered login, overview, alerts,
  sessions, fleet, inventory, events, audit, settings, administration, alert detail, rule
  dialog, account menu, mobile login/drawer/overview; axe-core 4.14.1 reported 0 violations
  on login, overview, alerts and settings in both themes; reduced-motion computed styles
  confirmed zero delay and `1e-05s` duration. Rust workspace gate re-ran green with no Rust
  source changed.
- *Negative:* JS headroom shrank from 4.9 KiB to 2.4 KiB (floor schematic, venue clock,
  station grid and active-session panel), so a future UI feature needs its own bundle
  decision; Archivo's Latin woff2 subset is 90.1 KiB against Schibsted's 46.8 KiB (other
  subsets are unicode-range-gated), a modest cost on a LAN console but still a larger cold
  font download; `docs/screenshots/` remains pre-refresh and is honestly labelled;
  Firefox/WebKit and NVDA/TalkBack remain **Not tested**.
- *Neutral:* `@fontsource-variable/archivo` 5.3.1 replaces `@fontsource-variable/schibsted-grotesk`
  (both OFL-1.1); Geist Mono stays. The previously uncommitted ledger-desk refinements are
  folded into this commit rather than discarded.
- *Revisit if:* the owner wants further visual changes, a future feature needs the remaining
  JavaScript budget, or the screenshot gallery is recaptured.

---

## D-091: The frontend moves to a React + Node.js Webpack/Jest toolchain with shadcn/ui

**Status:** Accepted - **Post-1.0.0** (2026-12-24)

**Context.** The owner asked for the dashboard frontend to be React + Node.js, explicitly
without Vite, and to adopt shadcn/ui and current UI guidance. KRIDA's production architecture
serves a static SPA from the Rust server on the same origin as the API (D-040), which keeps
CORS out of deployments, allows a `SameSite=Strict` cookie and keeps one LAN service. The
owner confirmed keeping that serving model: Node.js owns the build, development server and
test runner, while production still ships `web/dist` to the Rust static handler. No API
contract, route permission, database migration, alert rule or server-side authorization
changed.

**Decision.**

- **Remove Vite and Vitest completely.** Remove `vite`, `@vitejs/plugin-react`,
  `@tailwindcss/vite` and `vitest`, delete `web/vite.config.ts` and `web/tsconfig.node.json`,
  and remove the Vite script tag from `web/index.html`. Remove the old individual
  `@radix-ui/react-*` packages and `tw-animate-css` once shadcn/ui moved primitives onto the
  unified `radix-ui` package. `@testing-library/jest-dom` is pinned to `6.9.1`: 8.0.0's
  optional peer pulled Vitest/Vite back into the lockfile and 6.10.0 is a deprecated minor.
- **Node.js build and dev server.** Add `webpack.config.cjs` using Webpack 5.114, SWC
  (`swc-loader` + `@swc/core`) for TypeScript/TSX, `postcss-loader` with
  `@tailwindcss/postcss` for Tailwind 4, `mini-css-extract-plugin` and
  `css-minimizer-webpack-plugin` for CSS, asset modules for same-origin fonts, `html-webpack-plugin`
  to inject the hashed entry, and `copy-webpack-plugin` for `public/`. Production output keeps
  the `assets/index-<hash>.js` / `.css` layout the Rust handler accepts, with no Node.js runtime
  in a deployed venue. `pnpm dev` runs `webpack serve --mode development` on
  `http://127.0.0.1:3000` with hot reload, history fallback and an `/api` + `/healthz` proxy to
  `KRIDA_DEV_SERVER` (default `https://127.0.0.1:8080`, `secure: false`, WebSocket forwarding);
  `pnpm build` runs `tsc -b && webpack --mode production`.
- **Jest 30 + Testing Library.** Replace Vitest with Jest 30.5 + `jest-environment-jsdom`,
  a custom `src/test/swcTransformer.cjs` that always emits CommonJS (including for async
  transforms, so ESM-only dependencies cannot leak into `require`), and `src/test/environment.cjs`
  which installs `node:util` text codecs and `whatwg-fetch` into jsdom. `src/test/setup.ts`
  polyfills `File.arrayBuffer` through `FileReader`; `src/test/globals.ts` provides the
  `stubGlobal` / `unstubAllGlobals` helpers used by the migrated tests. The 17 test files were
  migrated to Jest APIs (`jest.fn`, `jest.mock` with `jest.requireActual`, `toThrow`, no
  `vi.hoisted`), `contrast.test.ts` reads `index.css` with `node:fs` instead of a bundler
  `?raw` import, and `count-up.tsx` checks `process.env.NODE_ENV === "test"`. React Router is
  pinned to `7.18.8` (from 8.5.4) because its Node CJS build is compatible with Jest on the
  reference Node 26 runtime; the routing APIs in use are unchanged. The suite remains 17 files
  / 163 tests, all passing.
- **shadcn/ui.** Add `components.json` (`radix-nova` style, CSS `src/styles/index.css`,
  `@/*` aliases, lucide icons) and dependencies `radix-ui`, `cn` and
  `class-variance-authority`. Registry components live in `web/src/components/ui`:
  `button`, `badge`, `card`, `input`, `label`, `textarea`, `dialog`, `dropdown-menu`,
  `tooltip`, `table`, `skeleton`, `separator`, `alert`, `native-select` and `switch`,
  customised to KRIDA tokens rather than the default neutral palette. App wrappers keep the
  console's API and accessibility behaviour: `panel.tsx` wraps shadcn Card, `app-dialog.tsx`
  wraps shadcn Dialog with controlled-dialog focus restoration, `app-tooltip.tsx` wraps
  shadcn Tooltip, `data-table.tsx` wraps shadcn Table with sortable headers and keyboard
  scroll container, `menu.tsx` wraps shadcn DropdownMenu, `field.tsx` uses shadcn Label, and
  `toolbar.tsx` Select wraps shadcn NativeSelect. Settings and rule editing use shadcn Switch
  for enable toggles; inputs, textareas and action buttons use shadcn primitives. The
  existing floor-control palette, typography and layout identity are preserved.
- **UI guidelines polish.** Add `touch-action: manipulation`, `-webkit-tap-highlight-color`,
  scroll padding for the sticky top bar, `overscroll-behavior: contain` on dialogs/menus and
  the mobile drawer, balanced headline wrapping, `…` in pending/loading copy and
  `autoComplete="off"` on non-auth numeric fields. No visual regression to test-asserted
  strings, roles or focus behaviour.
- **Budget decision.** The Webpack CommonJS runtime plus shadcn/Radix dependencies move the
  measured tree to **244.8 KiB JS**, **14.1 KiB CSS** and **186.2 KiB entry** gzip. D-087's
  ceilings are therefore raised in `web/scripts/check-bundle.mjs` from 214 to 256 KiB JS and
  from 180 to 196 KiB entry; CSS stays at 20 KiB. `README.md`, D-091, `docs/PROJECT_STATUS.md`
  §47, `docs/ARCHITECTURE.md`, `docs/DEVELOPMENT.md`, `docs/TESTING_STRATEGY.md` and the
  `web.rs` comment are updated.

**Consequences.**

- *Positive:* the frontend is a React + Node.js project with no Vite or Vitest package in the
  manifest, lockfile, configs or scripts; shadcn/ui primitives are the real component layer;
  production deployment is unchanged (static `web/dist` on the Rust server, same CSP and
  same-origin cookie); Webpack dev server at `http://127.0.0.1:3000` serves login and deep
  links through the proxy; `pnpm typecheck`, `pnpm lint`, `pnpm test` (17 files, 163 tests),
  `pnpm build` and `pnpm bundle:check` pass; axe-core 4.14.1 reports 0 violations on login,
  overview, alerts and settings in both themes; headless Chromium captures cover the migrated
  dark/light/mobile screens, settings switches, dialogs and account menu.
- *Negative:* the documented JS ceiling moved by 42 KiB (measured 244.8 / 256, 11.2 KiB
  headroom) and entry by 16 KiB (186.2 / 196, 9.8 KiB headroom) because Webpack and shadcn/Radix
  are larger than the Vite tree; Jest in-band runs take longer than Vitest did; React Router
  is one major behind latest for Jest compatibility; `docs/screenshots/` is still the
  pre-refresh gallery; Firefox/WebKit and NVDA/TalkBack remain **Not tested**.
- *Neutral:* Node.js is a build/dev/test tool only, not a production service; `krida-server`
  still serves `web/dist` and the Rust static handler is unchanged apart from a comment;
  Swc-loader/SWC minify is the transformer/minifier choice; `cn` 0.5.2 replaces the local
  class-join helper with shadcn's merge utility.
- *Revisit if:* the owner wants a real Node.js production server instead of static serving,
  a future feature needs more JavaScript budget, or React Router can return to 8.x once the
  Jest/Node ESM path is settled.

---

## D-092: Data loading uses layout-matched skeleton screens

**Status:** Accepted - **Post-1.0.0** (2026-12-24)

**Context.** The owner asked for skeleton loading. The dashboard already had a generic
orbiting-brand `LoadingState` and a branded full-screen loader, but first-paint data loads
showed a spinner-like block with three short lines that did not resemble the screen about
to appear, so the layout jumped when data arrived. shadcn `Skeleton` was already present
from D-091. No API contract, route permission, query, migration or server-side
authorization changed.

**Decision.**

- Add `web/src/components/ui/loading-skeletons.tsx` with layout-matched, accessible
  compositions built on shadcn `Skeleton`:
  - `TableSkeleton` for the paged list screens (alerts, fleet, inventory, events, sessions
    and audit): a header strip, readable row placeholders with varied line widths and a
    footer carrying the visible status label and pagination placeholders.
  - `OverviewSkeleton` shaped like the real overview (status board, six-cell metric strip,
    venue-floor station grid and the two lower panels), with the visible
    "Reading the venue" status label.
  - `StationGridSkeleton` and `RowsSkeleton` for the overview's card-level floor, alert
    and active-session loads.
  - `DetailSkeleton` for alert detail and PC detail: back link, title block, main/side
    panels and lower evidence panel.
  - Every composition uses `role="status"` with `aria-busy="true"` and keeps the existing
    visible loading labels (`Loading alerts`, `Loading the alert`, `Loading the PC`,
    `Loading the inventory`, etc.) so assistive technology and the existing e2e harness
    see the same status strings.
- Rewrite `LoadingState` in `states.tsx` as a compact skeleton block (header skeleton,
  visible label with bouncing dots, four skeleton lines) with an optional `className` for
  direct-in-card placements such as `HealthCard` and `SessionDetailDialog`; it stays the
  loading state for settings, administration and other embedded panels. Convert the PC
  page session card's pending text to skeleton lines too.
- Keep the branded `FullScreenLoader` for the initial session check and lazy route chunks
  (boot-time chrome, not data loading). The existing `.skeleton` shimmer animation is
  suppressed by the global `prefers-reduced-motion` rule; no new animation or dependency
  was added.

**Consequences.**

- *Positive:* every data-loading screen now has a skeleton that approximates its final
  layout in both dark and light themes, the overview first load keeps its page header
  visible and shows a structured skeleton instead of a spinner, and status labels remain
  announced. Web gate passes: typecheck, lint, 17 files / 163 tests, build and bundle check
  at **244.8 KiB JS** / 256, **14.1 KiB CSS** / 20, **186.2 KiB entry** / 196. Delayed-API
  headless Chromium captures verified the overview, alerts table and alert detail
  skeleton states in dark and light, then confirmed the settled screens unchanged;
  axe-core 4.14.1 reported 0 violations on login, overview, alerts and settings in both
  themes. No Rust source changed.
- *Negative:* the skeleton library adds ~1.6 KiB JS and ~0.2 KiB gzip CSS (still 11.2 KiB
  and 5.9 KiB below the reviewed ceilings); `docs/screenshots/` remains the pre-refresh
  gallery; Firefox/WebKit and NVDA/TalkBack remain **Not tested**.
- *Neutral:* `FullScreenLoader` is intentionally retained for session/route boot; loading
  labels stay English strings matching the rest of the console.
- *Revisit if:* the owner wants skeletons for a future screen or the loading copy/locale
  changes.

---

## D-093: Glass interface layer - Glisse controls and Liquid Glass UI surfaces

**Status:** Accepted - **Post-1.0.0** (2026-12-25)

**Context.** The owner asked for the Apple-style glass components shown on
`glisse.kelvinzhang.com/docs/components/glass` and
`liquidglass.onemorethink.dev/docs` to be used across the KRIDA dashboard. The
console already had the shadcn/ui + Radix layer from D-091 and the "floor
control" palette (D-090). The change had to preserve every API call, permission,
route, focus contract and test-visible label, keep both themes AA-readable, and
account for real bundle cost rather than hiding it.

**Decision.**

- **Glisse 1.0.2 (MIT) is the control layer.** It supplies the glass `Button`,
  `Input` / `SearchField`, `Select`, `Switch`, `Slider`, `Stepper`, `Checkbox`,
  `Menu`, `ContextMenu`, `Modal`, `Progress`, `Spinner`, `Glass`, `Sidebar` +
  parts, `ScrollArea`, `TabBar`, `Toolbar` and `Tooltip`-free primitives. KRIDA
  wrappers keep the call-site APIs: `ui/button.tsx` maps the console's
  primary/secondary/ghost/danger vocabulary and compact sizes to Glisse;
  `ui/input.tsx` adapts `onValueChange` back to `onChange(event)`; `ui/toolbar.tsx`
  wraps `SearchField` and `Select`; `ui/switch.tsx`, `ui/spinner.tsx` and
  `ui/app-dialog.tsx` delegate to Glisse's controls and native modal `<dialog>`
  while keeping focus restoration and `aria-describedby`. `ui/panel.tsx`,
  `Toaster.tsx` and `ui/states.tsx` use `Glass`; `AppShell.tsx` uses the Glisse
  `Sidebar`, `TabBar`, `Menu` (account menu), `ScrollArea` and `Progress`.
- **Glisse is themed through `--lg-*` tokens, not component overrides.** The
  `:root` and `[data-theme="light"]` blocks in `styles/index.css` map fill, on/off,
  destructive, surface, sidebar, selection, hover, separator, edge and drop to
  the KRIDA palette so both themes keep AA contrast. A decorative
  `GlassBackdrop` (radial colour + operations grid, `aria-hidden`, marked
  `data-glisse-backdrop`) gives clear glass something to refract.
- **Liquid Glass UI (MIT) is vendored verbatim for WebGL glass surfaces.** The
  whole component folder and its `LICENSE` live under
  `web/src/components/liquid-glass/`; `@ui-sdk/core` and `@ui-sdk/react` are
  pinned to `0.1.0-beta.13` (the version the copied components were built
  against). The dashboard uses `GlassCard` + `GlassBadge` on the overview
  hero, `GlassTabs` for the Settings sections, and `GlassButton` (via
  `ui/glass-link-button.tsx`, `asChild`) for router links and download anchors.
  Only those files are imported directly; the barrel `index.ts` is not imported
  by the app, so the other copied components are not bundled. `erasableSyntaxOnly`
  is off in `tsconfig.app.json` because the verbatim engine uses TypeScript
  parameter properties; SWC still erases them. The vendored folder is exempt
  from KRIDA's ESLint rules but remains type-checked. The copied files were not
  edited.
- **Theme and cascade integration.** Tailwind's `dark:` variant is bound to
  `[data-theme="dark"]` (`@custom-variant dark`) so Liquid Glass labels follow
  the operator's stored theme rather than the OS. Custom CSS pins positioning or
  widths where Glisse's unlayered stylesheet would beat layered Tailwind
  utilities (desktop sidebar visibility, mobile drawer, floating tab bar,
  compact rule fields, top progress rail). Persistent layout entrance animations
  use `animation-fill-mode: backwards` instead of `both`, so settled rows/cards
  do not keep a transform stacking context that would cover in-place menus.
- **Navigation and mobile.** The desktop rail is Glisse's floating `Sidebar`; the
  mobile drawer is a `Glass` dialog with the same focus trap and Escape/restore
  contract as before, and the primary sections also appear in a fixed floating
  `TabBar` on viewports below 768 px (the routed content reserves bottom space).
  Secondary screens (`/settings`, `/inventory`, `/events`, `/audit`,
  `/administration`) deliberately select no primary tab. Glisse's
  `SidebarInset` renders `<main>`, so the routed skip-link target is a plain
  `div` and there is one `<main>` landmark.
- **Row-action menus stay shadcn/Radix `DropdownMenu`.** Glisse's `Menu` grows
  in place; inside the paged tables its card is clipped by the horizontal
  scroll container and by scaled row stacking contexts. Radix portals the same
  menu to `<body>`, so Sessions and Inventory row actions keep their existing
  glass-tinted Radix menu. Glisse `Menu` is still used for the shell account
  menu and Glisse `ContextMenu` for overview station actions. The shared Radix
  menu surface was restyled to the glass palette.
- **Rule editing keeps exact seconds.** The rule dialog uses Glisse `Slider`
  beside editable numeric fields; validation uses the server's accepted ranges
  (verification 0-3600 s, cooldown 0-86400 s), rejects non-numeric/out-of-range
  values, and saves exact seconds. The slider is an aid, not the only way to set
  a value.
- **Bundle gate raised with measured justification.** Liquid Glass is split
  into an async shared chunk loaded only on screens that use it; Glisse is in
  the entry because the shell and sign-in controls need it. The measured tree
  is **386.7 KiB JS / 23.2 KiB CSS / 228.1 KiB entry** gzip, versus
  **244.8 / 14.1 / 186.2** before. `web/scripts/check-bundle.mjs` ceilings move
  from 256/20/196 to **416/28/244** KiB with 29.3 / 4.8 / 15.9 KiB headroom.

**Consequences.**

- *Positive:* every screen now uses one coherent glass control system in both
  themes; the overview status board, settings tabs, sign-in card, sidebar,
  mobile tab bar, menus and dialogs have real glass material, motion and
  fallbacks; no API, database, permission, server or static deployment shape
  changed; the production dashboard remains static `web/dist` on the Rust
  server under the existing CSP (which already permits inline styles for Radix
  positioning). Web checks pass: typecheck, lint, 17 files / 167 tests, build
  and bundle gate. Headless Chromium interaction checks cover login, context
  menu, row menus, rule dialog save payload, mobile tab navigation and drawer.
  axe-core 4.14.1 reports 0 violations on 25 audited states (nine desktop routes
  in both themes, the rule dialog in both themes, login in both themes, mobile
  overview in both themes and the mobile drawer).
- *Negative:* JavaScript grows by 141.9 KiB gzip over the pre-glass build
  (Glisse in the entry; Liquid Glass engine + UI SDK in the lazy chunk), entry by
  41.9 KiB and CSS by 9.1 KiB; the ceilings were raised accordingly. On a browser
  without WebGL2 the Liquid Glass surfaces fall back to CSS frosted looks and
  Glisse keeps its own reduced-transparency fallback. The copied Liquid Glass
  folder includes components not currently used and must be re-copied verbatim
  when upgrading. `docs/screenshots/` is still the pre-glass gallery.
  Firefox/WebKit, NVDA/TalkBack, real touch devices and a physical venue LAN
  were **not tested**.
- *Neutral:* Node.js remains build/dev/test only; no runtime CDN is introduced;
  Glisse and Liquid Glass UI are MIT dependencies/notice files in the tree
  (`glisse` package licence and `web/src/components/liquid-glass/LICENSE`).
- *Revisit if:* the owner wants more Liquid Glass components (inputs, dialogs,
  popovers, slide-to-confirm, toasts) or a leaner bundle; the async engine chunk
  and Glisse entry are the first places to split or trim; also revisit the table
  row menu choice if Glisse adds portal support.

---

## D-094: Complete Glisse and Liquid Glass UI component adoption

**Status:** Accepted - **Post-1.0.0** (2026-12-26)

**Context.** D-093 moved everyday controls onto Glisse and wired only a subset
of Liquid Glass UI (`GlassCard`, `GlassBadge`, `GlassTabs` and link buttons).
The owner then asked that every user-facing component and animated effect shown
on both reference sites be used across the dashboard, not just the subset, and
that the interactive motion be visible in the running product. The change had to
preserve API contracts, server-side permissions, routes, focus behaviour,
test-visible labels, both themes and the existing accessibility guarantees.

**Decision.**

- **Liquid Glass UI coverage is complete.** Every user-facing component in the
  vendored folder is imported by production code (concrete files only, never the
  barrel `index.ts`):
  - `GlassActionButton` with the `sweep` page transition on Login sign-in and
    Settings "Save policy" (`change()` moves focus/route after the wave);
  - `GlassInput` for the Login email (clear droplet, invalid shake);
    `GlassSelect` for Start Session booked length;
  - `GlassDropdownMenu` on Overview "Jump to" and Inventory "Data"; `GlassMenu`
    on Alert detail row actions; `GlassPopover` on the sidebar Venue server card
    and Audit date filters;
  - `GlassDialog` on Inventory retire; `GlassSlideToConfirm` on End Session;
  - `GlassButtonGroup` on the Overview hero (stacks vertically below `sm`);
  - `GlassSearch` as the topbar command palette searching navigation pages and
    real PCs (lazy-loaded shell component);
  - `GlassAccordion` for the Settings help tiles; `GlassDateReel` for Audit
    From/To dates;
  - `GlassToaster` replaces the custom toast host; the existing `toast.*` call
    surface now delegates to UI SDK's queue, live regions, stacking, swipe,
    page-lean, Show less and Clear all;
  - `GlassTabBar` switches Administration Operators / Enrolment tokens;
  - Liquid Glass controls `Checkbox` (Inventory "Needs attention" filter),
    `Switch` (rule enabled toggle) and `RangeSlider` (Settings policy minutes,
    with `GlassCounter` rolling digits);
  - the D-093 set (`GlassButton`, `GlassCard`, `GlassBadge`, `GlassTabs`,
    `GlassLinkButton`) remains. Shared effects are active through their
    components: `GlassLens` travels in `GlassTabs`/`GlassTabBar`, `GlassPopup`
    morphs/stretches/grows selects, dropdowns, menus, popovers and dialogs, and
    `GlassSweep` drives the action-button wave.
- **Glisse coverage is complete.** Newly wired components sit beside the D-093
  set: `Checkbox` in Settings ("Enabled rules only"), `Combobox` for the Alerts
  PC filter, `SegmentedControl` for the Alerts state filter, `RadioGroup` for
  rule severities, `Sheet` for the Events report, and `Dialog` for Deactivate
  operator. Together with D-093 this uses every exported Glisse control:
  Button, Checkbox, Combobox, ContextMenu, Dialog, Glass, Input, Menu, Modal
  (+ parts), Progress, RadioGroup, ScrollArea, SearchField, SegmentedControl,
  Select, Sheet, Sidebar (+ parts), Slider, Spinner, Stepper, Switch, TabBar and
  Toolbar.
- **Portal, layer and responsive rules.** Popups, menus and dialogs stay in
  their top layer/portal above page content; table row-action menus remain
  Radix `DropdownMenu` because Glisse `Menu` is clipped by horizontal table
  scrollers. Heavy shell pieces (`GlobalSearch`, `VenueServerCard`) are
  `React.lazy` imports; `Toaster` imports `GlassToaster` directly. The hero
  button group stacks under 640 px via responsive utility overrides, and the
  app shell uses `overflow-x: clip` so the glass canvas bleed of `GlassTabBar`
  cannot create a horizontal scrollbar on mobile. The Venue server trigger's
  explicit `aria-label` was removed so its accessible name contains its visible
  text (axe `label-content-name-mismatch`).
- **Bundle gate raised with measured justification.** Importing the complete
  Liquid Glass set pulls its vendored engine and UI SDK into the shared bundle.
  The measured gzip tree is **626.5 KiB JS / 23.8 KiB CSS / 361.7 KiB entry**
  (D-093 was 386.7 / 23.2 / 228.1). `web/scripts/check-bundle.mjs` ceilings move
  from 416/28/244 to **680/28/392 KiB**, leaving 53.5 / 4.2 / 30.3 KiB headroom
  (about 8%). CSS stays at 28 KiB.

**Consequences.**

- *Positive:* both requested component libraries are now fully used by real
  dashboard flows, with their animations observable in Chromium: login sweep and
  input droplet, pulsing live badge, morphing/growing/stretching popups and
  menus, sliding tab lens, policy range sliders with rolling counters, rule
  radio group and switch, slide-to-confirm end session, date reels, search
  droplets with page and PC results, accordion tiles, page-lean stacked toasts
  and tab-bar section switch. No server, database, permission or API contract
  changed. Web checks pass: typecheck, lint, 17 files / 164 tests, production
  build and bundle gate. Headless Chromium checks exercised every changed flow;
  no console/page errors were recorded. axe-core 4.14.1 reports 0 violations on
  26 audited states: 8 desktop routes in dark, 6 desktop routes in light, 3
  mobile light routes, login desktop dark/light and mobile light, the rule
  dialog in dark/light, and the End Session, Retire, Event sheet and Audit date
  reel overlays. The Rust server serves the rebuilt `web/dist` on port 3000
  immediately because `/` is `no-store` and static assets are read from disk;
  the new entry asset returned 200.
- *Negative:* gzipped JavaScript grows by 239.8 KiB over D-093 (133.6 KiB in
  the entry) and CSS by 0.6 KiB; the ceilings were raised with measured headroom
  rather than waived. Unit test count moves from 167 to 164 because the custom
  toast-store tests (queue ordering, pointer pause, manual timers) were replaced
  by 7 tests of the library-backed host (landmark, polite/assertive live region,
  trimming, three-card stack cap, close button, Escape) whose queue/timers are
  now owned by `@ui-sdk/core`. Browsers without WebGL2 fall back to the
  libraries' CSS frosted looks. Firefox/WebKit, NVDA/TalkBack, physical touch
  hardware and a real venue LAN remain **not tested**. `docs/screenshots/` is
  still the pre-refresh gallery.
- *Neutral:* both libraries remain MIT with their licence files intact;
  vendored Liquid Glass files were not edited; no runtime CDN or server change
  was introduced.
- *Revisit if:* the owner wants a leaner first load (route-level engine deferral
  or dropping the Login Liquid Glass field would be the first candidates), or if
  Glisse adds portal support for its `Menu`. Recapture `docs/screenshots/` when
  visual churn settles.

## D-095: "Night Broadcast" dashboard redesign - replace the glass layer

**Status:** Accepted - **Post-1.0.0** (2026-12-26)

**Context.** The owner rejected the Glisse / Liquid Glass interface and asked for a
complete redesign of the KRIDA venue console from scratch: a new visual identity,
layout, typography, surfaces, navigation, components and motion, in dark and light
themes on desktop and at 390 px. The redesign had to keep every route, URL filter
contract, API call, mutation payload, Zod schema, permission gate and test-visible
label, and had to deliver a complete token/component system with verified browser
flows rather than a concept.

**Decision.**

- **Direction: "Night Broadcast".** A stadium scoreboard crossed with a broadcast
  control desk. Carbon and cool-concrete grounds, 1-2 px rules, squared geometry
  (radii capped at 10 px), oversized Barlow Condensed display type, IBM Plex Sans
  body copy and Geist Mono for indices and telemetry. Floodlight lime is the single
  brand signature on dark; light mode maps the accent role to deep pitch green and
  keeps lime as a flat highlight block. Status colours (red, amber, sky, mint) are
  reserved for state and always pair with text and square markers. No glass, blur,
  glow, purple gradients or pill badges.
- **Dependencies removed.** `glisse`, `@ui-sdk/core`, `@ui-sdk/react` and
  `@fontsource-variable/archivo` were removed together with the vendored
  `src/components/liquid-glass/` directory, `GlassBackdrop`, `LoginFloorMap` and
  `glass-link-button`. Fonts are now `@fontsource-variable/ibm-plex-sans`,
  `@fontsource/barlow-condensed` and `@fontsource-variable/geist-mono`, all bundled
  same-origin through Webpack asset modules.
- **Design system first.** `web/src/styles/index.css` now holds the complete token
  palette (dark + light, checked by `contrast.test.ts`), type roles, a 4/8 px spacing
  rhythm, radii, focus rings, motion keyframes and the component classes. Shared
  primitives in `web/src/components/ui/` were rebuilt as solid ruled controls on
  Radix primitives, Lucide icons and native form elements: buttons, link buttons,
  inputs, textarea, selects, switches, panels, badges, stats, tables, pagination,
  dialogs, drawers, tabs, dropdown menus, tooltips, popovers, toasts, skeletons and
  empty/error/permission states.
- **Shell and routes rebuilt.** A fixed 248 px grouped rail, utility band with
  breadcrumb trail, Ctrl/Cmd+K command palette over pages and server-searched PCs,
  venue clock, live channel, theme toggle, account menu and venue-server popover; on
  mobile a five-item bottom dock plus a modal navigation drawer. Login was rebuilt as
  a split editorial "front door" with an access panel. Overview became a status board
  with marquee, giant status word, availability meter, telemetry strip and a venue
  floor grouped by real PC location with Open/Alerts quick actions. Alerts, alert
  detail, sessions, fleet, PC detail, inventory, events, audit, settings,
  administration, 404 and all dialogs/drawers were moved onto the new system.
  Settings was rebuilt (native minute fields + sliders, save-policy confirmation
  dialog, rule table, reference accordions); Events uses a right-hand Drawer;
  End Session requires the desk/equipment check before ending.
- **Contracts preserved.** API client, schemas, auth/live providers, URL filters,
  mutations and permissions were untouched. One quick-action bug was corrected:
  Overview and Alert detail linked to `/alerts?pc=<id>` while the Alerts screen reads
  `pc_id`; both now link to `/alerts?pc_id=<id>` so the filter applies.
- **Verification harness added.** `web/scripts/ui-fixture.mjs` serves the production
  `dist/` plus an in-memory contract API and minimal WebSocket hello; it is a QA
  dependency only. `web/scripts/ui-qa.mjs` (Playwright-core + system Chrome +
  axe-core) audits 13 screens x dark/light x 1440x900/390x844, 14 overlay types in
  both themes, and 24 end-to-end flows, refreshing 72 WebP captures in
  `docs/screenshots/` and writing `docs/ui-audit-report.json`.

**Consequences.**

- *Positive:* measured bundle falls from **626.5 / 23.8 / 361.7 KiB** gzip
  (JS/CSS/entry) to **255.3 / 15.5 / 190.7 KiB**. Budgets in
  `web/scripts/check-bundle.mjs` are reset to **300 / 22 / 220 KiB** (~15-18%
  headroom). Final checks passed: typecheck, lint, 17 suites / 164 tests, production
  build, bundle check. Browser QA: **0 axe violations** across 52 route states and
  28 overlay states, 0 page overflow failures, 0 unexpected console/page errors,
  **24/24 flows passed**. Gallery replaced with 72 captures; README and
  `docs/UI_REDESIGN.md` rewritten for the new identity.
- *Negative / not tested:* browser evidence is Chromium-only; Firefox/WebKit and an
  NVDA/TalkBack pass remain **not tested**. The QA run uses the in-memory fixture, not
  the Rust server, PostgreSQL or physical gaming PCs, so server/hardware behaviour is
  not claimed as retested. All manual screen-reader and real-device touch checks
  remain open.
- *Neutral:* no backend, database, agent, deployment or API contract changed. The
  fixture and QA script are dev-only and are not bundled into `web/dist`.
- *Revisit if:* the owner wants a denser compact mode, additional display widths, or
  a production-server-backed visual regression pass.

## D-096: Liquid Glass UI v4 integrated into the Night Broadcast console

**Status:** Accepted - **Post-1.0.0** (2026-12-26)

**Context.** The owner asked that KRIDA use the Liquid Glass UI component set documented
at `liquidglass.onemorethink.dev/docs` wherever it is useful: button, action-button,
tabs, tab-bar, badge, slide-to-confirm, card, slider, switch, checkbox, select,
button-group, dropdown-menu, popover, menu, search, input, dialog, accordion, toast,
date-reel and sweep. This supersedes D-095's "no glass" constraint, while keeping the
Night Broadcast identity, routes, API contracts, permissions, test-facing labels, dark /
light themes, 1440x900 and 390x844 layouts, WCAG AA and zero page overflow.

**Decision.**

- **Official v4 registry installed.** `liquid-glass.json` from the current official
  registry was added with the shadcn CLI, vendoring 42 files under
  `web/src/components/liquid-glass/` and adding `@ui-sdk/core` + `@ui-sdk/react`
  `0.1.0-beta.13`. Night Broadcast tokens, typography, page grounds and layout remain;
  the glass layer dresses individual controls and surfaces rather than replacing the
  identity.
- **All 22 requested controls wired into real workflows, not re-exported.**
  `GlassButton` (Sessions start, Inventory Register, Administration New operator /
  Create token); `GlassActionButton` + sweep (Login Sign in, Settings Save policy
  confirmation); `GlassButtonGroup` (Overview header actions); `GlassTabs` (Settings
  sections); `GlassTabBar` (Administration sections); `GlassBadge` (AppShell live
  channel, static single-label mode); `GlassCard` (Overview status board, Login panel);
  `RangeSlider` (Settings warning/grace minutes); `GlassSwitch` (Settings policy,
  RuleDialog enabled); `GlassCheckbox` (Inventory attention, Settings enabled-only,
  EndSession desk check); `GlassSelect` (StartSession booked length); `GlassSlideToConfirm`
  (EndSession ending gesture); `GlassDropdownMenu` (Overview Jump-to, Inventory Data);
  `GlassPopover` (VenueServerCard, Audit date filter); `GlassMenu` + `GlassDialog`
  (AlertDetail overflow and acknowledge/resolve reason dialogs); `GlassSearch` (desktop
  topbar quick search, keeping the mobile trigger and Ctrl/Cmd+K palette); `GlassInput`
  (Login email); `GlassAccordion` (Settings reference); `GlassToaster` (toast host behind
  the existing `toast.*` API); `GlassDateReel` (Audit from/to date wheels).
- **Integration fixes.** Liquid Glass's hoisted style element previously declared
  `@layer components` ahead of Tailwind's `base` once React moved it to the top of
  `<head>`, reversing the cascade (base `a { color: inherit }` beat component colors).
  Its single host rule now uses a dedicated `glass-host` layer in
  `glass-layer.tsx`, keeping Tailwind's `base < components < utilities` order intact.
  Quiet vendor ink (`text-neutral-500/400`, `text-current/50` in search/select) is overridden to
  KRIDA's theme-aware `--krida-muted`, slide labels use `--krida-text`, the live badge
  freezes to a single centred label, and the VenueServerCard trigger overrides the vendor
  button's utility sizing so the rail readout is not clipped.
- **QA harness and budgets.** `scripts/ui-qa.mjs` launches system Chrome with
  `--disable-webgl2`, using Liquid Glass's documented deterministic no-WebGL2 fallback
  after headless WebGL2 context loss caused intermittent hard-navigation hangs. Selectors,
  settle waits and flows were updated for the new controls (including desktop
  `GlassSearch`, glass dialogs, select options, date reels and slide-to-confirm); the
  suite now covers 26 flows. `scripts/check-bundle.mjs` budgets are **640 / 28 / 410 KiB**
  for JS / CSS / entry.

**Consequences.**

- *Positive:* all 22 requested Liquid Glass controls are used meaningfully inside the
  existing Night Broadcast console. Final verification: `pnpm typecheck`, `pnpm lint`,
  `pnpm test` (17 suites / 164 tests), `pnpm build`, `pnpm bundle:check` (564.6 KiB JS /
  24.9 KiB CSS / 363.3 KiB entry gzip); browser QA **0 axe violations** across 52 route
  states and 28 overlay states, 0 overflow failures, 0 console/page errors, **26/26
  flows passed**. 72 screenshots and `docs/ui-audit-report.json` refreshed.
- *Negative / not tested:* the glass layer raises the bundle from D-095's 255.3 / 15.5 /
  190.7 KiB to 564.6 / 24.9 / 363.3 KiB gzip and adds the `@ui-sdk/*` runtime. Browser
  evidence remains Chromium-only with WebGL2 disabled in QA; GPU-path visual/perf
  behaviour, Firefox/WebKit and manual screen-reader passes are not claimed as retested.
- *Neutral:* no backend, database, agent, deployment or API contract changed. The
  in-memory fixture and QA script remain dev-only. D-095 remains the accepted identity
  decision; D-096 layers glass controls onto it.
- *Revisit if:* the official registry ships an upgrade, the WebGL2 engine is needed in
  automated QA, bundle budgets tighten again, or a product surface would benefit from
  swapping one of the current glass hosts back to a solid Night Broadcast primitive.

## D-097: Blue Night Broadcast, ASCII Field backdrop, Geist typography and Liquid Glass everywhere

**Status:** Accepted - **Post-1.0.0** (2026-12-27)

**Context.** Following D-095/D-096 the owner asked for a final visual pass: replace the
floodlight-lime signature with electric blue (black and blue in dark mode, white and blue
in light mode); replace the sign-in CSS grid with the Opensource UI `ASCII Field` backdrop;
switch to a more professional typeface; move every button, switch, select, dropdown,
popover, menu and notification to the Liquid Glass UI material; use the Audit page's glass
date pills as the reference for all filter selections; and add the Liquid Glass tab-bar
lens animation when moving between sidebar/mobile sections. The working tree at the start
of this pass already held D-095/D-096 plus an unfinished token change, a dangling
`@fontsource/barlow-condensed` import and a vendored `AsciiFieldBackground` whose
`motion/react` dependency was missing, so the frontend did not typecheck, lint or build.

**Decision.**

- **Black & blue / white & blue palette.** Dark tokens move to obsidian `#03060d` grounds,
  `#0a101c` surfaces, `#111b2e` raised surfaces, `#60a5fa` accent/highlight and `#8ac2ff`
  focus; light tokens move to a pure `#ffffff` ground/surface, `#eef4fd` raised surface and
  `#1d5fd1` accent/highlight with white text on accent. `theme.tsx`, `theme-init.js`,
  `index.html`, `favicon.svg` and `theme.test.tsx` follow the new theme colours. Status
  colours remain reserved for state.
- **Geist typography.** `@fontsource-variable/geist` replaces IBM Plex Sans; unused
  `@fontsource-variable/inter` is removed, and the broken Barlow Condensed import is
  deleted. Display, title and stat roles now use Geist Variable 800/700 with tight
  tracking, and Geist Mono stays for telemetry and identifiers.
- **ASCII Field backdrop.** `AsciiFieldBackground` is vendored under
  `web/src/components/background/` with attribution to Opensource UI
  (`opensourceui.in/components/ascii-field-background`, Bidyut Kundu), backed by the
  `motion` package (`motion/react`). It renders behind the desktop sign-in stage (masked
  at the edge, `theme="auto"`, `accentColor="blue"`, quiet centre) and behind the
  full-screen boot loader. The `.login-grid` and `.opening-screen-grid` CSS grids are
  removed.
- **Every button is Liquid Glass.** `components/ui/button.tsx` and `link-button.tsx` are
  rebuilt on `GlassLayer` + `GlassSwap` with pill geometry, variant mapping (primary =
  tinted blue, secondary/outline = clear glass, ghost = light glass, danger/destructive =
  tinted critical, link = text), size mapping and frosted CSS fallbacks. Call sites keep
  their existing `Button`/`LinkButton` API (including refs and loading state), so every
  header action, dialog footer, table action, pagination control, floor quick action and
  empty-state action becomes glass without per-screen rewrites.
- **Every select is GlassSelect.** `ui/toolbar.tsx`'s `Select` now renders `GlassSelect`
  with a private empty-value sentinel (UI SDK treats `""` as unset), compact glass pill
  triggers and portalled glass lists. This covers Alerts severity/kind/PC, Inventory
  category/state, Events kind/PC, Sessions state, Fleet status, Health range, Create
  operator role, Asset category/PC, Assign/Start/Extend/End session pickers and the booked
  length. `GlassSelect` size `sm`/`md` triggers were restyled to match the Audit date
  pills. `ui/tabs.tsx` now wraps `GlassTabs`; `ui/switch.tsx` wraps the liquid `Switch`.
- **Every dropdown and menu is Liquid Glass.** The AppShell account menu, Inventory Data
  menu and row action menus and Sessions row action menus now use `GlassDropdownMenu`
  with glass pill triggers; `ui/menu.tsx` re-exports Glass primitives for compatibility.
  Alert detail continues to use `GlassMenu`; Venue server and Audit dates continue to use
  `GlassPopover`.
- **Tab-bar lens on navigation.** The desktop sidebar is a vertical `GlassLayer` track
  with `GlassLens` travelling between router links (links carry `data-glass-option`;
  `GlassLens` was extended to accept it) and a resting blue glass highlight; the mobile
  dock is a floating glass track with the same lens. `setGlassTempo("quick")` runs once at
  startup so selects, menus, dropdowns and popovers use 250 ms open / 200 ms close.
- **Popup usability over modal dialogs.** Radix Dialog sets `pointer-events: none` on
  `<body>` while open, which made portalled UI SDK select/menu lists unclickable. Glass
  popup contents now carry `pointer-events-auto` (class plus inline style) so selects and
  menus inside dialogs work with a pointer.
- **Inputs, focus and small polish.** Text inputs are rounded frosted pills and textareas
  18 px corners to sit beside the glass controls; `[data-glass-host]` focus outlines use
  KRIDA's theme-aware focus token instead of the vendor's fixed blue; the Venue server
  trigger is a rounded glassy card; the restored Liquid Glass `LICENSE` file stays with
  the vendored registry.
- **Tests and QA harness.** `AdministrationPage.test.tsx` picks the role through the
  combobox/option interaction instead of `selectOptions`; `ui-qa.mjs` gains a `pick()`
  helper for the glass selects (PC, category, PC assignment, role, extension) and keeps
  all 26 flows. `check-bundle.mjs` records the new measured build under the existing
  640 / 28 / 410 KiB ceilings.

**Consequences.**

- *Positive:* `pnpm typecheck`, `pnpm lint`, `pnpm test` (17 suites / 164 tests),
  `pnpm build` and `pnpm bundle:check` all pass. Measured gzip after D-097: **JS 562.7 KiB
  / 640, CSS 25.5 KiB / 28, entry 378.9 KiB / 410** (`motion` adds roughly 15 KiB to the
  entry with the D-095/096 redesign offsetting earlier growth). Browser QA against the
  production build and in-memory fixture: **0 axe violations** across 52 route states and
  28 overlay states, **0 overflow failures**, **0 console/page failures**, **26/26 flows
  passed**; 72 WebP screenshots and `docs/ui-audit-report.json` refreshed.
- *Negative / not tested:* the QA matrix runs Chromium with `--disable-webgl2` (the
  documented deterministic fallback). A separate software-WebGL2 spot check confirmed the
  sidebar lens, glass select/menu lists and account menu render and operate; SwiftShader
  was slow (animations taking seconds and logging GPU stall warnings), so real-GPU
  smoothness and frame rate are **not tested** here. Firefox/WebKit, Lighthouse and a
  manual NVDA/TalkBack pass remain untested. Opensource UI describes free use for personal
  and non-commercial projects with attribution; a commercial deployment should confirm
  that licence separately.
- *Neutral:* no API endpoint, Zod contract, mutation, permission gate, route, database
  migration, agent or server behaviour changed. The old `ui/dropdown-menu.tsx` and
  `ui/native-select.tsx` files remain in the tree but are no longer imported by any screen.
- *Revisit if:* real-hardware GPU testing shows the glass engine is too heavy for a venue
  desk PC (then reduce live glass surfaces or use `GlassSurfaceProvider` selectively), the
  ASCII Field licence needs a commercial arrangement, or a future redesign replaces the
  Night Broadcast identity.

## D-098: Aceternity-style collapsible sidebar and removal of the rail's horizontal scrollbar

**Status:** Accepted - **Post-1.0.0** (2026-12-27)

**Context.** After D-097 the owner reported a horizontal scrollbar along the bottom of
the desktop navigation rail and asked for the sidebar to follow
`https://ui.aceternity.com/components/sidebar`: a clean, collapsible full-height sidebar
whose icons remain visible at rest and whose labels slide in as it expands. The D-097
rail rendered the grouped links inside an inset glass track (`.shell-nav` with a
`GlassLayer` canvas); the rail's scroller allowed horizontal overflow, and the owner
wanted the boxed track and scroll gone.

**Decision.**

- **Aceternity Sidebar pattern adapted to KRIDA.** The desktop `aside` is now a clean
  full-height panel with no inset track. It rests at **72 px** showing the brand mark and
  centred icons (group headings become hairline dividers; the Venue server module becomes
  a round glass status button that opens the same `GlassPopover`). On pointer enter,
  keyboard focus, or on devices without hover, it expands to **256 px** over 280 ms
  (`cubic-bezier(0.2, 0.8, 0.2, 1)`), revealing the group labels, link labels with
  Aceternity's subtle `translate-x-1` hover nudge, and the full Venue server card.
  Pointer leave collapses it again unless focus is still inside; `prefers-reduced-motion`
  collapses the transition via the global rule. The source pattern is credited in code;
  the implementation is KRIDA's own so it keeps existing router links, permissions,
  accessible names and the mobile drawer.
- **Liquid Glass selection kept.** Active entries still carry the blue glass highlight
  and `GlassLens` still travels vertically between links (`surface="liquid"`, links carry
  `data-glass-option`), now without the surrounding `GlassLayer` track that caused the
  overflow. `GlassLens`'s element searcher was already extended for `data-glass-option`
  in D-097.
- **No horizontal scrollbar.** The rail scroller and drawer panel are `overflow-x:
  hidden`, the `aside` is `overflow: hidden`, and labels collapse with `max-width` +
  `opacity` instead of forcing width. The collapsed labels use `aria-label` + `title`
  with `aria-hidden` on the clipped text so link names stay exact for assistive tech.
- **Accessible collapsible brand.** The KRIDA lockup collapses to the brand mark with an
  sr-only "KRIDA — Overview" name; when expanded it keeps the lockup and sr-only "—
  Overview" suffix.
- **No extra `motion` component in the entry bundle.** The first attempt imported
  `motion` from `motion/react` in `AppShell`; that pushed the entry to 412.4 KiB and
  failed the 410 KiB ceiling. The sidebar width animation is therefore a CSS transition
  on an inline width, which keeps the same visible behaviour and brings the measured
  build back to **JS 563.2 KiB / CSS 25.6 KiB / entry 379.5 KiB** gzip within the existing
  640 / 28 / 410 KiB budgets.
- **Coverage.** `web/scripts/ui-qa.mjs` gains a sidebar flow (runs in both themes): it
  measures the resting rail (≤100 px), asserts `scrollWidth - clientWidth ≤ 1` on the rail
  scroller, hovers Alerts and waits for expansion (≥200 px), clicks through to `/alerts`,
  then moves the pointer away and confirms collapse. Documentation, `check-bundle.mjs`
  commentary and the 72 refreshed screenshots are updated; `docs/screenshots` now shows
  the resting icon rail while the flow captures the expanded state.

**Consequences.**

- *Positive:* `pnpm typecheck`, `pnpm lint`, `pnpm test` (17 suites / 164 tests),
  `pnpm build` and `pnpm bundle:check` pass. Browser QA: **0 axe violations** across 52
  route states and 28 overlay states, **0 overflow failures**, **0 console/page
  failures**, **28/28 flows passed**; 72 screenshots and `docs/ui-audit-report.json`
  refreshed. The sidebar reports zero horizontal overflow in both themes and the
  DesktopSidebar landmark is named "Sidebar".
- *Negative / not tested:* real-GPU WebGL2 smoothness, Firefox/WebKit, Lighthouse,
  manual NVDA/TalkBack and physical touch devices remain **Not tested** as in D-097;
  hover-expand behaviour on a large touch-only display is inferred from the `(hover:
  hover)` media query path, not exercised on hardware. The ASCII Field licence open item
  from D-097 is unchanged.
- *Neutral:* no API, schema, permission, route, server, database or agent contract
  changed. The mobile drawer reuses the same `SidebarPanel` in expanded mode; the mobile
  dock is unchanged.
- *Revisit if:* the owner wants the rail pinned open by default, a dedicated collapse/pin
  toggle, or labels visible without hover on desktop.
