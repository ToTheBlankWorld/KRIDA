# KRIDA Performance and Reliability Measurements

This document holds the Stage 12 measurements: the load model, the load levels, the recovery drills and the
soak. It is written to the rule in [TESTING_STRATEGY.md §5.1](TESTING_STRATEGY.md): every figure carries its
hardware, build profile, load shape and measurement tool, and anything that was not run is marked **Not
tested** rather than implied.

## 1. Environment and build

| Item | Value |
| --- | --- |
| Date | 2026-12-15 |
| Hardware | Intel Xeon E-2146G, 6 cores / 12 logical threads @ 3.50 GHz; 34 180 947 968 bytes RAM (31.8 GiB); system disk CT1000P3PSSD8 (SSD, RAID bus) holding the working tree and database |
| OS | Windows 11 Pro, build 10.0.26300 |
| Server build | `cargo build --release -p krida-server --bin krida-server` — release profile (`opt-level = 3`, thin LTO, 1 codegen unit) |
| Agent build | `cargo build --release -p krida-agent --bin krida-agent` — same profile |
| TLS | Venue PKI generated with `krida-server init` (`127.0.0.1`, `localhost`), server listening on `127.0.0.1:18443` with `KRIDA_TLS_CERT`/`KRIDA_TLS_KEY`; agents pin `venue-ca.pem` |
| Database | PostgreSQL 16-alpine in Docker (`krida-postgres-dev`) on `127.0.0.1:5432`, database `krida_stage12` |
| Topology | Server, database and all simulated agents on one host over loopback. No switch, no venue LAN, no separate client host. |
| Measurement | PowerShell 5.1 `Get-Process` sampled every 1 s during the run; CPU is `TotalProcessorTime` delta divided by wall-clock elapsed; working set and private bytes are `Get-Process` values. The simulator writes its own JSON summary. |

The single-host loopback topology is the main caveat for every number below. It measures the product's own
CPU, memory, TLS and database cost under real agent code, not a two-host venue network. The server and the
simulator also compete for the same six cores; per-process CPU is still read from each process, so the
figure is that process's own consumption, not a system-wide total.

## 2. Load model

The load generator is the shipping agent binary (D-055):

```text
krida-agent.exe simulate --agents N --server https://127.0.0.1:18443
    --ca <venue-ca.pem> --tokens-file <one single-use token per line>
    --data-root <absolute directory> --local-address-base 127.0.0.1
    --duration-secs 30 --tick-ms 250 --toggle-ms 1000 --summary-file <summary.json>
```

Each simulated PC runs one `Runtime<MockDeviceSource>` on its own OS thread with its own data directory,
configuration, DPAPI-sealed credential, single-use enrolment token, machine name (`SIM-NNN`) and mock
device set (four devices per PC: mouse, keyboard, headset, controller). `--local-address-base 127.0.0.1`
binds agent `i` to `127.0.0.1 + i`, so the server sees one source address per simulated PC and the Stage 11
per-address agent limiter applies once per PC, as it would behind a venue LAN. A base outside loopback or
one whose last octet would overflow is refused before any socket is opened.

`--toggle-ms 1000` unplugs and replugs one device per agent per second, generating device events along the
normal monitor → outbox → batch path. `--toggle-ms 0` leaves devices alone and exercises heartbeats alone.
The simulator stops cleanly at the duration; `Runtime::shutdown` queues an `AgentStopped` event without a
further network call, so every agent legitimately ends the run with `outbox_depth = 1`. Event accounting
therefore reconciles as `enqueued = events_delivered + outbox_depth` in every load run below.

Scripts used for the runs live in `scripts/perf/`:

| Script | Job |
| --- | --- |
| `provision-tokens.ps1` | Logs in as the owner (credentials from `KRIDA_OWNER_EMAIL`/`KRIDA_OWNER_PASSWORD`), requests one single-use enrolment token per simulated PC, writes one per line. |
| `run-load.ps1` | Starts one load level, samples server and simulator CPU/RAM once per second, writes a result JSON and optional per-second CSV. |
| `recovery-drill.ps1` | Starts the server, runs simulated agents, performs the outage (`server` kill or `database` Docker stop), restores the dependency and checks the database row delta for loss. |

## 3. Load levels

All four mixed-workload levels ran for 30 s with `--toggle-ms 1000` and fresh single-use tokens. Every run
exited 0 with `failures = 0`, `duplicates = 0`, `dropped = 0`, and reconciled
`events_delivered + outbox_depth = enqueued`.

| Agents | Elapsed | Requests/s | Events/s | Delivered | Outbox at stop | Server CPU (% of one core) | Server CPU (% of 12 logical) | Server peak WS | Server peak private | Simulator CPU (% of one core) | Simulator peak WS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 10 | 30.51 s | 10.5 | 11.1 | 339 | 10 | 4.0 % | 0.3 % | 15.9 MiB | 5.5 MiB | 4.4 % | 35.6 MiB |
| 30 | 30.54 s | 31.5 | 33.4 | 1 020 | 30 | 7.6 % | 0.6 % | 17.7 MiB | 7.7 MiB | 14.0 % | 68.9 MiB |
| 50 | 30.46 s | 52.4 | 55.7 | 1 695 | 50 | 12.7 % | 1.1 % | 18.8 MiB | 8.8 MiB | 14.3 % | 98.4 MiB |
| 100 | 31.52 s | 100.7 | 107.0 | 3 373 | 100 | 27.7 % | 2.3 % | 21.6 MiB | 12.2 MiB | 29.8 % | 177.3 MiB |

`Requests/s` counts enrolment + event batches + heartbeats over the run (`(batches + heartbeats + agents) /
elapsed`); it is a rate, not a latency. Server thread count stayed between 14 and 17; the simulator process
grew from 26 threads (10 agents) to 206 threads (100 agents), roughly two threads per simulated agent
(worker + HTTP client).

A fifth run, `--agents 100 --toggle-ms 0 --duration-secs 45`, measured the heartbeat path alone with the
same release server and fresh tokens:

| Agents | Elapsed | Requests/s | Heartbeats accepted | Batches | Events delivered | Failures | Server CPU (% of one core) | Server peak WS | Server peak private | Simulator CPU (% of one core) | Simulator peak WS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 100 | 45.8 s | 8.7 | 200 | 100 | 500 | 0 | 5.7 % | 21.7 MiB | 12.0 MiB | 17.1 % | 174.1 MiB |

The 45-second window contains 100 enrolments and 100 initial event batches as well as the heartbeats; the
server returns its configured 15 s heartbeat interval and the first heartbeat is scheduled 15 s after
enrolment, so two heartbeats per agent fell inside the window. The server's own heartbeat cost is still
covered by the mixed run's `heartbeats = 100` and by the Stage 04 HTTP-only figure of 388 heartbeats/s.

### 3.1 What the load levels say

- **Server memory stays small.** Peak server working set rose from 15.9 MiB at 10 agents to 21.6 MiB at
  100 agents, against the 300 MiB budget. Private bytes were 12.2 MiB at the top level. The server holds no
  per-agent connection pool (the agent uses one request per poll, HTTP keep-alive is per call), so memory
  growth tracks sqlx pool and request buffers rather than fleet size.
- **Server CPU at 100 agents is well inside the sustained budget.** The mixed 100-agent run drove ~107
  events/s and ~100 requests/s for 31.5 s at 27.7 % of one core (2.3 % of the 12 logical CPUs). The
  heartbeat-only 100-agent run, including the enrolment burst, cost 5.7 % of one core. The target is
  < 10 % of one core at 100 agents idle; that run is above 10 % only if one counts the enrolment burst as
  idle, and the mixed run shows the headroom at a much higher event rate.
- **The simulator is the heavier process by 100 agents** (177 MiB WS and 29.8 % of one core for 100 agents
  vs. 21.6 MiB / 27.7 % for the server). That is the cost of 100 real runtimes in one process on the test
  host, not a server cost; a production venue runs one agent per PC, measured separately below.
- **No limits were hit.** Zero failures, zero duplicates, zero dropped events at every level. Each
  per-address agent request count was far below the Stage 11 300 req/min budget; the limiter did not
  interfere with the model.

## 4. Recovery drills

All drills used the real release server, real release agent binary in `simulate` mode, TLS with the venue
CA, and database row counts read before and after through `psql` in the Docker container. "Unexplained loss"
is `enqueued - outbox_depth - db_events_delta`; the expected value is 0 because the 20 agents' `AgentStopped`
events remain in their outboxes by design.

| Drill | Agents | Outage | Simulator exit | Enqueued | Delivered | Duplicates | Dropped | Failures | Outbox at stop | DB event delta | Unexplained loss | Result |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Lost acknowledgement (unit) | 1 | none — lost HTTP response after commit | — | 2 | 2 | 2 | 0 | 1 | 0 | — | — | **Passed** — replay deduplicated, outbox emptied |
| Server process killed and restarted | 20 | 8.3 s actual | 0 | 1 202 | 1 182 | 0 | 0 | 42 | 20 | 1 182 | 0 | **Passed** |
| PostgreSQL container stopped and restarted | 20 | 10.3 s actual | 0 | 1 202 | 1 182 | 0 | 0 | 59 | 20 | 1 182 | 0 | **Passed** |

- **Server kill.** `Stop-Process -Force` ended the server mid-run with no graceful drain; the script waited
  8 s, started a new server process on the same database, and let the 20 simulated agents finish their
  55 s run. The 42 failed calls were retried with the agent's backoff; the 1 182 events generated before
  shutdown were all present in `device_events`, and the 20 events left in the outboxes were exactly the
  per-agent `AgentStopped` records.
- **Database restart.** `docker stop krida-postgres-dev` took the database away for 10.3 s including
  restart and health; during that time `sqlx` acquisition failed on the server (59 failed agent calls). Once
  the container was healthy again the same server process resumed accepting batches; all 1 182 events
  reached `device_events`, still with zero duplicates and zero unexplained loss. No event was lost during
  the database outage because the agents' outboxes held them until a batch was acknowledged.
- **Lost acknowledgement.** The unit test in `crates/krida-agent/src/link.rs` makes the mock server commit a
  two-event batch and then fail the response; the outbox retains both events, the next poll replays them,
  the mock reports both as duplicates, and the batch is settled. This is the idempotency claim the Stage 05
  design rests on, exercised without a socket race.

Not covered by these release-fleet drills: a dropped TCP connection while the server remains healthy (the
server-kill drill closes connections because the process dies), a database failure during a specific
maintenance sweep, and a WebSocket ticket redemption interrupted by a client reconnect. The dropped-TCP
and ticket-reconnect protocol boundaries are now covered by integration tests (D-075,
`TESTING_STRATEGY.md` §6.8): a real agent transport retries a request whose connection is closed before
any response, a live socket whose TCP stream is dropped releases its permit and reconnects on a fresh
ticket, and concurrent redemptions of one ticket admit exactly one socket. A release-binary, multi-agent
dropped-TCP drill with database row deltas remains **Not tested** in `PROJECT_STATUS.md`.

## 5. Soak

### 5.1 Mixed workload soak

30 simulated agents, 600 s requested (`--duration-secs 600`, `--toggle-ms 2000`, `--tick-ms 250`), fresh
single-use tokens, release server and release agent on the same host. Per-second CSV samples were recorded
(592 one-second rows).

| Metric | Result |
| --- | --- |
| Window | 601.03 s (10 min) |
| Requests/s | 17.0 (9 027 batches + 1 170 heartbeats + 30 enrolments) |
| Events/s | 15.2 |
| Enqueued / delivered / outbox at stop | 9 176 / 9 146 / 30 (reconciles exactly) |
| Batches / heartbeats | 9 027 / 1 170 |
| Failures / duplicates / dropped | 0 / 0 / 0 |
| Server CPU | 6.7 % of one core (40.0 CPU-seconds over 601 s), 0.6 % of 12 logical CPUs |
| Server memory | working set min 16.4, mean 18.0, last 18.3, peak 18.7 MiB; private 6.3–8.7 MiB |
| Server threads | 14–17 |
| Simulator CPU | 3.4 % of one core, 0.3 % of the machine |
| Simulator memory | working set 68.6–69.6 MiB; private 68.0–68.5 MiB |

Database check after the run: `device_events` went from 9 291 to 18 437 rows (+9 146, exactly the
`events_delivered` total) and `pcs` from 330 to 360 (+30). The memory trace was flat within 2.3 MiB over the
window (peak minus minimum working set, which includes the first-minute warm-up); there is no upward slope
visible in the 592 samples, and the simulator's private bytes stayed within 0.5 MiB. This is a **10-minute
bounded soak**, not an hour-long one; the one-hour window remains open.

### 5.2 Idle agent window

One idle agent was started in console mode on 2026-12-15 at 20:26:10 local against a fresh data
directory, no server configured (link disabled, no network traffic), and the host's real device set
(`source="windows-setupapi"`, 4 devices) with no device changes. It ran for **808.5 s (13.5 min)** and was
sampled from `Get-Process`; the final reading was taken at 20:39:39 before the process was stopped.

| Metric | Result |
| --- | --- |
| Window | 808.5 s (13.5 min) |
| Total processor time | 4.203 CPU-seconds |
| Mean CPU | **0.52 % of one core** (0.043 % of 12 logical CPUs) |
| Working set at end (max) | **19.23 MiB** (started at 12.96 MiB) |
| Private bytes at end | 8.13 MiB |
| Threads at end | 1 |

The 0.52 % figure is slightly above the 0.5 % budget and is **not** the required one-hour average; it is a
13.5-minute window. The process wakes four times per second (`TICK_INTERVAL = 250 ms`) and each tick runs
the device enumeration path. The one-hour window therefore remains open and is recorded as a deviation in
§6.1. The agent working set (19.23 MiB) is well inside the 40 MiB budget.

## 6. Budgets against ARCHITECTURE §10

| Dimension | Budget | Stage 12 result | Status |
| --- | --- | --- | --- |
| Fleet size | 100 PCs per server without configuration changes | 100 simulated PCs ran 31.5 s with zero failures and 21.6 MiB server WS; each simulated PC is one real runtime on loopback | **Passed for simulated loopback; real 100-PC LAN Not tested** |
| Heartbeat load | 100 × every 15 s ≈ 7 req/s sustained | Mixed 100-agent run sustained 100.7 req/s; heartbeat-only 100-agent run accepted 200 heartbeats in 45.8 s (window includes enrolment) | **Passed** |
| Event ingestion | 100 bursts/s peak | 100 agents toggling one device per second sustained 107.0 events/s for 31.5 s, 3 373 events, zero failures (Stage 04 HTTP-only peak 2 347 events/s) | **Passed** |
| Alert latency | p95 < 2 s observation → dashboard | Stage 06 p95 42 ms ingestion → row; Stage 07 p95 56 ms ingestion → socket frame; React refetch not re-measured under Stage 12 load | **Passed server-side; dashboard under load Not tested** |
| Dashboard list read | p95 < 250 ms at 100 PCs | Stage 08 debug-build fixture: `/pcs` median 31 ms, `/inventory` 42 ms, `/alerts` 23 ms, `/overview` 5 ms; not re-run against the Stage 12 load fixture | **Previously measured; not re-run** |
| Agent idle CPU | < 0.5 % of one core, averaged over 1 h | **0.52 %** of one core over 808.5 s (13.5 min), idle console agent, 4 devices, no server configured | **Failed** — over budget in the 13.5-min window; one-hour run not performed |
| Agent RAM | < 40 MiB working set | 19.23 MiB WS (8.13 MiB private) at the end of the 808.5 s idle window; 18.6 MiB after 3.5 min in Stage 03 | **Passed** |
| Server RAM | < 300 MiB steady state at 100 agents | 21.6 MiB peak WS (12.2 MiB private) at 100 agents, mixed load | **Passed** |
| Server CPU | < 10 % of one core at 100 agents idle | 5.7 % of one core over the 45 s heartbeat-only run including enrolment burst; 27.7 % of one core at 107 events/s mixed | **Passed** |
| Cold service start | < 2 s to first heartbeat attempt | Unchanged from Stage 03/05: SCM RUNNING ~0.8 s, first enrolment 402–422 ms after start; service-start-to-first-heartbeat not measured | **Partially measured** |

### 6.1 Deviations and remediation

1. **The one-hour idle CPU window was not completed in this stage.** The Stage 12 idle window ran
   808.5 s (13.5 min) and measured 0.52 % of one core, 0.02 points above the 0.5 % budget; the previous
   95 s window recorded 0.54 % of one core. Both shorter windows sit just above the target, so the
   13.5-minute result is reported as **Failed** against the 0.5 % budget, and the required one-hour window is
   **Not tested**. The budget remains
   open until a full hour is sampled with no device changes, and the tick/enumeration cost should be
   reviewed if the hour confirms the figure.
   *Remediation:* run `scripts/perf/measure-idle.ps1` for 3 600 s on the reference machine and replace the
   row with the measured mean and max; if still above 0.5 %, reduce idle wakeups (larger `TICK_INTERVAL`
   where presence timing allows, or event-driven device change notifications instead of polling SetupAPI
   four times a second).
2. **Event-batch latency distribution (resolved post-1.0.0, §11, D-083).** The Stage 12 load runs proved
   batches complete without failure under 100-agent load, and the lost-acknowledgement test proved replay
   idempotency, but no per-batch p50/p95 was collected under load; the transport logged `elapsed_ms` per
   call at `debug` level. Post-1.0.0 the agent link records a bounded histogram of accepted batch round
   trips and the simulator/load result report merged percentiles. Release-build TLS loopback runs at
   10 / 50 / 100 agents (30 s) measured p50 19.2 / 13.3 / 14.3 ms and p95 48.6 / 39.9 / 63.5 ms with zero
   failures; a 60 s 100-agent confirmation measured p50 11.5 ms, p95 32.3 ms, p99 151.6 ms and max
   207.5 ms. The 100-agent 30 s p99/max varied between repeats (548.9–696.3 ms / 644.2–886.9 ms) and
   remains loopback-only and sensitive to transient host/startup contention (§11).
3. **All load is single-host loopback.** A 100-agent or five-PC LAN run remains open after Stage 14; the
   loopback figures are a floor for server cost, not a network claim. Stage 14 executed the acceptance
   scenario over loopback TLS only (`END_TO_END_ACCEPTANCE.md` §3).
4. **The outbox high-water mark is documented but not compacted.** At the default 50 000-event cap and the
   measured 765 bytes/event, an outbox file can hold ~38 MiB after reaching the cap even if it drains;
   `redb` does not return freed space. That is the documented budget for this stage; compaction or a
   recreate-on-empty policy is left as a follow-up.

## 7. Not tested

- A real 100-PC venue LAN or Wi-Fi; every load and recovery run used loopback.
- A release-binary, multi-agent dropped-TCP drill with database row deltas; the agent transport retry,
  server dropped-socket permit release/fresh-ticket reconnect and concurrent ticket redemption are
  covered at the protocol boundary by integration tests (`TESTING_STRATEGY.md` §6.8).
- Database failure during a maintenance sweep; only a database stop/start during active ingestion ran.
- 1 024 simultaneous WebSocket tickets or 64 concurrent dashboard sockets together with simulated-agent
  load; the caps alone are correctness-tested (`TESTING_STRATEGY.md` §6.7).
- Dashboard list latency and alert delivery under concurrent Stage 12 load; earlier single-client debug
  measurements remain the only figures.
- Physical hardware device unplug/replug (unchanged; mock source only).
- A full one-hour soak; see §6.1.

## 8. Stage 14 end-to-end acceptance timings

The Stage 14 acceptance run (2026-12-15, release server, five separate agent runtimes with scripted
peripherals, PostgreSQL 16 in Docker, Edge 159 over loopback TLS; `END_TO_END_ACCEPTANCE.md` §4.1) recorded
latencies for each scenario transition. These are demonstration timings, not a capacity measurement; the
Stage 12 figures above remain the load reference.

| Measurement | Result | Notes |
| --- | --- | --- |
| Unplug request → server event observed via API | 674 ms | Includes 150 ms harness presence settle and API polling |
| Event `occurred_at` → `received_at` | 22 ms | `17:12:04.610471+00` → `17:12:04.632679+00` |
| Event occurrence → `peripheral_removed` alert created | 33,047 ms | Built-in 20 s verification window plus the 15 s maintenance-sweep alignment; rule defaults unchanged |
| Alert created → row visible in the open dashboard | 62 ms | WebSocket `alert.created` frame at +26 ms, row at +62 ms; no reload |
| Reconnect request → device present and alert auto-resolved | 537 ms | Includes 150 ms presence settle |
| Agent stop → offline detected and `pc_offline` alert created | 12,237 ms | 10 s offline threshold (`KRIDA_OFFLINE_AFTER_SECS=10`) plus sweep alignment |
| Server restart ready → agents reconnected / PC-01 heartbeat advanced | 220 ms | Restart on the same database and PKI |
| Server restart ready → dashboard live WebSocket re-established | ~1.4 s | Fresh ticketed connection, `Live` badge restored |
| Server restart ready → three agent outboxes drained | 2,560 ms | 6 queued events, stored exactly once (0 duplicate IDs), 0 events reached DB while down |

Not verified by Stage 14: the one-hour idle CPU window (Stage 12's 808.5 s result at 0.52 % of one core
remains the only idle measurement) and real-LAN transport (all runs loopback). Both remain in §6.1 and §7.

## 9. Stage 15 release packaging and documentation review

Stage 15 changes no Rust or web runtime code; it bumps the version to 1.0.0, adds release packaging and
verification scripts and adds documentation. There is therefore no product performance path to re-measure
and no capacity claim is made from this stage.

| Item | Method | Result |
| --- | --- | --- |
| Runtime regression | Full workspace tests, release build and web gates re-run on the final tree (`PROJECT_STATUS.md` §17.1) | **Passed** - no runtime code changed; test counts unchanged at 393 passed / 3 ignored |
| Release packaging throughput | `build-release.ps1` and `verify-release.ps1` were exercised for correctness and determinism; wall-clock timings were not recorded and are not a product performance budget | **Not measured** - not performance-relevant (one-off operator step; no runtime path) |
| Documentation review deployment | Fresh release bundle over loopback TLS with scratch PostgreSQL; functional checks only, no latency or load measurement | **Not applicable** - no runtime code or configuration default changed; Stage 12/14 figures remain the reference |

The known performance gaps from Stages 12 and 14 (one-hour idle CPU window, real-LAN transport, per-batch
latency distribution, multi-hour soak, dashboard/live-channel load) remained open after Stage 15 and were
carried as post-1.0.0 items in `PROJECT_STATUS.md` §19. They were limitations of the v1.0.0 release, not
resolved or reclassified by packaging work. Post-1.0.0 §39 (D-083, §11) later closed the per-batch latency
distribution item on the release TLS loopback path; the other gaps remain open.

## 10. Post-1.0.0 ingestion batch round trips (§38)

**What changed.** `POST /api/v1/agent/events` previously ran `mark_seen` once and then, for every event
in the batch, an `upsert_device`, a `set_device_presence` and an `insert_event` round trip (plus the
alert path for stored events). A 200-event batch therefore issued hundreds of sequential statements,
and a database failure part-way through left a committed prefix. D-082 replaces the handler loop with
`store::ingest_event_batch`: one transaction, one liveness update, one set-based device upsert per
distinct stable key, one set-based event insert and post-commit alerts for stored events in request
order. The wire contract (`accepted`, `duplicates`, `rejected`) is unchanged.

**Context.** 2026-12-17, Windows 11 x64 (10.0.26300), Intel Xeon E-2146G (6 cores / 12 threads), 31.8 GiB
RAM, `rustc 1.100.1`, **debug test profile** (unoptimised — a floor, not a capacity claim), PostgreSQL
16-alpine in Docker on `127.0.0.1:5432` on the same host. The server router was invoked in-process with
`tower::ServiceExt::oneshot`, so the timing excludes TLS, a TCP loopback socket and JSON transfer over a
network; it includes real login/enrolment sessions, agent authentication, request extraction, the full
handler and SQL against the real connection pool.

**Method.** `crates/krida-server/tests/ingest_measurement.rs` (ignored test, run explicitly) creates a
fresh migrated scratch schema per scenario, enrols one PC and sends five 200-event batches through the
real router. Each scenario changes only the event mix: `disconnect-burst` sends 200 `device_disconnected`
events for one keyboard (every stored event takes the alertable path after commit), `toggle-burst`
alternates connect/disconnect for one keyboard, and `storage-connect-burst` sends 200
`device_connected` events for one storage device (the alert path returns early because storage is not
alertable). The median and maximum of the five wall-clock batch latencies are reported. The baseline was
measured with the same harness and method against the previous sequential handler before the change;
the post column is the final tree. Command:
`KRIDA_TEST_DATABASE_URL=... cargo test -p krida-server --features integration --test ingest_measurement -- --ignored --nocapture`.

| Scenario (5 × 200-event batches) | Baseline median | Post median | Post max | Post median ms/event | Reduction |
| --- | --- | --- | --- | --- | --- |
| `disconnect-burst` | 3 020 ms (15.10 ms/event) | **313 ms** | 330 ms | **1.57** | 9.6× |
| `toggle-burst` | 3 112 ms (15.56 ms/event) | **445 ms** | 466 ms | **2.23** | 7.0× |
| `storage-connect-burst` | 2 648 ms (13.24 ms/event) | **50 ms** | 73 ms | **0.25** | 53.0× |

**Interpretation.** Removing the per-event round trips cuts the storage-connect burst by ~53× and
confirms the old cost was the write loop rather than the alert path. The two keyboard bursts improve by
~7–10× but still measure 1.57–2.23 ms/event because `alerts::on_event` runs after commit for every
stored event (each alertable event performs count/rule/cooldown reads, and some raise audit writes);
alert-path batching is not part of this scope. The five storage samples spanned a 50 ms median to
73 ms maximum, so the figures are order-of-magnitude evidence of the structural change, not a benchmark.

**Not tested / limits.** Debug test profile, in-process router, loopback PostgreSQL in Docker, no TLS,
no network, single process and default pool; no release-build measurement and no re-run under the
Stage 12 100-agent load or a per-batch p50/p95 distribution under load in this scope. The Stage 05 smoke
range (16–508 ms per answered batch over its original TLS/smoke path) was not reproduced under identical
conditions. Post-1.0.0 §39 (D-083, §11) later measured the per-batch latency distribution on the release
TLS loopback path and removed the open item from `PROJECT_STATUS.md` §19; the debug ingestion measurement
above remains as recorded. The old sequential store helpers remain for `tests/engine.rs` and are
unaffected by this measurement.

## 11. Post-1.0.0 per-batch latency distribution under load (§39)

**What changed.** The agent link (`crates/krida-agent/src/link.rs`) measures the elapsed wall clock of
each `api.send_batch` call inside `Link::try_deliver` and records acceptable outcomes in a fixed-size
histogram (`crates/krida-agent/src/latency.rs`, about 18 KiB of counters per link). Values below 64 µs are
exact; larger values use 64 sub-buckets per power-of-two octave (about 1.6 % maximum bucket width),
minimum/maximum/count/sum are exact, and percentiles use the nearest-rank bucket upper edge clamped to
the exact maximum (≤2 % relative overstatement above 64 µs). Failed calls are not recorded as latency
samples; they are counted in `failures`. The simulator merges the per-agent histograms (bucket addition,
not averaging per-agent percentiles) into `Totals.batch_latency` and `AgentSummary.batch_latency`, prints
`batch_p50_ms`/`batch_p95_ms`/`batch_p99_ms`/`batch_max_ms` on the `simulate` summary line, and
`scripts/perf/run-load.ps1` copies the distribution into its result JSON (D-083). The measured interval
covers request serialisation, the pinned TLS loopback round trip, server handling and response decoding;
it excludes outbox selection/acknowledgement and the 250 ms polling cadence.

**Context.** 2026-12-17, Windows 11 x64 (10.0.26300), Intel Xeon E-2146G (6 cores / 12 logical threads),
31.8 GiB RAM, release profile (`opt-level = 3`, thin LTO, 1 codegen unit); release server with fresh venue
PKI (`127.0.0.1`, `localhost`) on `127.0.0.1:18443`; PostgreSQL 16-alpine in Docker on `127.0.0.1:5432`
(scratch database); all simulated agents in one release `krida-agent.exe simulate` process on the same
host over loopback with distinct source addresses `127.0.0.1 + i`; `--toggle-ms 1000`, `--tick-ms 250`,
fresh single-use tokens per level; `run-load.ps1` sampled server and simulator CPU/memory every second.

**Method.** For each level, a fresh scratch database, venue PKI, owner bootstrap and token set were
created, the release server was started over TLS, and `run-load.ps1` ran the release simulator for 30 s
at 10, 50 and 100 agents. The result JSON records the merged distribution and counts; `events_delivered +
outbox_depth = enqueued` and `samples = batches` reconciled at every level with zero failures, duplicates
or dropped events. A fourth confirmation run used 100 agents for 60 s on the same tree and scratch setup.

| Agents (30 s unless noted) | Batches / samples | Min | Mean | p50 | p95 | p99 | Max | Server CPU (% of one core) | Server peak WS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 10 | 300 | 9.868 | 23.581 | 19.199 | 48.639 | 67.583 | 71.762 | 3.3 % | 16.7 MiB |
| 50 | 1 500 | 7.204 | 18.131 | 13.311 | 39.935 | 57.855 | 181.015 | 10.0 % | 19.9 MiB |
| 100 | 2 975 | 7.526 | 34.275 | 14.335 | 63.487 | 696.319 | 886.936 | 21.2 % | 24.7 MiB |
| 100 (60 s confirmation) | 5 981 | 6.296 | 15.798 | 11.519 | 32.255 | 151.551 | 207.471 | 17.4 % | 22.4 MiB |

All values are milliseconds. The 30 s levels delivered 339 / 1 699 / 3 374 events at 10.4 / 52.4 / 100.6
req/s; the 60 s run delivered 6 380 events at 104.8 req/s.

**Interpretation.** The median stayed at 13–19 ms and the p95 at 40–64 ms across the 30 s levels while
event throughput scaled to ~107 events/s on the release TLS path with zero failures, duplicates or
dropped events. The 60 s 100-agent run measured a lower median (11.5 ms), p95 (32.3 ms), p99 (151.6 ms)
and max (207.5 ms); an earlier repeat of the 30 s 100-agent level on an equivalent release build
(immediately prior to a functionally identical `div_ceil` expression refactor) gave p50 14.975 ms, p95
82.943 ms, p99 548.863 ms and max 644.236 ms. The median and p95 are repeatable; the 30 s 100-agent
p99/max
(549–697 ms / 644–887 ms across the two repeats) reflect transient contention, including the
single-process simulator starting 100 runtimes and their TLS/HTTP threads on the same 12 logical CPUs as
the server, and are reported rather than treated as a steady-state capacity figure. The Stage 05 smoke
range (16–508 ms) was not a distribution and is not directly comparable.

**Limits.** Single-host loopback, one simulator process, simultaneous startup burst included, accepted
event batches only (failed calls are counted in `failures`, heartbeat/register/rotation calls are not
distributed), no separation of server database time from transport time, and no real venue LAN. A 60 s
confirmation is not a steady-state or multi-hour claim; the one-hour idle CPU window, multi-hour soak and
real-LAN transport remain **Not tested** in `PROJECT_STATUS.md` §19.
