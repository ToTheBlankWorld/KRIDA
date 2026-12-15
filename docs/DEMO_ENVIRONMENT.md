# KRIDA Demo Environment Definition

This document defines the reproducible KRIDA v1.0.0 demonstration environment. It is a **test and
evaluation environment**, not a production venue deployment. A demo run must not point at a venue
database, must not reuse venue PKI, and must not leave services or firewall rules installed.

Two paths are defined:

| Path | Use | Elevation | Evidence |
| --- | --- | --- | --- |
| **A. Scripted thirteen-step acceptance** | Proof that the product path works end to end: real release server, five real agent runtimes, scripted mock peripherals, real browser over TLS | Not required (uses postgres in the dev Docker container and loopback ports) | Stage 14 published results and raw JSON/Markdown/screenshots under `%TEMP%` |
| **B. Portable release evaluation** | Documentation review, training or a quick look at the dashboard using the release bundle binaries | Not required | Stage 15 documentation review in `PROJECT_STATUS.md`; this document |

A production installation (Windows services, native PostgreSQL, venue LAN, MSI) is described in
[INSTALLATION.md](INSTALLATION.md) and [DEPLOYMENT.md](DEPLOYMENT.md) and is **out of scope** for the demo.

---

## 1. Path A - scripted thirteen-step acceptance

The harness is `scripts/e2e/run-acceptance.ps1` (committed at Stage 14). It implements the thirteen-step
scenario from [PROJECT_ROADMAP.md](PROJECT_ROADMAP.md) §17 exactly:

1. Start the central server.
2. Register five PCs.
3. Connect five agents.
4. Register a mouse, keyboard and headset for each PC.
5. Disconnect the mouse from PC 03.
6. Verify the event reaches the server.
7. Verify the dashboard alert appears in real time.
8. Acknowledge the alert.
9. Confirm it appears in history.
10. Reconnect the mouse and verify state recovery.
11. Stop an agent and verify offline detection.
12. Restart the server and verify recovery.
13. Stop the server, generate events, restart and verify queued delivery.

### 1.1 Prerequisites

- Windows 11 x64 with PowerShell 5.1.
- A clean built workspace: `cargo build --workspace --release` and the e2e agent build produced by the
  harness/scripts (`scripts/e2e/`); built dashboard in `web/dist`.
- Node.js 22+ (for `scripts/e2e/browser-acceptance.mjs` and its Playwright/CDP driver).
- Docker Desktop with the development PostgreSQL container from `deploy/dev/docker-compose.yml`
  (`krida-postgres-dev`, loopback `127.0.0.1:5432`). The harness runs `psql`/`dropdb`/`createdb` inside
  that container.
- Microsoft Edge or Google Chrome installed. The harness starts the browser with remote debugging over
  loopback and ignores certificate errors only for its ephemeral venue CA.

### 1.2 Run

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\e2e\run-acceptance.ps1
```

Parameters (defaults in parentheses):

| Parameter | Default | Meaning |
| --- | --- | --- |
| `-WorkDir` | `%TEMP%\opencode\krida-stage14` | Evidence directory; recreated on every run |
| `-Port` | `8450` | Loopback HTTPS port for the server |
| `-Container` | `krida-postgres-dev` | PostgreSQL container from the dev compose file |
| `-Database` | `krida_s14_e2e` | Scratch database, dropped and recreated at the start |
| `-Browser` | `edge` | `edge`, `chrome`, or an absolute browser executable path |

What is real in Path A:

- `target/release/krida-server.exe` on a TLS listener with a generated venue CA and server certificate;
- five separate `krida-e2e-agent` processes, each a real agent runtime with its own data directory,
  outbox, sealed credential, single-use enrolment, TLS pinning, heartbeat and event transport;
- the built dashboard in a real browser, driven over CDP, including the live WebSocket alert frame;
- PostgreSQL 16 in the dev container, with a database dedicated to this run.

What is **not** physical or production:

- Five simulated PCs are five processes on one Windows host, not five machines on a LAN.
- Peripherals are scripted mock devices; "disconnect" is a harness control action, not a physical USB
  unplug. Real SetupAPI delivery and physical cable/port behaviour remain **Not tested**.
- Loopback only: no switch, firewall or Wi-Fi path; the harness uses loopback TLS and a browser that
  ignores certificate errors for the ephemeral CA.
- Presence timings and heartbeat/offline thresholds are shortened for the scenario
  (`KRIDA_HEARTBEAT_SECS=5`, `KRIDA_OFFLINE_AFTER_SECS=10`); production defaults are not exercised here.
- The browser is Chromium (Edge/Chrome). Firefox, WebKit, NVDA and TalkBack are **Not tested**.
- The demo has no customer-facing interface or customer login. Customer sessions are desk bookkeeping
  records created by an operator.

Expected result: exit code `0`, `Passed` with all thirteen steps passed, and an evidence set in
`-WorkDir` (JSON results, report text, screenshots, hashes). Stage 14's published run passed 155 checks
(Edge 159) plus a supplementary Chrome 158 run of 153 checks; see
[END_TO_END_ACCEPTANCE.md](END_TO_END_ACCEPTANCE.md) and [PROJECT_STATUS.md](PROJECT_STATUS.md) §16.

### 1.3 Isolation and cleanup

The harness drops and recreates only its own scratch database (`-Database`) inside the dev container and
recreates its own `-WorkDir`. It does not touch the shared `krida` development database or any other
container. Raw evidence contains ephemeral session cookies, WebSocket tickets and machine paths; it is
never committed. After the run:

- stop any leftover server/agent/browser processes started by the harness (the harness owns cleanup on
  normal and error exits; check Task Manager if a run was killed);
- delete `-WorkDir` when the evidence is no longer needed;
- do not copy `-WorkDir` into a repository, ticket or public chat without redacting cookies/tickets.

---

## 2. Path B - portable release evaluation

Use the release bundle (extracted `krida-v<version>-windows-x64.zip`) for a foreground evaluation on a
workstation. **No service is installed, no firewall rule is created and no production state is touched.**
The full command sequence is in [INSTALLATION.md](INSTALLATION.md) §7. In summary:

1. Verify the release zip sidecar and run `scripts\release\verify-release.ps1` against the extracted bundle.
2. Create a scratch PostgreSQL database (for example `krida_eval`) owned by a scratch role. Never reuse the
   venue database or the shared `krida` development database.
3. Generate a fresh PKI with `bin\krida-server.exe init <work>\pki` and `KRIDA_TLS_NAMES` set to
   `localhost,127.0.0.1`.
4. Start `bin\krida-server.exe` in the foreground on `127.0.0.1:18443` with `KRIDA_TLS_CERT`,
   `KRIDA_TLS_KEY`, `KRIDA_WEB_DIR` pointing at the bundle's `web`, and the scratch `KRIDA_DATABASE_URL`.
5. Run `bin\krida-bootstrap.exe` once with the scratch database and owner e-mail/display name/password
   (password 12-256 characters) to create the first owner.
6. Sign in through the API or a browser trusting the fresh `venue-ca.pem` (or import that CA into a
   throwaway browser profile). Issue an enrolment token and, if desired, start one agent with
   `bin\krida-agent.exe console --data-dir <scratch>` and a copied `venue-ca.pem`.
7. Check `/healthz`, **Fleet**, **Alerts**, **Sessions**, **Inventory**, **Events**, **Audit** and
   **Settings**; then stop the server with Ctrl+C and delete the scratch data directory, scratch PKI and
   scratch database.

Demo data for training can be produced through the product's own API calls (owner login, enrolment token,
agent enrolment or scripted events, `POST /api/v1/inventory`). Do not insert rows directly by SQL for a
demo: a hand-written fixture can have a shape the product never produces, and Stage 14's evidence rule is
that demo state is built through the product's own APIs.

If an agent is started for the demo, keep its data directory in the scratch folder rather than
`C:\ProgramData\KRIDA`, so the machine's real service data/PKI are never mixed with the demo.

---

## 3. Demo definition summary

| Aspect | Definition |
| --- | --- |
| Product version | v1.0.0 release bundle (manifest version `1.0.0`, protocol 1) |
| Topology | Single Windows host; server loopback HTTPS; PostgreSQL scratch database; five simulated agents (Path A) or optional one agent (Path B) |
| Authentication | Real owner account created by `krida-bootstrap.exe` against the scratch database; real session cookies; real agent credentials/DPAPI |
| Demo assets | 15 registered peripherals (5 PCs x mouse/keyboard/headset) registered via the inventory API in Path A |
| Trigger | Scripted device removal/reconnect on PC 03; agent stop; server restart; offline event queue drain |
| Observable result | Event stored, `peripheral_removed` alert raised after verification window, live dashboard update, acknowledge and history, auto-resolve on reconnect, offline alert, recovery and drained outbox |
| Browser | Edge or Chrome over loopback TLS |
| Reset | Drop scratch DB, delete scratch directory and PKI; no machine-wide state |
| Not demonstrated | Physical USB/hardware, real LAN/DNS/firewall, native PostgreSQL service deployment, MSI/service elevation, Firefox/WebKit, NVDA/TalkBack, customer app/billing |
