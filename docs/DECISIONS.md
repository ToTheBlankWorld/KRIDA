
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
- The extractor resolves the credential with `find_pc_id_by_credential`, which performs no writes.
  Liveness is written by the handler, after validation, once per accepted request.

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
