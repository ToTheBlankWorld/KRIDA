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
5. Re-plug while the removal is still pending (inside the three-second debounce) and confirm nothing is announced: the pending removal is cancelled, because no removal had been announced either.
6. Repeat with the device away past the debounce and confirm the removal is announced, and that the return is announced as a new arrival after the arrival settle.
7. For hubs: unplug the hub and confirm one hub-level signal rather than one signal per child.
8. For receivers: confirm the receiver is classified as a receiver and that no phantom mouse or keyboard is created.

### 3.3 Evidence

Each run produces: agent log excerpt, the JSON of the emitted events, the resulting inventory state, and a screenshot of the dashboard state where applicable. Evidence is attached to the stage report; a summary table goes into `PROJECT_STATUS.md`.

### 3.4 Supervised device change when nobody can touch the hardware

A workstation administered remotely cannot have a cable pulled during the observation window, and "we will test it someday" is not a verification. `scripts/smoke/device-notification-probe.ps1` (elevated) therefore changes the device tree from software and checks that the agent noticed:

1. It selects a peripheral whose driver class is on an allow list — mass storage, camera, media — and refuses keyboards, mice, HID collections, network adapters, display adapters and system devices, so it can never cut the input or the network path of the machine it runs on. `-InstanceId` overrides the selection.
2. It starts `cargo run -p krida-agent --example probe` with `KRIDA_PROBE_SECONDS`, waits for the probe's `watching` marker plus six seconds, then applies `-Method Disable` (disable/re-enable), `-Method Restart` (driver restart) or `-Method Remove` (`pnputil /remove-device`, then `/scan-devices`).
3. It asserts that the kernel delivered at least one notification, then judges the monitor's decision
   against the method: `Remove` deletes the device node, so a removal and a later arrival must both be
   announced; `Disable` and `Restart` leave the device enumerated, so cancelling the pending removal and
   announcing nothing is the correct outcome, not a missing one. It waits 25 s after the change — past
   `SILENT_DISAPPEARANCE_GRACE` — so a missing notification cannot turn the run into a pass, and it
   restores the device and verifies it is back.

Two timing traps make a naive version of this procedure lie, and both were hit during the stage. Change
the device before the monitor's initial inventory has passed `ARRIVAL_SETTLE` and the device was never
announced present, so its removal is correctly not announced either: the run then says nothing about the
removal path. Wait less than `SILENT_DISAPPEARANCE_GRACE` after a removal and a missing notification
cannot be told apart from a cancelled one. The script waits six seconds before and 25 s after.

What each level can and cannot prove:

| Claim | Hardware probe | Mock source |
| --- | --- | --- |
| The kernel delivers device notifications to the registered callback | Yes | No |
| A notification wakes the loop and causes a re-enumeration | Yes | Yes |
| The monitor announces a removal and the return that follows | Yes — `Remove` | Yes |
| A device that is disabled but still enumerated is not reported as lost | Yes — `Disable` | Yes |
| A physical unplug and replug is classified correctly | **No** — needs a cable | Pipeline only |
| Identity survives a move to another port | **No** — needs a cable | Pipeline only |

`Disable` and `Restart` leave the device node enumerated: the notifications arrive, and the monitor's
next snapshot cancels the pending removal, which is the correct answer for a device an administrator
disabled or a driver that restarted. `Remove` deletes the node; the probe saw the inventory fall to
three peripherals, announced the removal as `notified` after `REMOVAL_SETTLE`, and announced the
arrival after the rescan. The verbatim output of each run is recorded in `PROJECT_STATUS.md` §5.4.

### 3.5 Service and console lifecycle protocol (Stage 03)

The service host is verified by two scripts that poll for each state instead of sleeping and hoping.
Both print `PASS`/`FAIL` per assertion and exit non-zero on any failure, so a partial run cannot be read
as a pass.

| Script | Needs | What it proves |
| --- | --- | --- |
| `scripts/smoke/service-lifecycle.ps1` (elevated) | An elevated PowerShell; wipes `%ProgramData%\KRIDA` unless `-KeepData` | Install registers an autostart service under `NT AUTHORITY\LocalService` with restart actions; the SCM reports `RUNNING`; the agent writes `health.json`, `outbox.redb` and a log file; `sc pause`/`sc continue` reach `PAUSED`/`RUNNING` and the loop logs both transitions; `probe` against a running service reports the locked outbox honestly instead of failing; stop writes `clean-shutdown`; two restarts do not truncate the outbox; uninstall removes the registration |
| `scripts/smoke/console-lifecycle.ps1` | Nothing elevated; uses a temporary data directory | A valid configuration edit is reloaded live, a `data_dir` change is refused, an unparsable file is rejected without stopping the agent, the new log level takes effect, and Ctrl+C drains the process and writes `clean-shutdown` |

The console script runs in two modes for one reason: a `Ctrl+C` must be generated in the console the
agent is attached to, and the process that generates it dies with the event unless it registers
`SetConsoleCtrlHandler(NULL, TRUE)` first. The orchestrator starts a runner in its own console; the
runner makes itself immune, starts the agent without a new window, edits the configuration, sends the
event and then reports what it observed.

That test found a real defect: `SetConsoleCtrlHandler` alone does not make a process interruptible if it
was created with `CREATE_NEW_PROCESS_GROUP`, which is what `Start-Process` does for a console child. The
handler was registered correctly and Ctrl+C was still ignored, because the ignore flag was inherited.
The agent now clears the flag (`SetConsoleCtrlHandler(None, FALSE)`) before registering its handler.

### 3.6 Kill durability

`taskkill /F` is the Windows equivalent of `kill -9`: the process is terminated with no chance to flush.
The protocol is: start console mode against a temporary directory, wait until events are queued, kill it,
then run `krida-agent probe` and compare. The outbox retained every committed event and the
`clean-shutdown` marker was absent, which is exactly what the next start reports as an unclean stop.
A clean stop, by contrast, writes the marker and enqueues `agent_stopped`.

### 3.7 Transport, provisioning and credential protocol (Stage 05)

`scripts/smoke/agent-transport.ps1` runs the release server on a TLS listener and the release agent in
console mode against a scratch database it creates and drops (`krida_s5_smoke` by default). It never
touches the development database, and it refuses to start if its port is already in use rather than
shadowing a listener left by an interrupted run.

The run is six phases, each of which asserts its own outcome: provisioning (token → PC → sealed
credential → heartbeat → event delivery), token hygiene (replay, expiry), rotation (aged file, old copy
restored and rejected), offline drain (queue with the server down, drain on return, replay the same
outbox and prove the delta is `delivered − duplicates`), revocation (agent reports and stops), and
pinning (an agent pinned to an unrelated CA never completes a handshake). 47 checks, `PASS`/`FAIL` per
assertion, non-zero exit on any failure. Post-1.0.0 server-driven expiry (D-069) is verified separately
by the unit and real-PostgreSQL integration protocol in §6.3.

Rules that make the run trustworthy rather than merely green:

- **Nothing is mocked.** The proof of delivery is a `SELECT count(*)` in PostgreSQL, not a log line.
- **Log waits are marked.** The log file is appended for the whole day and several runs share a data
  directory, so each phase records the current length and only matches text written after it. A line
  from an earlier phase can never satisfy a later check.
- **`probe` is the authority on the queue.** Depth before and after a drain comes from the agent's own
  database, not from a count of delivery log lines.
- **The ACL is checked by SID.** Group names are localised; `Get-Acl` output is translated to
  `S-1-5-18`/`S-1-5-32-544`/`S-1-5-19` so the assertion means the same thing on any Windows locale.
- **Two PKIs from one binary.** The second PKI makes the pinning phase fail for the right reason — a
  different root — rather than because a certificate was malformed.

The harness itself turned up six defects during the stage — a cookie jar written by anonymous calls, a
log file a naive reader cannot open while the agent holds it, a replay assertion that read only one
delivery batch, a `reqwest` error that named no cause, a listener left behind by an interrupted run, and
an ingest comment that claimed more atomicity than the code provided. A seventh, a second revocation
answering `404` instead of a conflict, was found while reviewing the diff before the commit. None of them
was in the protocol's security properties; all of them are recorded in `PROJECT_STATUS.md` §7.6 rather
than silently fixed.

### 3.8 Alert engine: time-dependent rules without sleeping (Stage 06)

`crates/krida-server/tests/engine.rs` drives the real engine against a real PostgreSQL schema and the
real sweep. The central problem is that three of the rules are about time — a verification window, a
cooldown, a ten-minute repetition window — and the obvious way to test them is `sleep`, which makes a
suite slow and flaky and proves only that a clock advanced.

The protocol avoids waiting by moving the *policy* rather than the clock, and by moving the *evidence*
when the policy cannot be moved:

- **Verification window.** The rule's `verification_secs` is set to 3600 to prove suppression, then to 0
  to prove the raise. Zero is the "window elapsed" form of the rule, so the same code path runs in both
  cases. The device is never waited on.
- **Cooldown.** `cooldown_secs` is set to 600 and an alert is closed, then the same cause is produced
  again inside the window; the assertion is that no second row appears.
- **Repetition.** Real disconnection events are inserted until the threshold is met, then the event rows'
  `occurred_at` is moved an hour into the past with one `UPDATE` — the equivalent of waiting ten minutes,
  and the same query the sweep runs then sees the count fall below the threshold.
- **Offline.** `mark_pcs_offline(pool, 0)` forces the transition without a clock wait; recovery uses a
  real `touch_pc` heartbeat and the assertion is that the alert row's state becomes `resolved`.
- **Hub correlation.** The burst is produced by detaching hub and children in one sequence, which is what
  the operating system does; no timing is simulated.

Rules that keep the tests honest:

- **Every assertion reads the database.** "The alert was raised" is a `SELECT` on `alerts`, not a returned
  value. "The operator's reason was kept" is a `SELECT` on `alert_transitions`.
- **Dedupe is asserted by counting rows**, not by inspecting a log. A suppression test that still shows
  one row has failed even if the log says "suppressed".
- **The chain is asserted.** Each engine alert must have an `event_id` that resolves to the event row whose
  `device_id` is the removed device — a dangling or wrong reference fails the test.
- **Audit is asserted by action and actor kind**, so an automatic resolution that skipped the audit fails.
- **A skipped test says so.** Without `KRIDA_TEST_DATABASE_URL` every test prints
  `skipped: KRIDA_TEST_DATABASE_URL is not set, nothing was verified`; it never passes silently.

### 3.9 Dashboard, static serving and the live channel (Stage 07)

Three different things need three different methods, because none of them is provable by the Rust suite
alone.

- **The wire contract is a test, not a convention.** `web/src/lib/api/contract.test.ts` pins every client
  method to its real path and verb, and `web/src/lib/api/live.test.ts` parses fixtures captured verbatim
  from a running server. Both exist because the client and server drifted in exactly the places a
  type-checker cannot see: an audit endpoint was fetched from `/admin/audit` when the server mounts
  `/audit`, and a pushed alert notice was validated as a full alert row, which silently discarded every
  live alert while the socket reported itself healthy.
- **The server proves its half against a real database.** `crates/krida-server/tests/http.rs` opens a real
  socket through the real router, ingests a real event with a real agent credential, and asserts the frame
  that arrives. It also asserts that every key in the pushed notice exists in the REST alert row, so the
  two shapes cannot drift again without a failure that names the missing field.
- **The browser proves the other half.** The stage smoke run drives headless Chrome against the debug
  server on `127.0.0.1:18080`: sign in, seed a PC through the real enrolment-token, register and heartbeat
  APIs, ingest an unknown-device event, then assert the alert appears in the list after acknowledge and
  appears in the audit trail. Screenshots are taken in both themes and at 1024 and 1366 px. Console errors
  are read, not ignored — this is how the hard-coded plural and the table overflow were found.
- **What the split cannot prove.** A green Rust suite says nothing about whether the React screen renders;
  a green browser run says nothing about what the server would do under a second tenant. Both are needed,
  and neither substitutes for the other.

### 3.10 The asset register (Stage 08)

A register has one property that ordinary CRUD tests miss: the answer depends on two tables that are never
updated together. `assets` is what the venue owns; `devices` is what the agents report. Nothing forces them
to agree, and the disagreement — in stock but plugged in, assigned but reported nowhere, assigned here and
reported elsewhere — is the product. The method follows from that.

- **Observation is derived, so it is asserted from the fleet side.** `a_registered_serial_is_matched_against_what_the_agents_report`
  enrols two PCs, has Bravo ingest a `serial:KB-001` device, registers `kb-001` and asserts
  `observation=plugged_in` with `seen_pc_name=Bravo-Desk`; assigning it to Bravo flips it to `in_place` and
  clears `needs_attention`; assigning it to Alpha makes it `moved`. Nothing in the test writes an
  observation, because there is no column to write.
- **The badge and the filter are the same rule, and the suite says so.** The `attention=true` list is
  compared against the rows that report `needs_attention`, and the row must leave the filter once it is
  assigned where it actually is. This is the one place where a SQL predicate and a Rust function have to
  agree, and agreement is a test rather than a comment (`count_assets` also reuses the join, so the pager
  cannot disagree with its own rows).
- **The lifecycle is a state machine, and the conflicts are the test.** Retiring an assigned unit is 409
  `asset_assigned`; assigning a retired one is 409 `asset_retired`; a second live unit with the same serial
  (in any case) is 409 `serial_taken`; an unknown asset is 404. Each mutation must appear in the audit
  trail with its actor.
- **The identity boundary is tested, not assumed.** A `topology:` device has no serial, so it cannot be
  pre-filled into the register (`device_has_no_serial`) — a row created from it could never be confirmed —
  while a hand-catalogued unit is accepted with `serial: null` and reads `unobservable`.
- **The browser run proves the screen.** The Stage 08 smoke run signs in against the debug server on
  `127.0.0.1:18080` with a 100-PC, 198-device, 100-asset fixture seeded through the product's own
  enrolment, ingest and inventory APIs. It asserts: the list renders 100 units across four pages; the
  `attention` filter narrows 100 → 98 and drops to 97 after an assignment made in the UI; the assign
  dialog lists every enrolled PC; the toast names the PC; the PC detail page shows the unit as
  `In place`; and `/inventory?pc_id=…` narrows to one row.

### 3.11 Host health, event search and the audit trail (Stage 09)

History is the first surface whose correctness depends on what is *absent*. Three claims need evidence,
and only the first two can be made by an ordinary assertion.

- **A repeated sample is one row.** The agent offers its last sample on every heartbeat (60 s sampling,
  15 s heartbeat), so `a_repeated_heartbeat_stores_one_sample_per_timestamp` posts the same `sampled_at`
  twice and asserts `count(*) = 1` directly in the database. The insert is
  `ON CONFLICT (pc_id, sampled_at) DO NOTHING`; a duplicate must be inert, not an error.
- **Percentages are computed, not echoed.** 4 GiB used of 8 GiB and 25 GiB free of 100 GiB must read
  50 % and 25 %, asserted within `1e-6`, so a future unit change cannot pass by rendering plausible
  numbers.
- **An outage is a gap, not a zero.** The series test posts two samples five minutes apart and asserts the
  intervening buckets carry `samples: 0` with null measurements while the populated buckets keep theirs; the
  web suite then asserts `segments()` splits the path at those buckets (`health chart gaps`) rather than
  drawing through them. This is the rule the stage exists to protect, so it is pinned on both sides of the
  wire.
- **The range is a server decision.** `every_range_is_a_bounded_series` walks the allow-list and asserts each
  code divides into whole buckets and yields no more than 168 points, so an added range cannot quietly
  become an unbounded response. An invented range is `invalid_range`, and an unknown PC is 404 rather than a
  200 with an empty series.
- **What is exported is what is filtered.** The event export test requests `q=test keyboard` and asserts
  the CSV holds the header plus exactly the matching row, with `Content-Disposition: attachment`; a second
  request with `limit=1` must return the same two lines, because a page limit is not a filter. The audit
  export is compared against its own earlier download: `limit=1&offset=5` returns exactly one row more, and
  that row is the previous export's `audit.export` entry — which proves both that paging is ignored and that
  taking a copy is recorded.
- **The credential decides whose history it is.** `a_health_sample_is_written_against_the_credential_not_the_body`
  posts a heartbeat whose JSON names a second enrolled PC and asserts the sample lands on the reporting PC
  with nothing on the named one. The handler reads `pc_id` from the agent credential and never from the body,
  so the test pins that an extra field cannot redirect a write.
- **Retention is enforced, not advertised.** `retention_removes_only_history_older_than_its_window` writes
  one event and one sample on each side of the configured 365-day and 90-day boundaries, sweeps once, and
  asserts the out-of-window rows are gone while the in-window rows survive; the response's
  `oldest_sample_at` is then the evidence an operator needs to read an empty chart correctly.
- **The browser run covers the parts JS could fake.** With 2.7 M synthetic samples (90 days for 101 PCs,
  one of them at one-minute density) the health panel is opened for the dense PC at `24h`: 96 buckets,
  three series, and after deleting a three-hour block the caption reads "85 of 96 buckets carry a reading"
  with a visible break in each line. `/events?q=Synthetic` returns 50 rows and the drawer shows the
  agent's payload verbatim; `Export CSV` returns 2 001 lines for the 2 000 seeded events; `/audit?q=auth`
  shows the two sign-ins and the retention note. The same fixture is read as a technician: no Export
  button, no Audit entry in the sidebar, and `/audit` renders the permission refusal.

### 3.12 Packaging and deployment verification (Stage 13)

Deployment is tested by elevated PowerShell scripts on Windows, not by unit tests, because the statements
being proved are about Windows Installer, the Service Control Manager, NTFS ACLs, Windows Firewall and
live TLS sockets. Each script prints one `PASS`/`FAIL` assertion per check and exits non-zero on any
failure; logs are kept beside the verification run.

| Script | Protocol |
| --- | --- |
| `scripts/package/build-agent-msi.ps1` | Compiles `deploy/windows/agent/KridaAgent.wxs` against `target/release/krida-agent.exe` and `agent.toml.example` with WiX 3.14, links `KridaAgent-<Version>-x64.msi`, writes the SHA-256 sidecar. Negative cases: invalid version, missing WiX tool, missing binary fail before producing a package |
| `scripts/package/test-agent-msi.ps1` | Elevated, clean-machine required. Verifies the sidecar and installs silently; checks installed path, service registration/account/start type/launch path, `sc qfailure` restart actions and reset period, seeded `agent.toml`, data-directory ACL, service reaching `Running`, `health.json`, outbox and log existence, `probe`; uninstalls silently and asserts service/binary/directory removed, `agent.toml` preserved and Add/Remove Programs entry gone. Optionally drives `-UpgradeMsiPath` with an edited config (not run in Stage 13) |
| `scripts/deploy/test-server-deployment.ps1` | Elevated, clean-machine required, release binaries, built `web/dist` and reachable loopback PostgreSQL. Drives `install-server.ps1`; checks installed files, service account/start/failure actions, directory and file ACLs (no Users/Everyone ACE; CA key unreadable by `LocalService`), `server.env` ACL, TLS `/healthz` with the pinned CA for `localhost`/`127.0.0.1`, refusal without the CA, plaintext refusal on 8443, daily log, `verify-ports.ps1`; re-runs install and asserts PKI hashes unchanged and health still served; uninstalls with `-RemoveData` and asserts service/rule/files/data gone and port closed |
| `scripts/deploy/verify-ports.ps1` | Elevated live enumeration of `Get-NetTCPConnection`, firewall rule/port/address/application filters and owning processes. Fails on any deviation from the port contract in `DEPLOYMENT.md` §1. The `Any`-port rule caveat is documented |
| `scripts/deploy/backup-database.ps1` / `restore-database.ps1` | Backup writes custom-format dump atomically with SHA-256 sidecar and ACL hardening; restore verifies sidecar and `PGDMP` magic, refuses a populated target without `-RecreateDatabase`/`-Clean`, uses `--no-owner --no-privileges --exit-on-error`. Negative cases: corrupted sidecar, non-archive and missing mode fail non-zero. A server is started against the restored database and must answer `/healthz` |

**What is not proved by these scripts.** A test run on one host over loopback is not a multi-machine LAN
deployment; the Docker-transport backup path is not the native `pg_dump`/`pg_restore` path; in-place MSI
major upgrade is an optional branch that was not executed; the MSI is unsigned; and the scripts need UAC
elevation so they are not CI gates. These are stated as limitations in `PROJECT_STATUS.md` §15.8.

### 3.13 End-to-end acceptance harness (Stage 14)

The Stage 14 acceptance scenario is executed by `scripts/e2e/run-acceptance.ps1`, not by `cargo test`,
because it drives the release server, five separate agent processes, PostgreSQL and a real browser over
several minutes of start/stop/restart transitions. The harness prints one `PASS`/`FAIL` line per check,
writes a timestamped `report.txt` and a structured `acceptance-evidence.json`, and exits non-zero on any
failure.

| Component | Protocol |
| --- | --- |
| `scripts/e2e/agent` | Standalone `krida-e2e-agent` crate (not a workspace member). One process runs one real `Runtime<MockDeviceSource>` with a mouse, keyboard and headset whose stable keys are `serial:<prefix>-MOUSE|KEYBOARD|HEADSET`. A loopback TCP control channel accepts `unplug <device>`, `plug <device>`, `state` and `shutdown`, and returns JSON. Each process has its own data directory, outbox, sealed credential, TLS pinning, enrolment and heartbeat. Harness config uses short presence settle times (150/150/1000 ms). |
| `scripts/e2e/browser-acceptance.mjs` | Node 22+ zero-dependency Chrome DevTools Protocol driver for installed Edge/Chrome. Signs in through the login form (`KRIDA_E2E_PASSWORD` from the environment), keeps the Alerts screen open, records navigation entries and marker identity to prove no reload, collects WebSocket `alert.created`/`alert.updated` frames, acknowledges through the alert detail dialog, verifies the History list, the resolved alert, PC screens and the Live badge, and exposes a loopback HTTP control API used by the orchestrator. |
| `scripts/e2e/run-acceptance.ps1` | Recreates a scratch database and fresh venue PKI, bootstraps an owner, starts `target/release/krida-server.exe` with `KRIDA_HEARTBEAT_SECS=5` and `KRIDA_OFFLINE_AFTER_SECS=10`, issues five single-use enrolment tokens (step 2), starts five harness agents (step 3), registers 15 assets through `POST /api/v1/inventory` (step 4), disconnects PC-03's mouse (step 5), waits for the stored event (step 6), drives the browser through the live alert, acknowledge and history (steps 7–9), reconnects and verifies automatic resolution (step 10), shuts down PC-05 and waits for offline detection and `pc_offline` (step 11), restarts the server and verifies recovery and dashboard reconnect (step 12), then stops the server, generates unplug/plug events on three agents and verifies outbox drain with exactly-once storage after restart (step 13). |

**What this proves and what it does not.** It proves the release software path from device decision to
server ingestion, alert rules, WebSocket live push and dashboard rendering under real process restarts and
outbox queueing. It is one host with scripted mock peripherals over loopback TLS, not a physical five-PC
venue, not SetupAPI notification delivery or a physical USB unplug, and not a real-LAN transport
measurement; Firefox, WebKit, NVDA and TalkBack remain untested on this host (D-060). Run results are
published in [END_TO_END_ACCEPTANCE.md](END_TO_END_ACCEPTANCE.md).

### 3.14 Release tooling and documentation review (Stage 15)

Release artifacts are tested by PowerShell scripts and a manual unprivileged deployment review, not by
`cargo test`:

| Script / method | Protocol |
| --- | --- |
| `scripts/release/build-release.ps1` | Refuses a dirty tree, version disagreement between `Cargo.toml`/`Cargo.lock`/`web/package.json`/MSI default, missing binaries/dashboard/docs and forbidden key/cert/database/env/log files before staging. Stages the bundle, writes `RELEASE-MANIFEST.json`, sorted `SHA256SUMS.txt`, deterministic sorted zip with fixed timestamps and the `.sha256` sidecar. |
| `scripts/release/verify-release.ps1` | Verifies zip sidecar and root/path safety; checks every listed file hash; rejects unlisted/missing files; validates manifest fields and expected version; checks required files; rejects forbidden extensions/names and private-key markers in text files. Prints `PASS`/`FAIL` and exits non-zero on any failure. |
| `scripts/release/test-release-scripts.ps1` | AST-parses all release/deploy/package scripts; scans Stage 15 docs/scripts for credential shapes; builds and verifies a bundle; rebuilds into the same and a separate output root and asserts identical zip SHA-256; plants tampered listed file, unlisted file, missing required file, corrupt manifest, forbidden `.key` file and corrupt zip sidecar and asserts each is rejected; asserts a wrong `-Version` fails before staging and a wrong expected version fails verification. Requires release binaries, built dashboard and PowerShell 5.1. |
| Stage 15 documentation review | Fresh unprivileged release-bundle deployment on Windows 11 x64: extracted verified bundle, scratch PostgreSQL database in the development container, fresh venue PKI (`krida-server init`), foreground release server over loopback TLS, bootstrap owner, API login with `--cacert`, enrolment token, real `krida-agent.exe console` with a scratch data directory, health/overview/fleet/alerts/inventory/sessions/events/audit/settings checks, dashboard assets, and backup sidecar verification. Tested against the guides' exact commands. Elevated service/MSI and native PostgreSQL paths remain **Blocked**; results in `PROJECT_STATUS.md` §17. |

**What this does not prove.** The release bundle is unsigned; its integrity rests on SHA-256 sidecars and
the verifier, not publisher identity. The review deployment is loopback and unprivileged, not a production
service install or venue LAN; it does not re-run the elevated Stage 13 evidence.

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

**Stage 11 status.** The matrix is generated from `routes/catalogue.rs` rather than written per route:

- `crates/krida-server/tests/security.rs` reads every `.route(...)` declaration out of `src/routes`,
  reconstructs the full path and fails when the catalogue and the router disagree in either direction. It
  also scans every tracked file for credential shapes and every tracing call for a credential field.
- `crates/krida-server/tests/http.rs::every_route_enforces_the_access_the_catalogue_declares` drives all
  routes × Owner/Manager/Technician/Viewer and asserts `403` exactly when `Role::can` says the role lacks a
  permission the catalogue names, `401` on `Agent` and `Ticket` routes, and no `405` on a catalogued method.
- A route's parameters are filled by `fill_parameters` (`{id}` → a real UUID, `{kind}` → `offline`) so the
  handler is reached; a new parameter kind panics rather than silently probing a 404.

The matrix found two real defects (authorisation after body parsing, and the nested-router URI prefix), both
fixed in Stage 11 and recorded in D-053.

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

**Stage 05 status.** Pinning is verified against a second, independently generated venue CA, and the
system trust store's rejection of the venue certificate is asserted in the same run, so pinning is not
shadowed by a certificate the machine already trusted. "No plaintext secret on disk" is verified for the
agent credential by reading the file back and by `Get-Acl` by SID. Not yet verified: the TLS version
floor (rustls's defaults are not asserted), hostname mismatch, and certificate expiry.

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
| Agent idle CPU | `Get-Counter '\Process(krida-agent)\% Processor Time'` or `scripts/perf/measure-idle.ps1` (`TotalProcessorTime` delta) sampled every 5 s; full 3 600 s for the budget run with no device changes; report window, mean and max |
| Agent memory | Working set and private bytes via `Get-Process`, sampled over the same window |
| Server CPU/RAM | Same, under a stated agent count |
| Event latency | Timestamp at Win32 callback and at dashboard delivery, both from the same clock source, over ≥ 100 events |
| Ingestion throughput | Synthetic batches at increasing concurrency until the designed limit; report sustained rate and p95 latency |
| Reconnect time | Time from server availability to first successfully accepted heartbeat |
| Cold start | Service start to first heartbeat attempt, measured from the service control event |
| Database growth | Row counts and on-disk size per day at stated event rate |

### 5.4 Load model

Load is generated by real agent binaries running against the mock device source, not by a bespoke traffic generator — this exercises serialisation, the outbox and the real client stack rather than an idealised request loop. Distinct scenarios: steady state (100 agents, 15 s heartbeat), event burst (all devices removed simultaneously), reconnect storm (all agents reconnect at once), and mixed workload.

### 5.5 Interim method while the load model is not yet executable

Stage 04 had a server but no agent, so the §5.4 load model could not be executed. Reporting nothing
would hide regressions; reporting numbers from a scripting host would be dishonest, because a sequential
`Invoke-WebRequest` loop measures PowerShell's interpreter startup, not KRIDA. The first attempt at
exactly that produced 51 req/s for `/healthz` on a server that serves 54 000 req/s — a figure wrong by
three orders of magnitude, in the direction that flatters nobody but misleads everybody.

The interim generator is `scripts/perf-load`, a small Rust binary: release build, `reqwest` with
connection pooling, N concurrent Tokio workers, per-request latency sampled in-process. It measures the
HTTP and database path honestly and says nothing about the agent stack, which is why the results below
are labelled as server-side only.

**Recorded Stage 04 results** — 2026-12-08, `x86_64-pc-windows-msvc`, release build,
Intel Xeon E-2146G (6C/12T), 32 GiB RAM, PostgreSQL 16-alpine in Docker on loopback, everything on one
machine, no TLS, no network between client and server:

| Scenario | Concurrency | Throughput | Mean latency |
| --- | --- | --- | --- |
| `GET /healthz` | 16 | 54 228 req/s | 0.11 ms |
| `GET /api/v1/pcs` (authenticated) | 16 | 2 002 req/s | — |
| `GET /api/v1/overview` | 16 | 1 918 req/s | — |
| `GET /api/v1/alerts` | 16 | 2 029 req/s | — |
| `POST /api/v1/agent/events`, 50-event batches | 16 | 2 347 events/s | — |
| `POST /api/v1/agent/heartbeat` | 16 | 388 req/s | 5.0 ms |

Three caveats, stated rather than buried:

1. **Client and server share the cores.** These are single-machine numbers; a LAN deployment has two
   hosts and the real figure will differ in both directions.
2. **The heartbeat is the slowest agent path** at ~5 ms per request, and it does not improve with the
   credential index added in D-015, so roughly 4 ms sits somewhere not yet isolated. It is recorded as
   an open item, not explained away: at a 15 s heartbeat it supports a fleet of ~5 800 PCs before
   saturating one server core, which is far past the 3 000-PC target, but the floor is unexplained.
3. **`/healthz` measures the router, not the product.** It is included because it separates transport
   cost from database cost; it is not a capacity claim.

These numbers are replaced by the §5.4 model as soon as the agent can generate load.

**Stage 05 addition — the agent times its own calls.** `Transport::post` logs `elapsed_ms` for every
agent request, so the transport can be measured where it is used instead of inferred from log
timestamps. The figure includes the whole round trip (request, server work, response) and, for the first
call, the TLS handshake; it excludes the agent's queueing and scheduling. What it cannot do is separate
the server's database work from the network, which is why the Stage 05 results in `PROJECT_STATUS.md`
§7.5 are reported as end-to-end call time and the batch figure is left unexplained rather than attributed.

---

### 5.6 Alert engine performance (Stage 06)

The engine's cost is two database round trips per candidate: read the rule, check the cooldown, write the
alert and its audit row. What is measured here is **ingestion → alert row**, which is the server-side path
the WebSocket carries; the live hop is measured separately in §5.7. The difference is stated rather than
papered over.

- **Method.** `Instant::now()` around the real call sequence inside the integration test: store the event,
  upsert the device, apply the rules. Fifty samples for latency; 200 sequential events for the burst. No
  scripting host and no synthetic request loop, so the number is not the harness's startup cost.
- **Context.** 2026-12-14, Windows 11 x64, test profile (**debug**, unoptimised — the numbers are a floor,
  not a capacity claim), Intel Xeon E-2146G (6C/12T), 31.8 GiB RAM, PostgreSQL 16-alpine in Docker on
  loopback, server and database on the same machine, no network between them.

| Scenario | Result |
| --- | --- |
| Alert latency, ingestion → row (50 samples) | median **26 ms**, p95 **42 ms**, max 44 ms |
| 200-event burst on one flapping device | 200 events stored, **one** `repeated_removals` alert, 4 140 ms total (**20.7 ms/event**) |

Run-to-run spread is about 20 % on this machine (an earlier run gave median 21 ms, p95 22 ms and 3 671 ms
for the burst), so these are order-of-magnitude figures, not a benchmark.

Two caveats. The burst figure is dominated by the per-event device upsert and presence update, not by
alert evaluation — the 200 events produce one alert, and the assertion that matters is the count of rows,
not the speed. And ~20 ms/event sequential on one core is far below the throughput a real batch
achieves, because the test deliberately runs one event at a time; the Stage 04 figure of 2 347 events/s
through the authenticated ingest endpoint is the throughput measurement, and this one is the latency
measurement.

**Post-1.0.0 §38 update.** The ingestion handler no longer runs that per-event store loop; a validated
batch is persisted in one set-based transaction (D-082). The Stage 06 figures above remain the historical
sequential measurement, and `tests/engine.rs` still drives the store sequentially to exercise rule logic.
§6.15 records the batch measurement and the verification of the new path.

### 5.7 Dashboard load and live delivery (Stage 07)

Two metrics, two methods, and neither is a claim about venue Wi-Fi.

**Live delivery: ingestion → `alert.created` frame on a subscribed socket.**

- **Method.** `live_delivery_is_fast_enough_for_the_alert_to_beat_the_customer` opens a real socket through
  the real router, then times `Instant::now()` from the ingest call to the moment the frame is read from
  the socket. Twenty samples. The threshold is 2 s, which is generous on purpose: the number that matters
  is whether the dashboard can beat a customer noticing, not whether the server can win a benchmark.
- **Context.** 2026-12-14, Windows 11 x64, test profile (**debug**, unoptimised), Intel Xeon E-2146G
  (6C/12T), 31.8 GiB RAM, PostgreSQL 16-alpine in Docker on loopback, client and server on the same
  machine.
- **Result:** median **41 ms**, p95 **56 ms**, max **57 ms**. Passed against the 2 s budget.
- **What it does not measure:** the React render that follows the frame. The frame triggers cache
  invalidation and a refetch, so the operator sees the alert after one more HTTP round trip, not at 41 ms.

**First contentful paint of the built dashboard.**

- **Method.** `pnpm build`, served by the debug server from `web/dist`, loaded in headless Chrome over
  loopback. CDP `Network.clearBrowserCache`, then `performance.getEntriesByType('paint')` and the
  navigation timing entry after `load`. One cold run; the warm run is reported by the resource count and
  transfer size instead, because Chrome returned no paint entry on that navigation and inventing one would
  be dishonest.
- **Result (cold):** first paint **48 ms**, first contentful paint **84 ms**, DOMContentLoaded 65 ms, load
  66 ms, 10 resources, **583 KiB** transferred uncompressed.
- **What it says and does not say.** It says the shell paints quickly from a local server with no network
  in between. It does not say a venue laptop on Wi-Fi sees 84 ms: at the time of that measurement the
  server did not compress static assets (D-040), so the same build would move ~583 KiB where the
  gzipped bundle was ~173 KiB. Gzip negotiation was added post-1.0.0 (D-067); the historical baseline
  stays as recorded, and the updated transfer measurement follows.

**Post-1.0.0 compression update (2026-12-16).** The cold-paint figures above are the Stage 07
debug-build baseline and are kept as recorded. Static assets now negotiate gzip (D-067). A cold load
of the current built bundle in headless Chrome 159 over loopback TLS against the release server (cache
disabled) measured document plus recorded resource entries: **623,610 bytes decoded → 202,541 bytes
encoded** (204,941 bytes including headers). The hashed JavaScript entry moved 537,422 → 165,974
bytes, CSS 57,394 → 9,851 bytes, the shell 1,199 → 649 bytes, `theme-init.js` 957 → 553 bytes and SVG
1,023 → 461 bytes; the WOFF2 font stayed identity at 24,532 bytes and `/api/v1/auth/me` stayed identity
at 60 bytes. This is still a loopback measurement with scratch Node/CDP tooling, not venue Wi-Fi or a
repeat of the paint timing.

### 5.8 Inventory list latency (Stage 08)

**Method.** The Stage 08 fixture is built through the product's own APIs — 98 PCs enrolled with an
enrolment token each, two device events and one heartbeat per PC, and 100 peripherals registered through
`POST /inventory` — so the rows have exactly the shape an operator's rows have. Each endpoint is then
requested nine times with a real session cookie over loopback, and the median, p90 and max are reported
from the wall-clock time of the whole HTTP call (session lookup, SQL, JSON, transfer).

**Context.** 2026-12-15, Windows 11 x64, **debug** build, Intel Xeon E-2146G, 31.8 GiB RAM, PostgreSQL 16
in Docker on loopback, 100 PCs / 198 devices / 100 assets.

| Endpoint | Median | p90 | Max |
| --- | --- | --- | --- |
| `GET /pcs?limit=50` | 31 ms | 40 ms | 52 ms |
| `GET /pcs?limit=50&sort=last_seen&dir=desc` | 21 ms | 28 ms | 30 ms |
| `GET /inventory?limit=50` | 42 ms | 52 ms | 53 ms |
| `GET /inventory?limit=50&attention=true` | 39 ms | 52 ms | 58 ms |
| `GET /inventory?limit=50&category=keyboard` | 25 ms | 27 ms | 27 ms |
| `GET /alerts?limit=50&state=open` | 23 ms | 27 ms | 39 ms |
| `GET /overview` | 5 ms | 16 ms | 19 ms |

**What it found.** The unfiltered inventory page was **93 ms** median on the first run, against 31 ms for
the same page filtered by category. Migration `0006_inventory_lookup.sql` added
`devices_stable_key_lower_idx`, and the median fell to **42 ms** on the same fixture. That is a real
improvement measured twice, not an estimate.

The plan explains both numbers, and it can be reproduced on the fixture without touching the measurement:
`EXPLAIN (ANALYZE, BUFFERS)` runs the lateral serial lookup once per asset (100 loops). Unavailable to the
planner — `enable_indexscan` and `enable_bitmapscan` off — it is `Seq Scan on devices` with
`Rows Removed by Filter: 197` on every loop: 35 ms of SQL, growing with devices × assets. With the index it
is `Index Scan using devices_stable_key_lower_idx`, one row per loop: 19 ms of SQL. The HTTP medians above
are larger because they include session lookup, JSON and the round trip.

**What it does not measure.** A release build, TLS, a cold cache, or a venue with 200 assets. The absolute
numbers are a debug-build floor on one machine; the comparison between 93 ms and 42 ms is the finding.

### 5.9 Host health series and exports (Stage 09)

**Method.** A fresh database seeded with SQL that writes exactly the rows the agent's heartbeat would:
one dense PC with **129 601 samples** (90 days at one per minute) and **100 PCs with 2 592 100 samples**
between them (90 days at one per five minutes), 2 700 000 rows in total, plus 2 000 device events. Each
request is issued five times with a real session cookie over loopback and the whole HTTP call is timed.
The keeper is the dense PC at `15m`, because that is the worst case: the narrowest window over the
densest history.

**Context.** 2026-12-15, Windows 11 x64, **debug** build, Intel Xeon E-2146G (6C/12T), 31.8 GiB RAM,
PostgreSQL 16-alpine in Docker on loopback, server and client on the same machine.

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

**What it found.** The first `15m` request took 762 ms and the next four took 238–293 ms, then settled at
29 ms on a warm connection and a warm page cache; that pattern is connection and cache warm-up, not the
query. `90d` is the slowest because a bucket aggregates every sample inside it: the widest window scans
the whole 129 601-row history even though it returns only 90 points. The payload never exceeded 23 KiB —
the `7d` range has the most buckets (168) — because server-side bucketing holds the point count in the
low hundreds whatever the window, which is the property the decision was made for.

**What it does not measure.** A release build, a venue with ten times the samples, or concurrent readers.
Only one client was issuing requests, so these are single-request latencies, not throughput.

### 5.10 Session board and lifecycle writes (Stage 10)

**Method.** The Stage 09 fixture database with **506 ended sessions** and three live ones on offline PCs,
seed-written in the same shape the API writes (a `customer_sessions` row per rental; `pc_id` drawn from the
101 enrolled machines). Each read is issued nine times and each write five times, with a real owner session
cookie over loopback, timing the whole HTTP call. A write sample is start → end so the fixture does not
accumulate live sessions.

**Context.** 2026-12-15, Windows 11 x64, **debug** build, Intel Xeon E-2146G (6C/12T), 31.8 GiB RAM,
PostgreSQL 16-alpine in Docker on loopback, server and client on the same machine.

| Request | Median | Max | Payload |
| --- | --- | --- | --- |
| `GET /sessions?state=active` | 24.5 ms | 28.4 ms | 1.8 KiB |
| `GET /sessions` (every session, first page of 50) | 44.4 ms | 45.3 ms | 22.0 KiB |
| `GET /sessions/{id}` | 24.8 ms | 27.8 ms | 0.4 KiB |
| `GET /settings/policy` | 22.6 ms | 25.8 ms | 0.2 KiB |
| `POST /sessions` (start, with its desk check) | 33.6 ms | 39.4 ms | — |
| `POST /sessions/{id}/extend` | 32.1 ms | 33.0 ms | — |
| `POST /sessions/{id}/end` | 38.4 ms | — | — |

**What it found.** Every figure is dominated by a floor of roughly 22 ms that a single-row read
(`/settings/policy`, 0.2 KiB) also pays, so the request path — TLS-less loopback, session lookup, JSON —
costs more here than any query this stage added. The unfiltered board is the only request that scales with
data (50 rows joined to `pcs`, 22 KiB) and it stays inside the 250 ms dashboard budget with room. Starting a
session is the slowest write because it inserts the session, copies the desk check and may raise an alert in
one transaction.

**What it does not measure.** A release build, a venue with thousands of sessions per week, or concurrent
front-desk operators. One client issued the requests, so these are single-request latencies, not throughput.

### 5.11 Security middleware cost (Stage 11)

**Method.** Two ignored unit tests measure the cost this stage adds to every authenticated request. They are
ignored because a timing assertion in the suite fails on a loaded build machine for reasons unrelated to the
code; the command is recorded here instead.

```powershell
cargo test -p krida-server --release --lib -- --ignored --nocapture
```

`catalogue_lookup_cost` calls `catalogue::access_for` on three concrete paths 20 000 times each and divides.
`limiter_decision_cost` calls `ratelimit::RequestLimiter::check` 500 000 times over 64 rotating addresses and
divides. Both run in the release profile in which the server ships.

**Context.** 2026-12-15, Windows 11 x64, **release** build, Intel Xeon E-2146G (6C/12T), 31.8 GiB RAM.
Single-threaded measurement; no concurrent load.

| Operation | Cost | Note |
| --- | --- | --- |
| `catalogue::access_for` — `/api/v1/pcs` | 279 ns | Matches the eleventh entry |
| `catalogue::access_for` — `/api/v1/events` | 788 ns | Matches later in the table |
| `catalogue::access_for` — `/api/v1/sessions/{id}` | 861 ns | Worst case: the last matchable read |
| `RequestLimiter::check` | 122 ns | One mutex acquisition, one refill, one decision |

**What it found.** The two additions together cost under a microsecond on the worst path. For scale, the
same request already pays a SHA-256 digest and a `SELECT` against PostgreSQL for the session (the 22 ms floor
in §5.10 is dominated by exactly those), so the middleware is under 0.01 % of the request. The table is a
linear scan in declaration order; a route declared last costs three times a route declared early, and that is
still measured in hundreds of nanoseconds, which is why no index structure was added.

**What it does not measure.** Contention on the limiter's mutex under real parallelism, or a request mix where
every address is new (the eviction path). Both are correctness-tested; neither was timed.

### 5.12 Fleet load, recovery and soak (Stage 12)

**Method.** The load model in §5.4 is now executable as `krida-agent simulate` (D-055). It runs N real agent
runtimes in one release binary, each with its own data directory, sealed credential, single-use token, machine
name and loopback source address (`127.0.0.1 + i`), with the mock device source toggling one device per agent
on a timer. `scripts/perf/run-load.ps1` samples the server and simulator processes every second for CPU
(`TotalProcessorTime` delta), working set, private bytes and thread count. `scripts/perf/recovery-drill.ps1`
kills the server process or stops the PostgreSQL Docker container mid-run and verifies database row deltas
against the simulator summary. Full numbers, hardware, build profile and caveats are in
[PERFORMANCE.md](PERFORMANCE.md).

**Context.** 2026-12-15, Windows 11 x64, release profile (`opt-level = 3`, thin LTO), Intel Xeon E-2146G
(6C/12T), 31.8 GiB RAM, PostgreSQL 16-alpine in Docker, TLS with the venue CA, loopback single host.

| Run | Result |
| --- | --- |
| 10 / 30 / 50 / 100 agents, mixed events, 30 s each | 10.5 / 31.5 / 52.4 / 100.7 req/s sustained; server peak WS 15.9 → 21.6 MiB; server CPU 4.0 → 27.7 % of one core; 0 failures, 0 duplicates, 0 dropped |
| 100 agents, heartbeats only, 45 s | 200 heartbeats accepted; 5.7 % of one core including 100 enrolments; 21.7 MiB peak WS |
| Server process killed mid-run (20 agents) | 8.3 s outage, 42 failed calls retried, 1 182/1 182 events in DB, 0 unexplained loss |
| PostgreSQL stopped mid-run (20 agents) | 10.3 s outage, 59 failed calls retried, 1 182/1 182 events in DB, 0 unexplained loss |
| Lost acknowledgement (unit) | Outbox retains the batch, replay reports duplicates, batch settles |
| Soak (30 agents, 600 s) | See PERFORMANCE.md §5; no growth or loss recorded in the run |

**What it does not measure (at Stage 12).** A real 100-PC LAN or Wi-Fi; a release-binary fleet
dropped-TCP recovery drill (the protocol boundary is covered in §6.8); a database outage during a
maintenance sweep specifically; the live-channel caps together with agent load (the caps alone are driven
in §6.7); and a full one-hour idle CPU window (the Stage 12 idle window was shorter and is stated with its
actual duration). Post-1.0.0 §40/§6.17 (D-084) later completed the one-hour idle CPU window and
§41/§6.18 (D-085) ran the two-hour mixed + concurrent idle soak; the other limits stand, and a
month-long stability run remains **Not tested**.

**Post-1.0.0 addition (§6.16, D-083).** The simulator's JSON summary, one-line `simulate` output and
`run-load.ps1` result now include the merged per-batch latency distribution recorded by the agent link
(`Totals.batch_latency`: `samples`, `min_ms`, `mean_ms`, `p50_ms`, `p95_ms`, `p99_ms`, `max_ms`), so a
load level reports percentiles in addition to completion/loss counts. The histogram is bounded (about
18 KiB per link), records accepted `api.send_batch` round trips only, and merges per-agent histograms
rather than averaging per-agent percentiles; failed calls remain counted in `failures`.

---

## 6. CI gates

| Gate | Command | Required |
| --- | --- | --- |
| Format | `cargo fmt --all -- --check` | yes |
| Lint | `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` | yes |
| Test | `cargo test --workspace --features krida-server/integration` | yes |
| Build | `cargo build --workspace --release` | yes |
| Advisories | `cargo audit` | yes |
| Dependency policy | `cargo deny check` | yes — **Passed** since Stage 13 (CDLA allow-listed, D-059); since post-1.0.0 §36 `deny.toml` has no advisory ignores, `cargo audit` exits 0 with 0 vulnerabilities and 0 warnings, and `cargo deny check` passes (D-080) |
| Packaging / deployment (Windows, manual) | `scripts/package/build-agent-msi.ps1`, `scripts/package/test-agent-msi.ps1`, `scripts/deploy/test-server-deployment.ps1`, `scripts/deploy/verify-ports.ps1`, backup/restore scripts | outside `cargo test`; require elevation and a clean host; run manually on the reference Windows host (Stage 13 evidence in `PROJECT_STATUS.md` §15) |
| Frontend typecheck | `pnpm typecheck` | from S07 — **implemented** |
| Frontend lint | `pnpm lint` | from S07 — **implemented** |
| Frontend unit tests | `pnpm test` (Jest 30 + SWC + Testing Library) | from S07 — **implemented**; toolchain migrated from Vitest by D-091 |
| Frontend build | `pnpm build` (Webpack 5 production) | from S07 — **implemented**; toolchain migrated from Vite by D-091 |
| Bundle budget | `pnpm bundle:check` | from S07 — **implemented**, fails above 256 KiB JS / 20 KiB CSS / 196 KiB entry, gzipped (ceilings raised for the Webpack + shadcn/ui toolchain in D-091, `web/scripts/check-bundle.mjs`) |
| Integration DB | `KRIDA_TEST_DATABASE_URL` set, `integration` feature enabled, PostgreSQL service container | from S04 — **implemented**, and the suite silently skips without the variable |

Windows and Linux runners both execute the portable crates. The full workspace runs on Windows, because that is the product target and a Linux-only signal is not evidence about Windows.

### 6.1 Dashboard accessibility and keyboard audit (post-1.0.0)

**Method.** Build the dashboard (`pnpm build`), point a release `krida-server.exe` at a scratch
PostgreSQL database, scratch venue PKI and `KRIDA_WEB_DIR` on loopback TLS, and seed demo data through
the product's HTTP API (`docs/DEMO_ENVIRONMENT.md`). Drive headless Chrome over CDP with a scratch
Node script, injecting `web/node_modules/axe-core/axe.min.js` into each page state and running axe
against the configured WCAG 2.0/2.1 A/AA, WCAG 2.2 AA and best-practice rule tags. Record violations,
incomplete checks, runtime console errors and screenshots.

**States covered.** 17 axe runs: login dark/light/390 px mobile, overview dark, alerts, alert detail,
sessions, fleet, PC detail, inventory, register dialog, events, audit, settings, overview light,
overview mobile and mobile navigation. Desktop viewport 1440 × 900 (PC detail 1440 × 1060); mobile
390 × 844 at 2x. A separate CDP keyboard harness checks the skip link, theme toggle and persistence,
account menu keyboard behaviour, controlled-dialog focus return, focus rings, reduced motion, the
mobile drawer modal/focus trap/Escape, and the login landmark (18 checks).

**Result (2026-12-16).** 0 axe violations across all 17 states, 1-2 incomplete checks per state
(manual-review items, not failures), 0 unexpected console errors (4 unauthenticated `/api/v1/auth/me`
401 probes on the login screen are expected), and 18/18 keyboard/focus checks passed. Evidence is
summarised in `README.md` and `PROJECT_STATUS.md` §22; the scratch reports remain outside the
repository.

**Limitations.** The harness is manual and was not promoted to a CI job. Only Chromium (Chrome) was
available; Firefox/WebKit and screen readers (NVDA/TalkBack) remain **Not tested**. axe-core catches
only a subset of WCAG failures, so these results do not replace manual assistive-technology testing.

### 6.2 Dashboard administration and password-change browser check (post-1.0.0)

**Method.** Build the dashboard (`pnpm build`), bootstrap an owner on a fresh scratch PostgreSQL database,
start `target/debug/krida-server.exe` with the scratch venue PKI and `KRIDA_WEB_DIR=web/dist` on loopback
TLS, then drive headless Chrome over CDP with a scratch Node script outside the repository. The script
exercises the real UI against the real server: operator creation with an upper-case email, duplicate-email
refusal, deactivation confirmation and live-session revocation, one-time enrolment-token reveal and DOM
discard, password change with a wrong current password and then a valid one, verification that the old
password stops working, the new one signs in, another session is revoked while the calling session
remains valid, and the audit trail contains `user.create`, `user.deactivate`,
`enrollment_token.create` and `user.password_change`. It runs axe-core on each new page/dialog state and
the mobile 390 × 844 layout, records CSP `securitypolicyviolation` events, and fails on unexpected
console/runtime errors.

**Result (2026-12-16).** 35 of 35 checks passed. axe-core reported 0 violations with 1-2 incomplete
manual-review items on each of 6 new states (administration desktop, new operator dialog, new enrolment
token dialog, token reveal dialog, change password dialog, administration mobile); 0 CSP violations and
0 unexpected runtime/console/log errors (the deliberate duplicate-email `409` and wrong-current-password
`400` refusals, plus the unauthenticated `/api/v1/auth/me` probe, are classified as expected). A separate
no-axe CSP probe checked `/administration`, its dialogs, `/settings` and `/inventory` with 0
`securitypolicyviolation` events after Zod was set `jitless`. Evidence is summarised in
`PROJECT_STATUS.md` §24; the scratch script and report remain outside the repository.

**Limitations.** Chromium only; the harness is manual and not checked in; the server under test was the
debug build serving the production dashboard bundle. A wrong-current-password attempt was tested once and
verified; the full `429` lockout path is covered by server tests, not by repeatedly timing out the browser
harness.

### 6.3 Server-driven credential expiry protocol (post-1.0.0)

**Method.** Three layers, each proving a different claim:

1. **Server boundary and config (unit).** `auth::tests::credential_expiry_triggers_at_the_ceiling_and_not_before`
   compares one second before the ceiling, exactly at the ceiling and a server clock behind the issue time;
   `config` tests the default (1440 h), a configured value (24 h) and rejection of `0`, `8761` and
   non-numeric values; `error::tests::an_expired_agent_credential_maps_to_a_distinct_401_code` pins the
   `credential_expired` envelope.
2. **Agent reaction (unit).** `transport` tests classify the code against revoked/unknown 401s and prove
   `CredentialExpired` is not re-enrolment-triggering; `link::tests::a_server_expired_credential_is_rotated_instead_of_rejected`
   starts with a stored credential, answers the first heartbeat with `CredentialExpired`, asserts the file
   survives and the link stays `Online`, then polls after the one-second pause and asserts the replacement
   secret is on disk and counted.
3. **Real HTTP + PostgreSQL (integration).** `an_expired_agent_credential_is_refused_except_for_rotation`
   enrols a PC, records `last_seen_at`, backdates `pcs.enrolled_at` by 61 days in the test schema, and
   asserts heartbeat and ingest both answer `401` with `code: credential_expired` while `last_seen_at` is
   unchanged; rotation succeeds with the expired credential; the replaced credential then answers plain
   `unauthorized`; and the fresh credential heartbeats successfully even though `enrolled_at` remains old,
   proving the issue time comes from `credential_rotated_at`. The revocation integration test separately
   proves a revoked credential cannot rotate. The test uses the harness's configured 60-day ceiling, so
   the boundary is exercised against the real extractor and SQL query, not a mock.

**Limitations.** The smoke harness still exercises agent-initiated file-age rotation and does not restart a
pre-expiry agent against a changed server ceiling; the server expiry path is covered by the unit and
integration layers above, not by a physical service restart. Clock skew is tested as a pure function plus
the server-timestamp SQL lookup, not by changing the host clock.

### 6.4 Outbox compaction protocol (post-1.0.0)

**Method.** Three unit tests pin the storage behaviour and the runtime schedule:

1. **Reclaim and preserve.** `outbox::tests::compaction_reclaims_space_after_acknowledgement_and_keeps_remaining_events`
   opens a temporary `redb` outbox, enqueues 32 events carrying a 48 000-byte device name to push the
   file above the 4 MiB check floor, and asserts `compact_if_needed()` returns `None` while the file is
   mostly live. It acknowledges the first 31 events, asserts the sparse file is compacted with
   `report.compacted`, `after_bytes < before_bytes / 2` and `after_bytes < 4 MiB`, checks the surviving
   event and the next sequence number, and reopens the database to prove the remaining queue and sequence
   continuity survive compaction.
2. **Skip small files.** `outbox::tests::compaction_does_nothing_for_a_small_outbox` enqueues one event
   and asserts `compact_if_needed()` returns `None` with the event still present, so the startup check
   does not rewrite `redb`'s fixed layout.
3. **Runtime schedule.** `service::tests::the_runtime_compacts_a_sparse_outbox_on_its_first_tick` prepares
   a grown, drained outbox, opens `Runtime`, asserts the first tick increments `Counters::compactions`
   and shrinks the file by more than half while preserving the remaining event and the startup event,
   then asserts a second tick one second later does not compact again because the hourly timer is not
   due.

**Limitations.** The tests run on the debug build and a temporary file, not at the full 50 000-event cap;
the threshold is based on `redb`'s reported stored and fragmented bytes plus a 4 MiB minimum file size.
Compaction pause at cap and behaviour on a real venue disk are **Not tested**. The existing
`outbox_write_throughput` ignored measurement remains the reference for write cost and on-disk bytes per
event.

### 6.5 Concurrency protocol (post-1.0.0)

**Method.** Three real-PostgreSQL HTTP integration tests drive the races deterministically rather than
hoping two requests overlap. Each holds a database lock in a blocker transaction, starts two HTTP
requests, waits until PostgreSQL reports both requests blocked on the expected statement, then releases
the lock.

1. **Asset assignment.** `concurrent_assignments_of_one_peripheral_are_serialised` enrols two PCs,
   registers one peripheral and locks its `assets` row with `SELECT … FOR UPDATE`. It spawns two
   `POST /api/v1/inventory/{id}/assign` requests, polls `pg_stat_activity` through a separate pooled
   connection until two sessions are in `wait_event_type = 'Lock'` with
   `FROM assets WHERE id = $1 FOR UPDATE` (10 s bound), commits the blocker, and asserts both requests
   return `200`, the stored `pc_id` belongs to one of the two PCs, and the two `asset.assign` audit rows
   have transitions `(null → first)` and `(first → second)` sorted as a set. The lock serialises the
   transactions and the second audit entry must name the first operator's PC as `previous_pc_id`.
2. **Session start.** `concurrent_session_starts_on_one_pc_leave_one_active_session` enrols one PC and
   holds `LOCK TABLE customer_sessions IN SHARE MODE`. It spawns two `POST /api/v1/sessions` requests,
   observes two blocked `INSERT INTO customer_sessions` sessions (10 s bound), commits the blocker, and
   asserts exactly one `200` and one `409` with `code = "session_active"`; the active session list has
   total `1` with the winner's id and customer; one row has `ended_at IS NULL`; and exactly one
   `session.start` audit row exists for the winner.
3. **Session end.** `concurrent_session_ends_leave_one_winner_and_one_audit_entry` enrols one PC,
   registers and attaches one keyboard, signs in two technicians, starts a session, and locks its
   `customer_sessions` row with `SELECT id ... FOR UPDATE`. It spawns two `POST /api/v1/sessions/{id}/end`
   requests with different reasons and notes, observes two blocked `UPDATE customer_sessions` sessions
   (10 s bound), commits the blocker, and asserts one `200` and one `409` with `code = "session_ended"`.
   The stored `end_reason`, `end_note` and `ended_by` belong to the winner; exactly one `session.end`
   audit row carries the winner's actor, reason and note; `session_equipment` holds the single `verified`
   desk snapshot; and the active-session list reports total `0`.

The wait helper (`wait_for_blocked_requests`) uses its own pool connection rather than the blocker's
transaction so the observation sees the request connections. Tests skip with the standard printed message
when `KRIDA_TEST_DATABASE_URL` is absent.

**Limitations.** All three races are driven through the HTTP router and PostgreSQL on loopback, not
through two real browser sessions or a multi-machine deployment. The tests rely on PostgreSQL exposing
`pg_stat_activity` to the test role; a server whose test role cannot inspect other sessions would need
the observation query changed to `pg_locks`.

### 6.6 Fleet-change live delivery protocol (post-1.0.0)

**Method.** `fleet_changes_reach_a_subscribed_dashboard_socket` in `crates/krida-server/tests/http.rs`
opens a real ticketed WebSocket against the router on an ephemeral loopback port and consumes the
server's `hello` frame before changing anything. It then drives the product's HTTP API and asserts the
exact JSON frame that arrives next on that same socket:

1. **Asset registration and assignment.** `POST /api/v1/inventory` is followed by
   `{"type":"fleet.changed","scope":"assets"}`, and a second frame with the same scope arrives after
   `POST /api/v1/inventory/{id}/assign`.
2. **Refused mutation.** A duplicate-serial `POST /api/v1/inventory` returns `409 serial_taken` and must
   publish nothing. Its HTTP response is awaited before the next mutation, so a leaked frame would be
   read as the next message and fail the assertion expecting `sessions`.
3. **Session start.** `POST /api/v1/sessions` on a PC without registered equipment arrives as
   `{"type":"fleet.changed","scope":"sessions"}` with no incidental desk-alert frame ahead of it.
4. **Policy and revocation.** `PATCH /api/v1/settings/policy` arrives with scope `settings`, and
   `POST /api/v1/pcs/{id}/revoke` arrives with scope `pcs`.

`next_message` bounds each frame wait at five seconds, so a missing publish fails rather than hanging.
The client's `liveMessageSchema` parse is already pinned by `web/src/lib/api/live.test.ts`; this test
covers the server delivery half through the real socket, router and database.

**Limitations.** This is a server-side socket test, not a second browser tab: it does not observe React
Query cache invalidation in a live UI. The channel's 64-socket and 1 024-ticket caps are driven separately
in §6.7.

### 6.7 Live-channel capacity protocol (post-1.0.0)

**Method.** Two real-PostgreSQL HTTP integration tests in `crates/krida-server/tests/http.rs` drive the
configured bounds through the product router and real WebSocket upgrades on an ephemeral loopback port.

1. **Ticket cap at 1 024.** `the_live_ticket_cap_is_enforced_and_released` seeds 1 023 tickets directly
   through `state.live.issue_ticket` inside one 30-second TTL window, then sends four concurrent
   `POST /api/v1/auth/ws-ticket` requests for the last slot. Exactly one returns `200` with a 64-hex
   ticket and the other three return `503` with `code = "live_ticket_capacity"`; a further request is
   also `503`. It redeems the admitted ticket on a real socket and consumes `hello`; replaying that
   ticket while the store is still saturated returns `401`, a fresh issuance then succeeds because the
   redemption freed one slot, and the next issuance is `503` again. The socket is closed and
   `connection_count` is observed returning to zero.
2. **Socket cap at 64.** `the_live_socket_cap_is_enforced_and_released` issues a ticket per socket,
   opens 64 real WebSocket connections, consumes each `hello`, and asserts `connection_count() == 64`.
   Four tickets are issued and four concurrent handshakes are attempted; all four are refused with
   `503` and `code = "live_at_capacity"`, and the count stays 64. A policy update then delivers the
   exact `{"type":"fleet.changed","scope":"settings"}` frame to every one of the 64 sockets, proving
   they are subscribed and not merely counted. Closing one socket is observed releasing its permit
   (`connection_count() == 63`); a fresh ticket opens a replacement, and closing all sockets returns
   the count to zero.

The permit-release helper polls `LiveHub::connection_count()` every 10 ms with a five-second timeout,
so a missing release or a leaked permit fails rather than hanging. Each frame read is bounded by the
five-second `next_message` timeout.

**Limitations.** The tests run on a debug build over loopback against server-side clients, not a browser.
They drive the bounds themselves, not simultaneously with simulated agent ingestion; sustained churn
beyond one close-and-replace cycle was not measured, and latency under a full channel was not timed.
An over-cap handshake still consumes its single-use ticket by design, so the client must request a new
ticket after a `live_at_capacity` refusal.

### 6.8 Dropped TCP and live-ticket reconnect protocol (post-1.0.0)

**Method.** Three layers, each proving a different boundary:

1. **Agent transport and scheduler over real TCP.**
   `crates/krida-agent/tests/dropped_tcp.rs::a_dropped_tcp_connection_is_retried_and_queued_events_are_delivered_once`
   binds a loopback `TcpListener`, builds the real blocking `Transport` and `Link` with a sealed test
   credential, and enqueues two events. It polls once while the listener accepts the connection, reads
   the complete `POST /api/v1/agent/events` request with its bearer credential, and shuts the connection
   down before any response byte. It asserts the poll failed, both events remain in the outbox, the
   failure counter is 1, no retry happens inside the backoff window (100 ms later), and a poll at +10 s
   delivers the same two events once: `batch_delivered`, two events, zero duplicates, empty outbox, one
   batch, two events and one failure recorded. The temporary CA PEM required by `Transport::new` is
   generated with the `rcgen` dev-dependency; because the URL is loopback `http://`, TLS is not
   negotiated.
2. **Server live socket and ticket redemption against real PostgreSQL.**
   `a_dropped_live_tcp_connection_frees_its_permit_and_a_fresh_ticket_reconnects` opens a ticketed
   WebSocket through the real router, consumes `hello`, drops the TCP stream without a WebSocket close
   frame, and waits for `connection_count()` to return to zero while the server remains healthy.
   Replaying the old ticket answers `401`, `GET /healthz` answers `200`, and a fresh ticket opens a
   replacement that consumes `hello` and receives `{"type":"fleet.changed","scope":"settings"}` after a
   policy update. `concurrent_redemptions_of_one_live_ticket_admit_exactly_one_socket` races four
   handshakes presenting the same ticket on a multi-thread runtime: exactly one upgrades and consumes
   `hello`, three receive `401`, the count is 1, a later replay receives `401`, and closing the winner
   returns the count to zero.
3. **Dashboard client reconnect during ticket fetch.** `web/src/lib/ws/client.test.ts` drives
   `LiveClient` with a fake socket and a deferred ticket promise. A handshake that drops before `open`
   fetches a fresh ticket on the next attempt; a ticket fetch that resolves or rejects after `stop()`
   followed by `start()` is ignored, so it neither opens a second socket nor reports an error or
   schedules a retry. The production fix adds a start/stop generation checked after every await and
   inside every socket callback and retry timer.

**Limitations.** The agent test uses a plain-HTTP loopback listener rather than the release KRIDA server
over TLS; the server tests run on the debug build against the in-process router; the client tests use a
fake socket rather than a browser. A release-binary, multi-agent dropped-TCP drill with database row
deltas remains **Not tested** (`PERFORMANCE.md` §7).

### 6.9 Export cap and truncation marker protocol (post-1.0.0)

**Method.** A real-PostgreSQL HTTP test,
`an_export_past_the_cap_stops_at_the_limit_and_marks_the_file_truncated`, exercises both export routes
through the product router. It enrols a PC, inserts 20 001 matching `device_events` rows for that PC
with one SQL `generate_series` statement, and requests `/api/v1/events/export?pc_id=...` with an owner
session. It asserts `text/csv` 200, the unchanged header, exactly 20 000 data rows plus one final
`# TRUNCATED,` marker row with six columns, and the newest `events.export` audit entry recording
`rows = 20000` and `truncated = true`. It then inserts 20 001 `audit_log` rows with action
`export.cap-test` (insert only, because the table is append-only), requests
`/api/v1/audit/export?action=export.cap-test`, asserts the unchanged seven-column header, 20 000 data
rows plus the seven-column marker row, and the `audit.export` audit record. The existing small-export
test confirms a complete file has exactly header plus rows and no marker. A unit test checks the marker
shape for six and seven columns.

**Limitations.** The test runs on a debug build over loopback and triggers truncation with synthetic
rows; latency at the 20 000-row cap under concurrent load was not measured (the earlier 2 000-row
export was 231 ms on debug). It proves the server-side CSV; no browser download of a truncated file was
driven.

### 6.10 Session-scoped alert severity protocol (post-1.0.0)

**Method.** Four layers, using the real rule rows and schema where the boundary matters:

1. **Core defaults.** `krida-core` unit tests `theft_class_alerts_are_critical_in_session_and_lower_outside`
   and `every_kind_has_an_in_session_default` pin that `peripheral_removed` is `warning` outside a
   session and `critical` during one, that the remaining kinds have both defaults, and that both codes
   parse back to a severity.
2. **Migration backfill.** `session_severity_migration_updates_untouched_seeds_and_keeps_calibrated_rules`
   in `crates/krida-server/tests/migrations.rs` creates an isolated schema with the pre-0009
   `alert_rules` shape, inserts untouched seeds plus an operator-calibrated rule and a non-seed value
   with `updated_by` NULL, applies `migrations/0009_session_alert_severity.sql` with `raw_sql`, and
   asserts the new defaults, the preserved calibrated values and that the `CHECK` constraint rejects
   an invalid severity.
3. **Engine context and linked session.** `severity_follows_whether_a_customer_session_is_live_and_links_the_alert`
   in `crates/krida-server/tests/engine.rs` enrols a rented PC and an idle PC, starts a live session on
   one, detaches both mice and runs a real sweep. It asserts the rented PC's alert is `critical` with
   `session_id` set to the live session, the idle PC's alert is `warning` with `session_id` NULL, and
   the `alert.created` audit metadata records the chosen severity and session. The rule's verification
   and cooldown are shortened through the store while both severities remain at the seeded defaults.
4. **Session layer, HTTP and dashboard contract.**
   `session_alerts_use_the_in_session_severity` in `crates/krida-server/tests/http.rs` changes
   `session_equipment_missing` to a different in-session severity through `PATCH /alert-rules`, runs a
   real session start/end with missing equipment and asserts the shortfall alert uses the in-session
   value. `alert_rules_are_data_and_changing_one_needs_settings_permission` asserts both fields,
   default values, persistence, rejection of an invalid `session_severity` and both audit fields. On
   the dashboard, `schemas.test.ts`, `client.test.ts` and `RuleDialog.test.tsx` assert the required
   fields, the PATCH body and the dialog showing/editing both contexts.

**Limitations.** The engine test uses the debug build, loopback and real PostgreSQL through the
in-process sweep; it does not exercise a physical PC or a session boundary race (a session starting or
ending between the condition check and alert insertion). The migration test applies 0009 to a minimal
legacy table, not to a populated production-sized dump. The dialog test uses a mocked API client; no
browser was driven to check the widened settings table.

### 6.11 Cross-signed venue CA rollover protocol (post-1.0.0)

**Method.** `crates/krida-server/src/pki.rs` (`#[cfg(test)] mod tests`) runs 17 unit tests that generate
real keys and certificates in temporary directories. The rollover and retirement tests start a real
`axum_server` rustls listener on an ephemeral loopback port with the generated `server.pem`/`server.key`
and perform blocking HTTPS requests with `reqwest` clients pinned through `tls_certs_only` to a single
root CA.

1. **Overlap handshake.** `rollover_keeps_old_root_trust_while_new_root_also_validates` runs `rotate_ca`
   over a generated PKI, checks the old/new fingerprints, single `venue-ca-cross.pem`, two-certificate
   `server.pem`, then gets `200 /healthz` using a client pinned to the old root and another pinned to the
   new root. A client pinned to an unrelated generated CA fails the handshake.
2. **Leaf renewal during overlap.** `rotating_the_server_during_a_rollover_preserves_both_roots` runs
   `rotate_server` while the rollover is active, asserts the CA and cross files are unchanged,
   `server.pem` still has two certificates and the second equals `venue-ca-cross.pem`, and both pins get
   `200`.
3. **Retirement and refusal.** `retiring_the_rollover_removes_old_root_trust_and_keeps_new_root` runs
   `retire_ca`, asserts `server.pem` is leaf-only and `venue-ca-cross.pem` is gone, a new-root client gets
   `200`, and an old-root client fails. `retire_recovers_when_the_server_chain_is_already_leaf_only` and
   `a_second_ca_rotation_is_refused_until_the_first_is_retired` cover partial-retirement recovery and the
   refusal to rotate twice before retirement.
4. **Negative state and atomic staging.**
   `rollover_refuses_a_ca_key_that_does_not_match_the_certificate`,
   `recovery_helpers_refuse_malformed_or_mismatched_rollover_state`,
   `retire_refuses_a_server_chain_with_an_unknown_intermediate` and `ca_commands_refuse_missing_state`
   assert refusal without modifying existing CA/server material. `failed_staging_leaves_existing_files_untouched`
   makes the second staged file fail and asserts the existing target is untouched and no temporary files
   remain. Existing tests cover generation, fingerprinting and ordinary `rotate-server`.

**Limitations.** Tests run on the debug build over loopback with synthetic keys and certificates; they
prove the protocol and rustls/webpki chain validation, not a multi-machine venue LAN, physical agent
distribution, browser trust-store behaviour or elevated service ACL re-grant. The installed service
lifecycle for `rotate-ca`/`retire-ca` was **Blocked** in this unprivileged session; see
`PROJECT_STATUS.md` §34.

### 6.12 sqlx 0.9.1 dependency upgrade verification (post-1.0.0)

**Method.** The server's `sqlx` dependency moved from 0.8.6 to 0.9.1 with the renamed runtime/TLS
features (`runtime-tokio`, `tls-rustls-ring-webpki`), and the workspace MSRV moved from 1.88 to 1.94
to match sqlx's declared requirement. Because sqlx 0.9 refuses an owned `String` where a
`SqlSafeStr` is expected, every statement assembled from static fragments in
`crates/krida-server/src/store.rs` (15 call sites: select lists, shared predicates and an `ORDER BY`
tail selected by a closed enum) and the schema create/drop helpers in `tests/engine.rs`,
`tests/http.rs` and `tests/migrations.rs` wraps the assembled text in `sqlx::AssertSqlSafe`. Module
documentation records the audit: every fragment is a static string or a generated test schema name,
and every caller value remains a bind parameter.

1. **Compile and lint boundary.** `cargo check --workspace --all-targets --features
   krida-server/integration` and clippy with `-D warnings` confirm the sqlx 0.9 API, feature set and
   `AssertSqlSafe` call sites.
2. **Dependency state.** `Cargo.lock` is regenerated; `libsqlite3-sys` resolves to 0.40.0, `rsa` is
   absent, and `cargo tree -i libsqlite3-sys` / `-i rsa` find neither in the built graph.
   `cargo audit` exits 0 with 0 vulnerabilities and the one allowed `chrono` unmaintained warning;
   `cargo deny check` exits 0.
3. **Database behaviour.** The full workspace test suite runs against the PostgreSQL 16 Docker
   container with `KRIDA_TEST_DATABASE_URL`, covering migrations, the alert engine, HTTP routes,
   security scans and the server unit tests (433 passed, 0 failed, 3 ignored at this scope).
4. **Argon2 randomness.** `argon2` explicitly enables its `std` feature so `SaltString::generate`
   with `OsRng` does not depend on transitive feature unification after sqlx's cryptographic
   dependency update; password hashing and login tests exercise it.

**Limitations.** The database tests still run against PostgreSQL in Docker over loopback, not a
native PostgreSQL server; no load/performance run was repeated for the dependency upgrade, and the
existing ignored measurement tests remain ignored. The advisory database state is a snapshot at the
gate run; a later advisory needs a new audit.

### 6.13 `chrono` to `time` timestamp migration protocol (post-1.0.0)

**Method.** Replace the workspace timestamp crate with `time` 0.3.55 while preserving the wire
format and database instant semantics. `crates/krida-core/src/timestamp.rs` unit tests pin the
formatting and parsing contract: whole seconds, millisecond/microsecond/nanosecond `AutoSi`
precision, explicit non-UTC offsets normalised to `Z`, invalid input rejection, compact export
filename stamps, elapsed helpers floored at zero when the clock steps backwards, and required and
optional serde fields round-tripping through RFC 3339. The existing engine, HTTP, agent and
release suites are then run unchanged against PostgreSQL 16 with `KRIDA_TEST_DATABASE_URL`,
covering cursor pagination, CSV export, health samples, session timestamps, certificate date
windows and agent scheduling.

1. **Format and serde parity.** `timestamp::format` emits UTC RFC 3339 with 0, 3, 6 or 9 fractional
   digits, and every JSON, CSV and cursor path uses it (including raw `json!` values); the library
   tests assert the bytes, and the HTTP tests assert existing event/export/session contracts.
2. **Dependency closure.** `Cargo.lock` and `scripts/e2e/agent/Cargo.lock` contain no `chrono`;
   `cargo tree -i chrono --target all --edges all` reports no matching package, `cargo audit` exits
   0 with 0 vulnerabilities and 0 warnings, `deny.toml` sets `ignore = []`, and
   `cargo deny check` reports `advisories ok, bans ok, licenses ok, sources ok`.
3. **Compile and regression.** `cargo check --workspace --all-targets --features
   krida-server/integration`, `cargo clippy --workspace --all-targets --features
   krida-server/integration -- -D warnings`, the full workspace test suite (442 passed, 0 failed,
   3 ignored), release build, `scripts/e2e/agent` locked check, release script suite and web gate
   all pass.
4. **Database and wire compatibility.** No migration or SQL type changes are introduced; the
   PostgreSQL `timestamptz` columns continue to bind `OffsetDateTime`, and the engine/HTTP suites
   verify stored and returned instants against real PostgreSQL rows.

**Limitations.** The migration is verified on the debug test build and the release build compiles
cleanly, but no performance claim is made because no request hot path or query shape changed. The
wire format remains a hand-written helper whose tests are the contract; PostgreSQL tests still use
the Docker container over loopback. `cargo audit` and the advisory count are a snapshot of the gate
run; the existing ignored measurement tests remain ignored.

### 6.14 Inventory bulk import and export verification (post-1.0.0)

**Method.** The asset register gained a filtered CSV export, a header-only template and an atomic CSV
import (D-081). The parser and validators live in `crates/krida-server/src/inventory_csv.rs` and share
the register's field rules; the transaction and audit write live in `crates/krida-server/src/assets.rs`;
the HTTP surface and `CsvBody` extractor live in `crates/krida-server/src/routes/assets.rs` and
`extract.rs`.

1. **Parser and validator unit tests.** `inventory_csv` tests cover RFC 4180 quoting, doubled quotes,
   embedded commas and line breaks, BOM and CRLF handling, blank-row skipping and logical row numbers,
   header trimming/case-folding, unknown/duplicate/blank/missing headers, wrong column counts, stray
   quotes, NULs, the 1 000-row boundary (`1 000` accepted, `1 001` refused with `too_many_rows`),
   shared label/category/serial/notes rules, placeholder serial rejection, case-insensitive duplicate
   serials inside one file and aggregation of row-numbered problems with the 20-problem display cap.
   `extract` tests cover `text/csv` with parameters, missing/wrong content type, non-UTF-8 bytes and
   the raw-byte pass-through.
2. **HTTP export tests.** `the_inventory_export_matches_the_filters_and_defuses_formula_cells` creates
   assigned, unassigned and retired units, asserts `export_limit = 20000` on the list envelope, checks
   the 8-column header, filename, filtering, sort-independent full export, ignored paging (`limit=1`),
   formula guarding for hostile labels/notes and RFC 4180 escaping, both `assets.export` audit records
   with their filter metadata, `invalid_sort`, and the permission split (Viewer/Technician `403`,
   Manager `200`). `an_inventory_export_past_the_cap_is_marked_truncated` seeds 20 001 units directly
   in PostgreSQL and asserts 20 000 rows plus an 8-column `# TRUNCATED` row and the audit's
   `rows = 20000`, `truncated = true`.
3. **HTTP import tests.** `inventory_import_is_validated_atomic_and_permission_gated` covers the
   template permission and exact header, Viewer refusal, wrong/missing content type, invalid UTF-8,
   malformed CSV with row number, unknown header, header-only file and 1 001 rows; then a valid file
   with BOM, CRLF, a quoted comma label, a multiline note, blank rows, mixed-case serial and PC names
   and an optional-column row, asserting counts, stored rows, `in_stock` state, operator attribution and
   one `assets.import` audit. It then feeds six invalid batches (unknown PC, ambiguous duplicate PC
   name, live serial collision, duplicate serial in file, row validation error mixed with a valid row,
   later-row PC error) and asserts the asset count and latest import audit id do not move. Finally it
   retires a unit, imports a replacement with the same serial in a different case and asserts both rows
   remain. The route catalogue test pins static-path precedence over `/inventory/{id}`, and the
   whole-route access matrix reaches the import handler for permitted roles.
4. **Dashboard tests.** `schemas.test.ts` pins the list envelope's `export_limit` and the import result
   shape; `contract.test.ts` pins the import endpoint contract, the export path's filter parameters
   (dropping `limit`/`offset`) and the template path; `client.test.ts` asserts the raw CSV body is sent
   unchanged as `text/csv` and a row error reaches the dialog; `ImportDialog.test.tsx` drives file
   selection, upload, success close, server error display and rejection of invalid UTF-8 bytes.
   `pnpm typecheck`, `lint`, `test`, `build` and `bundle:check` run against the final tree.

**Limitations.** Integration tests run on the debug build against PostgreSQL 16 in Docker over
loopback. No browser-driven import or export download was run in this scope; the dialog tests use a
mocked API client and jsdom. The 20 000-row export latency under concurrent load and large-file UI
responsiveness remain **Not tested**. The import parser caps input at 1 000 rows and 512 KiB by product
design; bulk migration beyond that is not supported.

### 6.15 Batch event ingestion transaction verification (post-1.0.0)

**Method.** `POST /api/v1/agent/events` now persists a validated batch with
`store::ingest_event_batch` in one transaction (D-082): liveness is updated once, device state is
collapsed in Rust by stable key (last snapshot wins; `saw_present` preserves the clear-then-disconnect
reset of `absent_since`) and written with one `jsonb_to_recordset` upsert ordered by stable key, unique
event identifiers are inserted set-based with `ON CONFLICT (id) DO NOTHING RETURNING id` ordered by id,
and `alerts::on_event` runs after commit only for stored events in request order. The handler still
validates the protocol version, batch size, per-event shape and foreign `pc_id` before opening the
transaction.

1. **Device state and payloads.** `ingested_batches_apply_device_state_like_sequential_events` sends
   connect/disconnect/system events for one device and asserts last snapshot wins, `first_seen` is
   preserved, a repeated disconnect keeps `absent_since`, a connect clears it, a connect followed by a
   disconnect in one batch starts a fresh absence window, a new device that arrives and leaves in one
   batch ends absent with one row per stable key, stored payloads equal the request events and system
   events carry no device link.
2. **Idempotency and boundaries.** `duplicate_identifiers_in_one_batch_store_once_and_count_as_duplicates`
   asserts the first occurrence is the stored evidence, device state reflects every occurrence, the
   response reports `accepted: 1, duplicates: 1`, and replaying the batch writes nothing.
   `invalid_foreign_protocol_and_oversized_batches_write_nothing` sends one malformed event, a foreign
   `pc_id`, protocol version 2 and 201 events after seeding stale liveness: each is refused `400`/`403`
   with event/device counts at zero and `last_seen_at` unchanged; a valid empty batch is accepted and
   refreshes liveness once. `concurrent_batches_for_one_pc_store_each_event_once` races two overlapping
   three-event batches in opposite order: both answer `200`, `accepted` sums to 3, `duplicates` sums to
   3, and exactly 3 events and 2 devices are stored.
3. **Atomicity.** `a_database_failure_rolls_back_the_whole_batch_and_retry_succeeds` installs a
   `BEFORE INSERT` trigger that raises on the second event ID, posts a two-event batch, asserts `500
   internal_error` and that events, devices and `last_seen_at` are all unchanged; after dropping the
   trigger the same batch retries to `200 accepted: 2` with one device and refreshed liveness.
4. **Alert semantics.** `batch_alerts_cover_only_stored_events_and_do_not_repeat_on_replay` asserts a
   duplicate identifier in a batch raises one alert for the stored event, replay raises none, and three
   disconnects of one protected keyboard in one batch raise one `repeated_removals` alert whose evidence
   is the **first** disconnect in request order and whose detail counts all three committed
   disconnects; replay keeps one alert. This differs from the old per-event loop, where the third event
   was the evidence, and is the chosen post-commit semantics: rules see the whole committed batch.
5. **Performance measurement.** The ignored `tests/ingest_measurement.rs` creates a scratch schema per
   scenario, drives the real router in-process over loopback (`tower::ServiceExt::oneshot`) with real
   session/agent authentication, and times five 200-event HTTP batches per scenario. Run with
   `KRIDA_TEST_DATABASE_URL=... cargo test -p krida-server --features integration --test ingest_measurement -- --ignored --nocapture`.
   Baseline was the previous sequential handler measured with the same method before the change; post
   is the final tree. All on the debug test profile, Windows 11 x64, Intel Xeon E-2146G, 31.8 GiB RAM,
   PostgreSQL 16 in Docker on loopback.

| Scenario (5 × 200-event batches) | Baseline median | Post median | Post max | Post ms/event |
| --- | --- | --- | --- | --- |
| `disconnect-burst` (one keyboard, 200 disconnects) | 3 020 ms (15.10 ms/event) | 313 ms | 330 ms | 1.57 |
| `toggle-burst` (one keyboard, alternating connect/disconnect) | 3 112 ms (15.56 ms/event) | 445 ms | 466 ms | 2.23 |
| `storage-connect-burst` (one storage device, 200 connects) | 2 648 ms (13.24 ms/event) | 50 ms | 73 ms | 0.25 |

**Limitations.** The measurement uses the debug test profile, an in-process router and loopback
PostgreSQL in Docker; it excludes TLS, a real network socket and Stage 12 fleet concurrency, and the
release-build figure is unmeasured. The alertable bursts still pay a per-stored-event alert path after
commit (count query, cooldown and rule evaluation), which is why they remain several times slower than
the storage-connect burst that exits alert evaluation early; batching alert evaluation was not in this
scope. The old Stage 05 smoke range (16–508 ms per answered batch) was not re-run under its original
TLS/smoke conditions; post-1.0.0 §39 (D-083, §6.16) later measured the per-batch latency distribution on
the release TLS loopback path, closing that §19 item. The added measurement test is a fourth ignored test
(joining the two server unit measurement tests and one agent test); the database tests remain
Docker/libpq integration tests over loopback, with no migration and no wire-format change.

### 6.16 Per-batch latency distribution under load (post-1.0.0)

**Method.** `Link::try_deliver` in `crates/krida-agent/src/link.rs` wraps the real `api.send_batch` call
with `Instant::now()` and records the elapsed time on `Ok` only in `LatencyHistogram`
(`crates/krida-agent/src/latency.rs`). The histogram is fixed-size (about 18 KiB): exact buckets below
64 µs, 64 sub-buckets per power-of-two octave above that (about 1.6 % maximum bucket width), exact
minimum/maximum/count/sum and nearest-rank percentiles reported at the bucket's conservative upper edge,
clamped to the exact maximum (≤2 % relative overstatement above 64 µs). Failed calls do not enter the
histogram; they stay in `LinkCounters::failures`, so `samples == batches`. `simulator::run` merges the
per-agent histograms bucket-by-bucket into `Totals.batch_latency` (and keeps each agent's summary in
`AgentSummary.batch_latency`); the `simulate` CLI appends `batch_p50_ms`, `batch_p95_ms`, `batch_p99_ms`
and `batch_max_ms`, and `scripts/perf/run-load.ps1` copies `batch_latency_samples`, `batch_min_ms`,
`batch_mean_ms`, `batch_p50_ms`, `batch_p95_ms`, `batch_p99_ms` and `batch_max_ms` into the result JSON.
The measured interval covers request serialisation, the pinned TLS loopback round trip, server handling
and response decoding; outbox selection/acknowledgement and the 250 ms polling cadence are excluded.

1. **Histogram unit tests (5).** `exact_small_samples_produce_exact_percentiles` checks exact values
   below 64 µs; `large_samples_stay_within_bucket_precision` checks 1 000 samples spanning 1 ms / 100 ms
   / 1 000 ms stays within 2 % for p50/p95/p99 with ordered percentiles and exact min/max;
   `merging_histograms_combines_the_full_distribution` checks bucket addition; `an_empty_histogram_summarises_to_zeroes`
   checks the empty summary; `summary_serialises_with_millisecond_field_names` checks the JSON field
   names.
2. **Link recording test (1).** `batch_latency_counts_only_accepted_batches` drives a failed batch call
   (mock `TransportError::Network`), asserts no sample is recorded while `failures` increments, then
   drives an accepted batch and asserts one sample with ordered percentiles matching the histogram
   summary and `samples == counters.batches`.
3. **Release TLS loopback load.** On 2026-12-17, with the release server (`127.0.0.1:18443`, fresh venue
   PKI), PostgreSQL 16-alpine in Docker (scratch database), release `krida-agent.exe simulate` with 10 /
   50 / 100 agents for 30 s each (`--toggle-ms 1000`, `--tick-ms 250`, distinct `127.0.0.1 + i` source
   addresses, fresh single-use tokens) and a 60 s 100-agent confirmation run. Every level exited 0 with
   zero failures, duplicates or dropped events and reconciled `events_delivered + outbox_depth = enqueued`.

| Agents (30 s unless noted) | Batches / samples | Min ms | Mean ms | p50 ms | p95 ms | p99 ms | Max ms |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 10 | 300 | 9.868 | 23.581 | 19.199 | 48.639 | 67.583 | 71.762 |
| 50 | 1 500 | 7.204 | 18.131 | 13.311 | 39.935 | 57.855 | 181.015 |
| 100 | 2 975 | 7.526 | 34.275 | 14.335 | 63.487 | 696.319 | 886.936 |
| 100 (60 s confirmation) | 5 981 | 6.296 | 15.798 | 11.519 | 32.255 | 151.551 | 207.471 |

The 30 s 100-agent level was repeated earlier on an equivalent release build (immediately prior to a
functionally identical `div_ceil` expression refactor) and produced p50 14.975 ms, p95 82.943 ms, p99
548.863 ms and max 644.236 ms; the median/p95 are stable across repeats while the extreme p99/max vary
with transient host/startup contention in the single-process simulator. Server CPU at 100 agents (30 s) was
21.2 % of one core with 24.7 MiB peak working set. Full context is in [PERFORMANCE.md](PERFORMANCE.md) §11
and `PROJECT_STATUS.md` §39.

**Limitations.** Single-host loopback, one simulator process sharing CPU with the server, simultaneous
100-agent startup burst included, accepted event batches only (heartbeats/register/rotation are not
distributed; failures are counted separately), and no separation of database time from transport time.
A 60 s confirmation is not a multi-hour steady-state claim; real-LAN transport remains **Not tested**.
The one-hour idle CPU window was completed post-1.0.0 (§6.17, D-084) and the two-hour mixed + idle soak in
§6.18 (D-085). The suite's ignored
tests remain the two server unit measurements, one agent test and `tests/ingest_measurement.rs`; the six
new tests run normally.

### 6.17 One-hour idle agent CPU window (post-1.0.0)

**Method.** `scripts/perf/measure-idle.ps1` started one release `krida-agent.exe` in console mode with
`--data-dir` pointing at a fresh directory, generated default configuration (`server.url = ""`, link
disabled, no network traffic; health sample 60 s; config reload 30 s), the real `windows-setupapi` device
source and 4 unchanged devices. It sampled process `TotalProcessorTime` delta, working set, private bytes
and thread count every 5 s for the requested 3 600 s:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\perf\measure-idle.ps1 `
  -DurationSecs 3600 -IntervalSecs 5 -AgentExe target\release\krida-agent.exe `
  -DataDir <fresh-directory> -ResultFile <result.json> -SamplesFile <samples.csv>
```

**Context.** 2026-12-17, Windows 11 x64 (10.0.26300), release profile (`opt-level = 3`, thin LTO, 1 codegen
unit), Intel Xeon E-2146G (6C/12T), 31.8 GiB RAM, tree `eca4fd4` (no code change). The script exited 0
after force-stopping the agent at the end of the window (`stopped_by_script: true`; the result's
`exit_code: -1` is the forced-stop code, not an early exit). The result JSON, 719-sample CSV and agent
data directory were retained under `%TEMP%`.

| Metric | Result |
| --- | --- |
| Window / samples | 3 600.3 s (requested 3 600 s) / 719 samples at 5 s |
| Total processor time | 16.906 CPU-seconds |
| Mean CPU | **0.471 % of one core** (0.039 % of 12 logical CPUs; 0.47 % from total CPU seconds over the window) |
| Sample distribution | p50 0 %, p95 4.051 %, p99 4.667 %; 459 samples at 0 %, 63 above 1 % |
| Maximum 5-second sample | **14.885 %** at process startup (first sample); 4.993 % excluding it |
| Working set | 9.87 MiB launch, 16.40 MiB first sample, mean 17.07 MiB, peak **17.43 MiB**, end 17.10 MiB |
| Private bytes | 7.78 MiB start, mean 8.12 MiB, peak **8.74 MiB**, end 8.05 MiB |
| Threads | 1–4 (4 at startup, 1 at end) |
| Agent log / final health | One fresh-directory warning and one start info (`devices=4`), empty stderr, no device-change records; final `health.json` `device_count: 4`, `outbox_depth: 5` (from 1 at start; fresh start queues `agent_started` plus one `device_connected` per present device), `outbox_overflow: false` |

Short 5-second samples around 3.7–5.0 % recur about once per minute, matching the 60 s health-sample
interval; most samples are zero. The 0.471 % full-hour mean is below the 0.5 % budget, so the 250 ms tick
and SetupAPI enumeration were not changed. Full context is in [PERFORMANCE.md](PERFORMANCE.md) §12 and
`PROJECT_STATUS.md` §40.

**Limitations.** One host, one run, console mode with link disabled and no server traffic; 5 s sampling
can miss shorter peaks; the outbox was not drained and the process was force-stopped rather than cleanly
stopped. The installed `KRIDAAgent` service under `LocalService` and a networked idle agent were not
measured here; the two-hour concurrent soak is reported in §6.18 and is not a clean-host budget repeat.

### 6.18 Two-hour mixed and idle soak (post-1.0.0, §41)

**Method.** The existing `scripts/perf/run-load.ps1` and `scripts/perf/measure-idle.ps1` were used unchanged
under a temporary runner outside the repository. The runner created a fresh scratch PostgreSQL database
(`krida_s41_soak`), fresh venue PKI, bootstrapped an owner, provisioned 30 fresh single-use tokens, started
the release TLS server on `https://127.0.0.1:18444` (loopback; `KRIDA_HEARTBEAT_SECS=15`,
`KRIDA_OFFLINE_AFTER_SECS=45`, `KRIDA_COOKIE_SECURE=false` for the harness only), launched the idle sampler
and ran the 30-agent simulator concurrently for 7 200 s:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\perf\run-load.ps1 `
  -Agents 30 -DurationSecs 7200 -ToggleMs 2000 -TickMs 250 -LocalAddressBase 127.0.0.1 <server/token/pki args>
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\perf\measure-idle.ps1 `
  -DurationSecs 7200 -IntervalSecs 5 -AgentExe target\release\krida-agent.exe `
  -DataDir <fresh-idle-directory> -ResultFile <idle.json> -SamplesFile <idle.csv>
```

**Context.** 2026-12-17, Windows 11 x64 (10.0.26300), Intel Xeon E-2146G (6C/12T), 31.8 GiB RAM, release
profile (`opt-level = 3`, thin LTO, 1 codegen unit), runtime source tree `eca4fd4` (no code change), single
host loopback, PostgreSQL 16-alpine in Docker, release binaries. The idle agent ran a fresh console
`krida-agent.exe` with the generated default configuration (`server.url = ""`, link disabled, 4 real
SetupAPI devices) and was sampled every 5 s. Artifacts (result/summary JSON, sample CSVs, logs, scratch DB
state) were retained under `%TEMP%`; the scratch database was left for inspection after the run.

**Mixed-load results.** `run-load.ps1` exited 0; the simulator exited 0; all 30 simulated agents reported
`online` with zero per-agent errors.

| Metric | Result |
| --- | --- |
| Window | 7 201.23 s (requested 7 200 s); 7 090 one-second samples, max gap 1.1 s |
| Enqueued / delivered / outbox | 108 176 = 108 146 + 30 (reconciles exactly); 0 failures, 0 duplicates, 0 dropped |
| Batches / heartbeats / enrolments | 108 027 / 14 219 / 30 (16.98 req/s; 15.02 events/s) |
| Accepted batch latency | min 7.209, mean 22.814, p50 20.735, p95 42.495, p99 53.247, max 495.665 ms (108 027 samples) |
| Database reconciliation | `device_events` +108 146 (= delivered), `pcs` 30, `devices` 120, `host_samples` 3 600 (120/PC), `alerts` 90 `repeated_removals`, `audit_log` 152; outbox and event deltas reconcile to 0 |
| Server CPU | 4.2 % of one core (300.36 CPU-s / 7 201.23 s = 4.17 %), 0.3 % of 12 logical CPUs |
| Server memory | WS 17.8 → 28.3 MiB, mean 26.97, peak **28.70 MiB**; private peak 10.80 MiB; threads 13–18. Post-warm-up 10-min block means 27.40 → 28.33 MiB (small slow upward drift; halves 27.49 → 28.07 MiB, +0.58 MiB) |
| Simulator | CPU 5.3 % of one core; WS 71.4–78.8 MiB (mean 75.53), private 72.4–73.3 MiB; threads 45–66 |
| Server log / stderr | 125 lines: 124 INFO, 1 startup WARN (harness `KRIDA_COOKIE_SECURE=false`), 0 ERROR; stderr empty |

**Idle-agent results.** The sampler exited 0, the wrapper recorded idle exit 0, and the agent ran the full
7 200 s without early exit, then was force-stopped by the sampler (`stopped_by_script: true`; result
`exit_code: -1` is the forced-stop code).

| Metric | Result |
| --- | --- |
| Window / samples | requested 7 200 s, `window_secs: 7200`; 1 463 samples at 5 s (27 zero-CPU boundary rows at the end; 1 436 non-boundary rows average 0.485 %) |
| CPU | 34.891 CPU-seconds; **0.485 %** from total CPU time over the window (0.476 % sample mean; 0.04 % of 12 logical CPUs) — below 0.5 %, but concurrent with the mixed load and not a clean-host budget repeat |
| Sample distribution | p50 0 %, p95 4.054 %, p99 4.678 %; max 15.791 % at startup first sample, 15.289 % at 5 288.2 s, 4.678 % or lower otherwise; 964 zero samples, 130 above 1 % |
| Memory | WS launch 10.49 → first sample 16.41, mean 23.01, peak **23.76 MiB**, end 23.68 (last hour 23.37–23.76); private mean 8.36, peak **8.70 MiB**; threads 1–4 |
| Agent log / final health | Fresh-directory warning and one start info (`devices=4`), empty stderr, no device-change records; `device_count: 4`, `outbox_depth: 5`, `outbox_overflow: false` |

**Interpretation and status.** Multi-hour execution, exact event/outbox/DB reconciliation and peak memory
budgets are **Passed**; the server working-set criterion "no sustained upward memory trend" is **Partially
implemented** because the post-warm-up block means rose slowly by about 0.9 MiB over 110 minutes (+0.58 MiB
between halves), far below budget but not proven bounded over days. The §19 item is closed as a two-hour
soak with that drift disclosed and a new Low item tracks a month-long run. Full context is in
[PERFORMANCE.md](PERFORMANCE.md) §13 and `PROJECT_STATUS.md` §41.

**Limitations.** Single host loopback, one run, simulated agents/mock devices only; concurrent idle agent
shares the host with mixed load; 1 s/5 s sampling can miss shorter spikes; `KRIDA_COOKIE_SECURE=false` was
a loopback test setting; real-LAN transport, dashboard/live-channel load, installed-service and networked
idle, and multi-day stability remain **Not tested**.

---

## 7. Test data

- Fixtures live under `crates/*/tests/fixtures` and are reviewed like source.
- Device fixtures are anonymised captures of real enumeration output.
- No real credential, serial number belonging to a third party, or personal data is committed.
- The seeded 100-PC dataset used for UI and load verification is generated **through the product's own APIs**
  (enrolment token → register → events → heartbeat, then `POST /inventory`), not by inserting rows: a
  fixture written by hand can have a shape the product never produces. Names, serials and categories follow
  a fixed pattern (`PC-PERF-001`, `PERF-KEYBOARD-005`), so screenshots and SQL plans are comparable across
  runs; identifiers are minted by the server and differ.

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
