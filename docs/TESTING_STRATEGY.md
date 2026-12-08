# KRIDA — Testing Strategy

| Field | Value |
| --- | --- |
| Status | Established at Stage 00; extended by each stage |
| Related | [PROJECT_ROADMAP.md](PROJECT_ROADMAP.md), [SECURITY.md](SECURITY.md), [DEVELOPMENT.md](DEVELOPMENT.md) |

---

## 1. Principle

A test exists to change a decision. If a test cannot fail in a way that would matter, it is ceremony. KRIDA therefore tests at the level where a failure is both likely and consequential, and it prefers tests that exercise real system behaviour — a real database, a real Windows API, a real socket — over tests that prove only that a mock agrees with itself.

Three rules follow:

1. **No fabricated results.** A metric is reported only if it was measured on the hardware and under the conditions stated. A test that could not run is reported as not tested, never as passing.
2. **Hardware claims require hardware.** Windows device detection cannot be verified on Linux or by a mock. The mock proves the pipeline; only the machine proves the driver-facing behaviour.
3. **Security tests are tests.** They are automated wherever possible and run in CI, so that a control cannot silently regress.

---

## 2. Test levels

| Level | Scope | Runs | Speed |
| --- | --- | --- | --- |
| **Unit** | Pure functions: identity keys, classification, validation, serialisation, state transitions | `cargo test`, always | ms |
| **Contract** | Wire DTO compatibility in both directions, unknown-field tolerance, error shapes | `cargo test` | ms |
| **Integration** | Server against a real PostgreSQL; agent platform adapter against real Win32 APIs | `cargo test`, CI service container | s |
| **System** | Real agent binary + real server + seeded devices, driven by the mock source | Local/manual + CI on Windows | min |
| **Hardware-in-the-loop** | Physical peripherals plugged and unplugged on a real Windows machine | Manual, recorded | min |
| **Security** | Authorisation matrix, injection, replay, resource limits | CI + manual | s–min |
| **Performance** | Throughput, latency, resource usage at 10/30/50/100 agents | Manual, recorded | min–h |
| **Soak** | Multi-hour stability with sustained load | Manual, recorded | h |

---

## 3. Windows device testing protocol

Because this is the product's core and the easiest part to fake, the procedure is fixed and its output is recorded verbatim in `docs/PROJECT_STATUS.md`.

### 3.1 Hardware matrix

| Item | Recorded as |
| --- | --- |
| USB wired mouse | brand, VID, PID, serial availability |
| USB keyboard | brand, VID, PID |
| USB headset | brand, VID, PID |
| USB controller | brand, VID, PID |
| USB webcam | brand, VID, PID |
| Wireless mouse receiver (2.4 GHz) | brand, VID, PID, child collections |
| Powered USB hub | ports in use |
| Unpowered USB hub | ports in use |
| Bluetooth mouse/keyboard | pairing state |
| Plain USB storage stick | used to test unknown-device detection |

### 3.2 Procedure

For each device:

1. Start the agent in console mode with debug logging on a non-production PC.
2. Plug the device. Record the observed event, identity key, evidence tier and category.
3. Unplug the device. Record the observed event and its classification.
4. Re-plug into a **different** port. Record whether the identity key is stable, and if not, at which evidence tier it changed.
5. Repeat the unplug/re-plug inside the verification window and confirm no alert is raised.
6. Repeat outside the window and confirm the correct alert is raised.
7. For hubs: unplug the hub and confirm one hub-level signal rather than one signal per child.
8. For receivers: confirm the receiver is classified as a receiver and that no phantom mouse or keyboard is created.

### 3.3 Evidence

Each run produces: agent log excerpt, the JSON of the emitted events, the resulting inventory state, and a screenshot of the dashboard state where applicable. Evidence is attached to the stage report; a summary table goes into `PROJECT_STATUS.md`.

---

## 4. Security testing

### 4.1 Authorisation matrix

Every route × every role × authenticated/unauthenticated. Expected outcome is encoded in the test, not eyeballed. A new route without a matrix entry fails the build.

| Class | Cases |
| --- | --- |
| Unauthenticated | 401 for every protected route |
| Wrong role | 403 for every route the role lacks |
| Cross-scope | Agent A cannot write PC B data; viewer cannot mutate |
| Session | Expired, revoked, fixed, replayed, missing cookie |
| CSRF | Mutation without the required header/origin is rejected |

### 4.2 Input and injection

| Surface | Payloads |
| --- | --- |
| Text fields | Null bytes, control characters, RTL overrides, 10k-character strings, Unicode confusables |
| Identifiers | Non-UUID, wrong UUID version, GUID with braces, SQL fragments |
| Filters | `' OR 1=1--`, `%`, `_`, array/object where a scalar is expected |
| JSON bodies | Wrong types, missing required fields, extra fields, deeply nested, oversized |
| Device evidence | Truncated strings, invalid VID/PID, impossible instance ID formats |

### 4.3 Resource exhaustion

- Oversized bodies rejected at the middleware, before parsing.
- Slow-loris protection via request timeouts.
- Rate limit thresholds verified to trigger with a stable error code.
- Bounded queues verified to shed load rather than grow without limit.

### 4.4 Cryptographic and transport

- TLS version floor enforced (TLS 1.2 with AEAD minimum, 1.3 preferred).
- Certificate from an untrusted CA rejected; hostname mismatch rejected.
- Agent pinning verified by presenting a foreign leaf certificate.
- Password hash parameters asserted (Argon2id, per-user salt).
- No plaintext secret written to disk, logs or error output.

---

## 5. Performance methodology

### 5.1 Rule

A performance figure is reported together with the hardware, the build profile, the load shape and the tool that produced it. A number without those is not reported.

### 5.2 Required context for any reported metric

```text
date / commit:
hardware:      CPU model, cores, RAM, storage type
os:            build number
build:         debug | release, opt-level, lto setting
load:          N agents, heartbeat interval, event rate, duration
measurement:   tool name and version, sampling interval
result:        value and unit, distribution (p50/p95/max) where relevant
```

### 5.3 Metrics and method

| Metric | Method |
| --- | --- |
| Agent idle CPU | `Get-Counter '\Process(krida-agent)\% Processor Time'` sampled every 5 s over ≥ 30 min with no device changes; report mean and max |
| Agent memory | Working set and private bytes via `Get-Process`, sampled over the same window |
| Server CPU/RAM | Same, under a stated agent count |
| Event latency | Timestamp at Win32 callback and at dashboard delivery, both from the same clock source, over ≥ 100 events |
| Ingestion throughput | Synthetic batches at increasing concurrency until the designed limit; report sustained rate and p95 latency |
| Reconnect time | Time from server availability to first successfully accepted heartbeat |
| Cold start | Service start to first heartbeat attempt, measured from the service control event |
| Database growth | Row counts and on-disk size per day at stated event rate |

### 5.4 Load model

Load is generated by real agent binaries running against the mock device source, not by a bespoke traffic generator — this exercises serialisation, the outbox and the real client stack rather than an idealised request loop. Distinct scenarios: steady state (100 agents, 15 s heartbeat), event burst (all devices removed simultaneously), reconnect storm (all agents reconnect at once), and mixed workload.

---

## 6. CI gates

| Gate | Command | Required |
| --- | --- | --- |
| Format | `cargo fmt --all -- --check` | yes |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` | yes |
| Test | `cargo test --workspace` | yes |
| Build | `cargo build --workspace --release` | yes |
| Advisories | `cargo audit` | yes |
| Dependency policy | `cargo deny check` | yes |
| Frontend typecheck | `pnpm typecheck` | from S07 |
| Frontend lint | `pnpm lint` | from S07 |
| Frontend build | `pnpm build` | from S07 |
| Integration DB | `cargo test` with a PostgreSQL service container | from S04 |

Windows and Linux runners both execute the portable crates. The full workspace runs on Windows, because that is the product target and a Linux-only signal is not evidence about Windows.

---

## 7. Test data

- Fixtures live under `crates/*/tests/fixtures` and are reviewed like source.
- Device fixtures are anonymised captures of real enumeration output.
- No real credential, serial number belonging to a third party, or personal data is committed.
- The seeded 100-PC dataset used for UI and load verification is generated deterministically from a fixed seed so that screenshots are reproducible.

---

## 8. Flakiness policy

A flaky test is a defect in the test or in the product. It is either fixed or deleted with a recorded reason. Retries are not used to make a suite green, and a test is never weakened to accommodate a bug.

Timing-sensitive tests use explicit synchronisation, not sleeps.

---

## 9. Reporting

Per stage, results are reported with an explicit status for every item:

| Status | Meaning |
| --- | --- |
| Passed | Executed and met the stated acceptance criterion |
| Failed | Executed and did not meet it |
| Blocked | Could not be executed because of a dependency outside our control |
| Not tested | Not attempted |
| Partially implemented | Implemented but does not yet cover the full requirement |

Summary tables go into `docs/PROJECT_STATUS.md`; the detailed stage report is produced in the conversation and summarised in the repository.
