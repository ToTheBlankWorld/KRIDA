# KRIDA — Development Guide

This document describes how to set up, build, test and contribute to KRIDA on the reference development environment.

---

## 1. Reference environment

Verified at Stage 00 on the machine used to establish the repository:

| Component | Version | Notes |
| --- | --- | --- |
| OS | Windows 11 (NT 10.0.26300) | Primary product target |
| `rustc` | 1.100.1 (stable, `x86_64-pc-windows-msvc`) | Pinned by `rust-toolchain.toml` |
| `cargo` | 1.100.1 | |
| `rustfmt` | 1.11.0-stable | |
| `clippy` | 0.1.100 | |
| MSVC linker | Visual Studio 2022 Build Tools, MSVC 14.44 | Required for the MSVC target |
| `git` | 2.56.0.windows.2 | HTTPS remotes only |
| `gh` | 2.103.3 | Authenticated for repository operations |
| Node.js | v26.13.0 | Frontend only (from Stage 07) |
| npm | 11.20.0 | |
| pnpm | 10.33.2 | Frontend package manager |
| PostgreSQL | 16 (via Docker) | See §4 |
| Docker | 29.9.3 (Desktop) | Local PostgreSQL only |

**Minimum supported Rust version (MSRV):** 1.94, raised from 1.88 by the `sqlx` 0.9.1 server dependency (D-079). The toolchain is pinned to 1.100.1 in `rust-toolchain.toml`; CI builds on stable and the MSRV is revisited if a dependency requires a newer compiler.

### 1.1 Known environment quirks

- **PowerShell execution policy blocks `npm.ps1` / `pnpm.ps1`.** Invoke the wrappers through `cmd /c` (for example `cmd /c "pnpm install"`), or use `npm.cmd` / `pnpm.cmd` directly. This is a machine policy, not a project requirement.
- **`cargo` may not be on `PATH` in a shell opened before installation.** Restart the shell, or add `%USERPROFILE%\.cargo\bin` to `PATH`.
- **Git may default to CRLF on Windows.** `.gitattributes` normalises the repository to LF; `core.autocrlf` should be `false`.

---

## 2. First-time setup

```powershell
# 1. Toolchain (installs the pinned channel and components declared in rust-toolchain.toml)
rustup show

# 2. Repository
git clone https://github.com/ToTheBlankWorld/KRIDA.git
cd KRIDA

# 3. Sanity check
cargo build --workspace
cargo test --workspace
```

`rust-toolchain.toml` pins the channel and the components (`rustfmt`, `clippy`). Rustup installs them automatically on first use.

---

## 3. Common commands

| Task | Command |
| --- | --- |
| Build all crates | `cargo build --workspace` |
| Build for release | `cargo build --workspace --release` |
| Run all tests | `cargo test --workspace` |
| Run all tests including database-backed ones | `cargo test --workspace --features krida-server/integration` (see §4.2) |
| Run one crate's tests | `cargo test -p krida-core` |
| Check formatting | `cargo fmt --all -- --check` |
| Apply formatting | `cargo fmt --all` |
| Lint | `cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings` |
| End-to-end smoke run against a live server | `powershell -File scripts/smoke/functional-smoke.ps1` |
| Security probes against a live server | `powershell -File scripts/smoke/security-probes.ps1` |
| Enumerate the real Windows device tree | `cargo run -p krida-agent --example probe` (`KRIDA_PROBE_SECONDS` sets the watch window) |
| Hardware notification probe (elevated) | `powershell -File scripts/smoke/device-notification-probe.ps1` — see [TESTING_STRATEGY §3.4](TESTING_STRATEGY.md) |
| Generate docs | `cargo doc --workspace --no-deps --document-private-items` |
| Dependency advisories | `cargo audit` (passes with 0 vulnerabilities and 0 warnings; see `SECURITY.md` §5.4.1 and D-080) |
| Licence and dependency policy | `cargo deny check` (passes since Stage 13; D-059) |
| Build the agent MSI (needs WiX 3.14 on disk) | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package\build-agent-msi.ps1 -WixBin <dir> -Version 0.1.0 -OutputDir target\package` |
| Verify the agent MSI lifecycle (elevated, clean host) | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package\test-agent-msi.ps1 -MsiPath <msi>` |
| Install/verify the server service (elevated) | `scripts\deploy\install-server.ps1`, `scripts\deploy\test-server-deployment.ps1`, `scripts\deploy\verify-ports.ps1` — see [DEPLOYMENT.md](DEPLOYMENT.md) |
| Back up / restore the database | `scripts\deploy\backup-database.ps1`, `scripts\deploy\restore-database.ps1` — see [DEPLOYMENT.md](DEPLOYMENT.md) §7 |
| One-click local stack (PostgreSQL + server + built dashboard + local agent) | double-click `start.bat` in the project root — see §4.6 |
| Frontend install (from Stage 07) | `cmd /c "pnpm install"` inside `web/` |
| Frontend typecheck | `cmd /c "pnpm typecheck"` |
| Frontend lint | `cmd /c "pnpm lint"` |
| Frontend unit tests | `cmd /c "pnpm test"` |
| Frontend production build | `cmd /c "pnpm build"` |
| Frontend bundle budget | `cmd /c "pnpm bundle:check"` |
| Frontend dev server (cross-origin) | `cmd /c "pnpm dev"` inside `web/` — see §4.5 |

### 3.1 The pre-commit gate

Run this before every commit; CI enforces the same set:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Database-backed tests are part of the gate, not an optional extra — see §4.2:

```powershell
$env:KRIDA_TEST_DATABASE_URL = "postgres://krida:krida_dev_only@127.0.0.1:5432/krida"
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --features krida-server/integration -- -D warnings
cargo test --workspace --features krida-server/integration
```

For frontend-affecting changes, additionally run the typecheck, lint, unit tests, production build and
bundle budget:

```powershell
cd web
cmd /c "pnpm typecheck"
cmd /c "pnpm lint"
cmd /c "pnpm test"
cmd /c "pnpm build"
cmd /c "pnpm bundle:check"
```

### 3.2 Tools that live outside the workspace

Tooling is deliberately outside the workspace, so that `cargo build --workspace` never pulls a load
generator or deployment helpers into a release build:

| Path | What it is |
| --- | --- |
| `scripts/perf-load/` | Standalone Rust load generator (own `[workspace]` table). See [TESTING_STRATEGY.md §5](TESTING_STRATEGY.md). Superseded for fleet load by `krida-agent simulate` (D-055); kept for HTTP-only checks. |
| `scripts/perf/` | Stage 12 load and reliability harness: token provisioning, load levels with resource sampling, recovery drills, and result collection around the real agent binary. See [PERFORMANCE.md](PERFORMANCE.md). |
| `scripts/smoke/` | PowerShell scripts that drive a running server end to end, and the elevated hardware probe that changes one peripheral while the agent watches. |
| `scripts/package/` | Stage 13 agent MSI build (`build-agent-msi.ps1`, WiX 3.14 external) and elevated lifecycle verification (`test-agent-msi.ps1`). |
| `scripts/deploy/` | Stage 13 server deployment, service verification, port/firewall enumeration and database backup/restore scripts. See [DEPLOYMENT.md](DEPLOYMENT.md). |
| `scripts/e2e/` | Stage 14 end-to-end acceptance harness: standalone `krida-e2e-agent` crate (real runtime with mock peripherals and a loopback control channel), the zero-dependency CDP browser driver and the 13-step orchestrator. See [END_TO_END_ACCEPTANCE.md](END_TO_END_ACCEPTANCE.md). |
| `scripts/release/` | Stage 15 release bundle tooling: `build-release.ps1` (deterministic zip + manifest + SHA-256), `verify-release.ps1` (checksums/manifest/forbidden-file/tamper checks) and `test-release-scripts.ps1` (positive, determinism and negative cases). Output goes to ignored `dist/release/`. See [VERSIONING.md](VERSIONING.md) §5-§6. |

```powershell
cargo build --release --manifest-path scripts/perf-load/Cargo.toml --target-dir target/perf-load
target\perf-load\release\krida-perf-load.exe --scenario healthz --requests 20000 --concurrency 16
```

The Stage 12 load model is a subcommand of the agent itself. Build it in release mode, start a TLS server,
provision one single-use enrolment token per simulated PC, then run a level:

```powershell
cargo build --release -p krida-agent --bin krida-agent -p krida-server --bin krida-server
# Server: KRIDA_TLS_CERT, KRIDA_TLS_KEY, KRIDA_DATABASE_URL, KRIDA_BIND, KRIDA_COOKIE_SECURE=false
# Tokens: owner credentials come from the environment; never from a file in the repository.
$env:KRIDA_OWNER_EMAIL = 'owner@krida.local'
$env:KRIDA_OWNER_PASSWORD = '<bootstrap password>'
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\perf\provision-tokens.ps1 `
  -Base https://127.0.0.1:18443 -Agents 100 -Output C:\Temp\tokens100.txt -Insecure
target\release\krida-agent.exe simulate --agents 100 --server https://127.0.0.1:18443 `
  --ca C:\Temp\pki\venue-ca.pem --tokens-file C:\Temp\tokens100.txt `
  --data-root C:\Temp\load100 --local-address-base 127.0.0.1 --duration-secs 30 `
  --toggle-ms 1000 --summary-file C:\Temp\load100-summary.json
```

`-Insecure` is only for a throwaway loopback server whose certificate is not yet trusted by `curl.exe`. In a
real venue the certificate is signed by the venue CA and the switch is omitted. Simulated agents get
`127.0.0.1 + i` as source address, so the server's per-address limiter treats each simulated PC as a
separate LAN address. `scripts/perf/run-load.ps1`, `recovery-drill.ps1` and the results in
[PERFORMANCE.md](PERFORMANCE.md) automate the sampling and assertions around these commands. Since §39
(D-083) the simulator summary, one-line output and `run-load.ps1` result JSON also include the merged
per-batch latency distribution (`batch_latency` in JSON; `batch_p50_ms`, `batch_p95_ms`, `batch_p99_ms`,
`batch_max_ms` on the summary line). The histogram records accepted `api.send_batch` calls only and
merges per-agent histograms; failed calls remain in `failures`. See [PERFORMANCE.md](PERFORMANCE.md) §11
for the release TLS loopback measurements. The idle-agent sampler is run for the full-hour budget as:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\perf\measure-idle.ps1 `
  -DurationSecs 3600 -IntervalSecs 5 -AgentExe target\release\krida-agent.exe
```

It accepts a fresh `-DataDir`, plus optional `-ResultFile` and `-SamplesFile` paths, and reports mean
and max CPU, working set, private bytes and window in JSON. Post-1.0.0 §40 (D-084) measured 0.471 % mean
of one core over 3 600.3 s against the 0.5 % budget; see [PERFORMANCE.md](PERFORMANCE.md) §12.

The Stage 14 acceptance harness builds and runs as follows. It requires the release binaries, the built
dashboard (`web/dist`), Node 22+ (for the built-in `fetch`/`WebSocket`), an installed Edge or Chrome, and
the development PostgreSQL container. The browser password is generated per run, passed only through the
process environment and never written to a file or command line.

```powershell
cargo build --workspace --release
cargo build --release --manifest-path scripts/e2e/agent/Cargo.toml --target-dir target/e2e
cmd /c "cd web && pnpm build"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\e2e\run-acceptance.ps1
# optional: -WorkDir <dir> -Port 8460 -Database krida_s14_e2e_chrome -Browser chrome
```

The script recreates its scratch database (`krida_s14_e2e` by default), generates a fresh venue PKI,
bootstraps an owner, runs steps 1-13 and teardown, and leaves `acceptance-evidence.json`,
`acceptance-summary.json`, `report.txt`, browser evidence, agent/server logs and screenshots in the work
directory (default `%TEMP%\opencode\krida-stage14`). It is a harness, not a shipped feature; see
[END_TO_END_ACCEPTANCE.md](END_TO_END_ACCEPTANCE.md) for the interpretation rules and results.

The Stage 15 release bundle is built from a clean committed tree after the release gates pass. The version
is read from `Cargo.toml` and must agree with `Cargo.lock`, `web/package.json` and the MSI script default.
Build the inputs and run the release tooling tests:

```powershell
cargo build --workspace --release
cmd /c "cd web && pnpm build"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\release\test-release-scripts.ps1
# release build from a clean tree:
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\release\build-release.ps1
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\release\verify-release.ps1 -Version 1.0.0
```

Output is `dist/release/krida-v<version>-windows-x64/`, `...zip` and `...zip.sha256`; `dist/` is ignored and
never committed. Release notes and the published zip hash live in `docs/releases/`. The bundle is unsigned;
see [VERSIONING.md](VERSIONING.md) and D-062 for the integrity boundary.

---

## 4. Local PostgreSQL

KRIDA requires PostgreSQL 16. Development uses a container so that the database version, encoding and extensions are identical for every developer and for CI.

```yaml
# deploy/dev/docker-compose.yml (introduced at Stage 04)
services:
  postgres:
    image: postgres:16-alpine
    environment:
      POSTGRES_DB: krida
      POSTGRES_USER: krida
      POSTGRES_PASSWORD: krida_dev_only
    ports:
      - "127.0.0.1:5432:5432"
    volumes:
      - krida_pgdata:/var/lib/postgresql/data
    healthcheck:
      test: ["CMD-SHELL", "pg_isready -U krida -d krida"]
      interval: 5s
      timeout: 3s
      retries: 20
```

```powershell
docker compose -f deploy/dev/docker-compose.yml up -d
$env:DATABASE_URL = "postgres://krida:krida_dev_only@127.0.0.1:5432/krida"
```

**Notes.**

- The credentials above are a local development convenience, bound to loopback, and are not a secret. They must never be reused for a deployment.
- If Docker is unavailable, a native PostgreSQL 16 installation works equally well; the connection string is the only difference.
- A leftover PostgreSQL 16 data directory exists on the reference machine without matching binaries. It is **not** used by this project; the container is authoritative.

### 4.1 Running the server

The server reads its configuration from the environment, validates it once, and refuses to start on a
value it cannot honour. A plaintext listener on a non-loopback address is refused outright, so a LAN
bind requires certificates.

```powershell
docker compose -f deploy/dev/docker-compose.yml up -d

# One-time: generate the venue CA and the server certificate.
cargo run -p krida-server -- init .\dev-pki
# Optional: KRIDA_TLS_NAMES="localhost,krida.lan,127.0.0.1" before `init` to change the SANs.

$env:KRIDA_DATABASE_URL = "postgres://krida:krida_dev_only@127.0.0.1:5432/krida"
$env:KRIDA_BIND         = "127.0.0.1:8443"
$env:KRIDA_TLS_CERT     = ".\dev-pki\server.pem"
$env:KRIDA_TLS_KEY      = ".\dev-pki\server.key"
$env:KRIDA_COOKIE_SECURE = "false"   # loopback only; a browser without the venue CA needs this
$env:RUST_LOG           = "krida_server=info,tower_http=info"

cargo run -p krida-server            # debug
cargo run -p krida-server --release  # what the measurements use
```

`init` refuses to overwrite an existing directory, because regenerating a CA invalidates every enrolled
agent. `venue-ca.key` is the trust anchor for the venue: it is created empty, its ACL is tightened to
Administrators, SYSTEM and owner rights, and only then is the key written — but it is not
passphrase-protected, so custody of the host is the remaining protection (D-032). `curl` against the
listener needs `--cacert dev-pki\venue-ca.pem --ssl-no-revoke`, since the machine's trust store does not
know this CA — which is the point.

To renew the server leaf or change its SANs without regenerating the CA (and without re-enrolling
agents), run `cargo run -p krida-server -- rotate-server .\dev-pki` with `KRIDA_TLS_NAMES` set; it keeps
`venue-ca.pem`/`venue-ca.key` and the CA fingerprint unchanged and replaces `server.pem`/`server.key`.
To replace the CA without re-enrolling agents, run `rotate-ca .\dev-pki` (with the full names), copy the
new `venue-ca.pem` to each test client and restart the agent, then run `retire-ca .\dev-pki` to remove
old-root trust; back up the PKI first and see [DEPLOYMENT.md](DEPLOYMENT.md) §6 for the full runbook.
Deployment-specific PKI custody, ACLs and the installed service command are in
[DEPLOYMENT.md](DEPLOYMENT.md) §4 and §6.

Migrations run automatically before the listener binds. A schema that cannot be migrated is a startup
failure, because serving requests against a half-migrated database produces failures that look like
application bugs.

**The first owner account.** There is deliberately no HTTP registration endpoint — a LAN-exposed
`POST /signup` that mints an owner is how these deployments get taken over. The owner is created by a
local one-shot binary that must be run on the host, once:

```powershell
cargo run -p krida-server --bin krida-bootstrap -- owner@krida.local "<a long passphrase>" "Owner Name"
```

It refuses to run if any owner already exists, so it cannot be used to add a second backdoor account.

### 4.2 The integration test suite

Server tests that touch PostgreSQL are behind the `integration` feature and read
`KRIDA_TEST_DATABASE_URL`. Without it they **skip silently**, which is convenient locally and dangerous
in a gate — a green run that proved nothing looks identical to a green run that proved everything.
Always set the variable when you claim database coverage:

```powershell
$env:KRIDA_TEST_DATABASE_URL = "postgres://krida:krida_dev_only@127.0.0.1:5432/krida"
cargo test --workspace --features krida-server/integration
```

When the variable is missing, each affected test binary prints `skipped: KRIDA_TEST_DATABASE_URL is
not set, nothing was verified` instead of saying nothing at all. A pool that cannot reach the
database fails immediately with a named error rather than timing out after 30 seconds.

Each test creates its own schema (`it_<uuid>` or `eng_<uuid>`), runs the migrations into it via
`options=-c search_path=...`, and drops it afterwards (ADR D-016). Nothing is left behind and tests
can run in parallel.

### 4.3 Operator scripts

`scripts/smoke/` holds the live checks that run against a started server: functional behaviour,
security probes, and the load-fixture setup. They take the owner credentials from the environment,
never from the file — a script that carries a working password is a credential in the repository.

```powershell
$env:KRIDA_OWNER_EMAIL    = 'owner@krida.local'
$env:KRIDA_OWNER_PASSWORD = '<the password you gave krida-bootstrap>'

powershell -NoProfile -ExecutionPolicy Bypass -File scripts/smoke/functional-smoke.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/smoke/security-probes.ps1
```

Without those variables the scripts print `SKIPPED` and exit with code 2, so a runner can tell
`not tested` from `passed`.

Two interactions are worth knowing. The login throttle is per email, so a script that fails logins on
the owner account blocks the owner for 15 minutes — `security-probes.ps1` therefore probes a
disposable account. And the smoke script's event ids embed the current time to the second, so two
runs inside the same second collide and the second is correctly reported as a duplicate.

---

### 4.4 The Windows agent

The agent is a single binary; it can be run from `target\release` during development or installed on a
gaming PC with the WiX MSI (`scripts\package\build-agent-msi.ps1`, `deploy\windows\agent\KridaAgent.wxs`).
Build the release binary first; the smoke scripts run `target\release\krida-agent.exe` and do not build
for you.

```powershell
cargo build --release -p krida-agent
```

The MSI installs the binary under Program Files, registers `KRIDAAgent`, seeds `%ProgramData%\KRIDA\agent.toml`
when absent and preserves it on uninstall; see [DEPLOYMENT.md](DEPLOYMENT.md) §5 for building, signing
status, installing, configuring, enrolling, rotating a credential and uninstalling. The service
subcommands below remain available on the binary itself for development and recovery.

| Subcommand | What it does | Needs elevation |
| --- | --- | --- |
| `console` | Runs the monitoring loop attached to the current console. `Ctrl+C` drains and exits | No |
| `install` | Creates the `KRIDAAgent` service (`Automatic`, `NT AUTHORITY\LocalService`), sets its restart policy, writes the default configuration and grants the data-directory ACL | **Yes** |
| `uninstall` | Stops the service and removes the registration. Data is kept unless you delete it | **Yes** |
| `start` / `stop` | Drives the existing registration | **Yes** |
| `status` | Prints the SCM state | No |
| `probe` | Prints the health file and the outbox contents, read-only. Reports `outbox_unavailable` while the service holds the database open | No |

State lives in `%ProgramData%\KRIDA`: `agent.toml`, `outbox.redb`, `health.json`, `logs\`,
`credential.bin` (DPAPI-sealed, restricted ACL) and the `clean-shutdown` marker that tells the next start
whether the previous one was orderly.

```powershell
# Elevated. Wipes %ProgramData%\KRIDA unless you pass -KeepData.
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/smoke/service-lifecycle.ps1

# Not elevated. Uses a temporary data directory and sends a real Ctrl+C.
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/smoke/console-lifecycle.ps1

# Not elevated. Needs a running TLS server; owns the krida_s5_smoke database and drops it.
cargo build --release -p krida-server -p krida-agent
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/smoke/agent-transport.ps1
```

All three print one `PASS`/`FAIL` line per assertion and exit non-zero on any failure. They poll for each
state rather than sleeping, so a slow machine produces a slow pass, not a flaky one. The console script
starts a runner in its own console because a `Ctrl+C` can only be delivered to a process group that is
attached to a console. The transport script starts its own server and agent and does not use a data
directory you already have.

Configuration is `%ProgramData%\KRIDA\agent.toml`; the commented reference is
`crates/krida-agent/agent.toml.example`, and a test parses it so it cannot drift. `presence` timings,
`outbox` limits, `health`, `logging.level` and the `[server]` block apply on the next reload; `data_dir`
and `logging.directory` need a restart and a change to them is logged and ignored (D-026).

The `[server]` block is what turns the queue into a delivered stream: `url`, `ca_cert`,
`enrollment_token` (removed once the PC has a credential), `heartbeat_secs`, `request_timeout_secs`,
`batch_size`, the retry bounds and `rotate_after_hours`. Without `url` the agent runs in `Disabled` mode
and only queues. With a `ca_cert` that is not the venue CA, every call fails the handshake — which is the
intended behaviour, not a configuration bug to work around by trusting the system store.

### 4.5 The dashboard

`pnpm` on Windows goes through `cmd`, because the PowerShell shim is refused by the default execution
policy:

```powershell
cd web
cmd /c "pnpm install"
cmd /c "pnpm typecheck"
cmd /c "pnpm lint"
cmd /c "pnpm test"
cmd /c "pnpm build"
cmd /c "pnpm bundle:check"
```

`pnpm build` writes `web/dist`. The server serves that directory itself when `KRIDA_WEB_DIR` points at it
(the default is `web/dist`), so a normal run needs no second process and no CORS:

```powershell
$env:KRIDA_WEB_DIR = "web/dist"
cargo run -p krida-server
# then open http://127.0.0.1:8443/ — sign in with the owner created by krida-bootstrap
```

### 4.6 One-click local stack (`start.bat`)

`start.bat` in the repository root starts the whole development stack on Windows with a
double-click and stops it again cleanly. It:

1. checks that Docker Desktop is running and that `docker compose`, `cargo`, Node.js 22+
   (`node`), `pnpm` and `curl.exe` are available;
2. starts PostgreSQL 16 with `docker compose -f deploy/dev/docker-compose.yml up -d` and
   waits for `krida-postgres-dev` to report healthy;
3. runs `cargo build --workspace --release` (incremental when already built);
4. runs `pnpm install --frozen-lockfile` if `web/node_modules` is missing and
   `pnpm build` only when `web/dist/index.html` is missing or older than `web/src`,
   `web/public`, the webpack/TypeScript config, `package.json`, `pnpm-lock.yaml` or
   `index.html`;
5. creates the local database `krida_local` inside `krida-postgres-dev` (separate from
   the shared `krida` development database so an unknown existing owner password cannot
   block startup) and starts `target/release/krida-server.exe` on
   `http://127.0.0.1:8080` with `KRIDA_COOKIE_SECURE=false`,
   `KRIDA_HEARTBEAT_SECS=5`, `KRIDA_OFFLINE_AFTER_SECS=15` and `KRIDA_WEB_DIR=web/dist`;
6. on a fresh database, generates a random local owner password, writes it to the
   git-ignored `target/dev-run/owner-password.txt` and runs `krida-bootstrap.exe` with
   `owner@krida.local`; subsequent runs reuse the saved credentials;
7. starts a local `target/release/krida-agent.exe console --data-dir target/dev-run/agent`
   (unless `KRIDA_START_AGENT=0`). On first run it generates a local CA with
   `krida-server init target/dev-run/pki`, logs in as the owner through the API, issues a
   one-time enrolment token and writes `agent.toml` pointing at
   `http://127.0.0.1:8080`; the agent then enrols and reports this PC's real devices.
   The password is cleared from the process environment before the agent launches;
8. opens `http://127.0.0.1:8080/` in the default browser and prints the dashboard URL,
   server/agent PIDs, database container, login credentials and stop instructions.

**Stopping.** While the launcher window is open, press any key: it stops the local agent,
the KRIDA server and the PostgreSQL container (`docker compose ... stop`). If the window
was closed, run `start.bat stop` from the project root; the same command also works after
a crash. `start.bat help` lists `KRIDA_START_PORT` (default 8080) and
`KRIDA_START_AGENT=0` (skip the local agent). State and logs are kept under the ignored
`target/dev-run/` directory (`server.out.log`, `server.err.log`, `agent.out.log`,
`agent.err.log`, `agent/agent.toml`, `pki/`). The script never starts a Windows service
and never touches `%ProgramData%\KRIDA` or the installed `KRIDAAgent`. The local owner
password is generated and stored only under `target/`; the loopback database credentials
are the documented development-only values from `deploy/dev/docker-compose.yml`.

For UI work where a rebuild per change is too slow, `cmd /c "pnpm dev"` starts the Node.js
Webpack dev server at `http://127.0.0.1:3000` with hot reload and history fallback. It proxies
`/api` and `/healthz` to `KRIDA_DEV_SERVER` (default `https://127.0.0.1:8080`) with certificate
verification disabled for the venue CA, so the browser still sees a single origin. The proxy is
a convenience, not the deployment shape, and the same-origin Rust path above is what the stage
smoke run exercises. An absent build is a `503 dashboard_not_built` rather than a blank page,
so a forgotten `pnpm build` fails loudly.

The frontend toolchain is Node.js Webpack 5 + SWC with Tailwind 4 through PostCSS, shadcn/ui
components in `web/src/components/ui`, and Jest 30 + Testing Library for the unit tests
(D-091). There is no Vite or Vitest package. The build writes hashed assets under
`web/dist/assets` and copies `public/` to the root; the Rust static handler serves that layout
unchanged.

The control layer is **Glisse 1.0.2** (D-093, D-094): every exported control is used. Do
not override its component CSS directly; theme through the `--lg-*` custom properties in
`web/src/styles/index.css`, and keep the wrappers in `web/src/components/ui/` (`button`,
`input`, `toolbar`, `switch`, `spinner`, `app-dialog`, `panel`, `states`) as the call-site
contract. Feature call sites use Glisse directly where a wrapper is not needed: `Checkbox`
and `RadioGroup` (Settings/rule dialog), `Combobox` and `SegmentedControl` (Alerts), `Sheet`
(Events) and `Dialog` (Administration deactivation). Glisse's stylesheet is unlayered, so
its `display`/`position`/width rules beat layered Tailwind utilities on the same element;
where a layout needs to win (desktop rail visibility, mobile drawer, compact numeric
fields), use a wrapper or an explicit unlayered class. Tailwind's `dark:` variant is bound
to `[data-theme="dark"]`, not the OS media query, so Liquid Glass labels follow the stored
theme.

**Liquid Glass UI** is vendored verbatim under `web/src/components/liquid-glass/` with its
`LICENSE` (MIT; `@ui-sdk/core` and `@ui-sdk/react` are pinned to `0.1.0-beta.13`). Do not
edit those files: recopy them when upgrading and import the concrete component files the
app uses rather than the barrel `index.ts`. `erasableSyntaxOnly` stays off for that
folder's TypeScript parameter properties; the folder is exempt from ESLint but still
checked by `tsc`. Every user-facing component is wired (D-094): `components/ui/glass-link-button.tsx`,
`components/search/GlobalSearch.tsx` (lazy topbar palette), `components/layout/VenueServerCard.tsx`
(lazy popover), `components/ui/date-reel-filter.tsx`, `components/Toaster.tsx` +
`lib/toast.ts` (GlassToaster behind the stable `toast.*` API), and the Liquid Glass controls
under `components/liquid-glass/controls/` (Checkbox, RangeSlider, Switch). Overlay
components use their top-layer/portal surfaces and engine motion; table row-action menus
stay on the shadcn/Radix `DropdownMenu` (portal to `<body>`) because Glisse `Menu` opens in
place inside horizontal table scrollers. When a Liquid Glass popup or popover sits inside
a card, the card must not clip it (`overflow-visible`); the shell uses `overflow-x: clip` so
the floating mobile glass tab bar canvas bleed never adds a horizontal scrollbar. Jest's
jsdom setup (`src/test/setup.ts`) polyfills `Element.animate`, `getAnimations` and
`performance.getEntriesByType` for the vendored components.

The toolchain pins matter (D-041): TypeScript is `~5.9` and ESLint is 9 because `typescript-eslint` 8 does
not support newer majors. Do not "fix" a peer warning by upgrading one of them alone; the type-aware lint
rules are part of the gate and stop working.

---

## 5. Configuration

`krida-server` validates configuration once at startup through one shared path. There are two sources:

1. **Console entry point** (`krida-server` with no subcommand): compiled-in defaults overridden by
   environment variables prefixed `KRIDA_`.
2. **Windows service entry point** (`krida-server service run`, installed by `scripts/deploy/install-server.ps1`):
   reads `%ProgramData%\KRIDA-Server\server.env` via `Config::from_file` instead of process environment, so
   the database password sits in one ACL-protected file rather than machine-wide environment variables.
   The file is `KEY=VALUE`: blank lines and lines beginning `#` are ignored, keys are uppercase ASCII
   letters/digits/underscores, values are unquoted and may contain `=` (only the first `=` splits), and
   every value goes through the same validation as the console path. A malformed file fails startup.
   `install-server.ps1` rewrites the file from its parameters on every install, so manual edits are lost
   on upgrade (see [DEPLOYMENT.md](DEPLOYMENT.md) §4).

| Variable | Default | Meaning |
| --- | --- | --- |
| `KRIDA_DATABASE_URL` | *(required)* | PostgreSQL connection string, `postgres://` or `postgresql://` |
| `KRIDA_BIND` | `127.0.0.1:8080` | Listener address. Loopback by default, on purpose; a non-loopback value requires TLS (deployment uses `0.0.0.0:8443`) |
| `KRIDA_TLS_CERT` | *(unset)* | Path to the server certificate. Required for a non-loopback bind |
| `KRIDA_TLS_KEY` | *(unset)* | Path to the server private key |
| `KRIDA_SESSION_TTL_HOURS` | `12` | Dashboard session lifetime, 1–720 |
| `KRIDA_HEARTBEAT_SECS` | `15` | Interval advertised to agents, 5–3600 |
| `KRIDA_OFFLINE_AFTER_SECS` | `45` | Silence before a PC is offline; must be ≥ the heartbeat interval |
| `KRIDA_CREDENTIAL_MAX_AGE_HOURS` | `1440` | Maximum age of an agent credential before ordinary routes answer `401 credential_expired`, 1–8760 h; rotation remains accepted until revoked (D-069) |
| `KRIDA_COOKIE_SECURE` | `true` | `Secure` attribute on the session cookie (deployment keeps `true`; loopback development with plain HTTP sets `false`) |
| `KRIDA_HEALTH_RETENTION_DAYS` | `90` | Days of host health samples kept, 1–3650; the sweep deletes older rows (D-048) |
| `KRIDA_EVENT_RETENTION_DAYS` | `365` | Days of event history kept, 1–3650; the sweep deletes older rows (D-048) |
| `KRIDA_WEB_DIR` | `web/dist` | Directory the server serves the built dashboard from; absence is a `503`, not a blank page |
| `KRIDA_LOG_DIR` | *(unset)* | If set, directory for daily rolling `krida-server.log.YYYY-MM-DD` files (`tracing-appender`); unset writes to stderr only. Deployed service uses `C:\ProgramData\KRIDA-Server\logs` |
| `RUST_LOG` | `info` | Tracing filter, read from the process environment (console default `info,krida_server=info`; a Windows service has no `RUST_LOG` unless set machine-wide or in the process environment) |

`krida-server init` reads two more, both only for that subcommand:

| Variable | Default | Meaning |
| --- | --- | --- |
| `KRIDA_PKI_DIR` | `pki` (overridden by the positional argument) | Where `init` writes the CA and server certificate |
| `KRIDA_TLS_NAMES` | `localhost` | Comma-separated SANs on the server certificate. A venue deployment must add its LAN name and address |

The bootstrap binary reads `KRIDA_BOOTSTRAP_EMAIL`, `KRIDA_BOOTSTRAP_PASSWORD` (minimum 12 characters) and
`KRIDA_BOOTSTRAP_NAME`; it also accepts the values as positional arguments.

```powershell
$env:KRIDA_DATABASE_URL = "postgres://krida@127.0.0.1:5432/krida"
$env:KRIDA_BIND = "0.0.0.0:8443"
$env:KRIDA_TLS_CERT = ".\dev-pki\server.pem"
$env:KRIDA_TLS_KEY = ".\dev-pki\server.key"
$env:RUST_LOG = "krida_server=debug,tower_http=info"
```

**Rules.**

- Secrets are supplied by environment, the ACL-protected `server.env` in service mode, or another
  permission-restricted file, never committed.
- A malformed configuration fails at startup with a precise message — never a partially configured server.
- `.env` files are ignored by Git. `.env.example` documents the variable names with non-secret placeholders.
- Deployment-specific `server.env` generation, ACLs and the service lifecycle are in
  [DEPLOYMENT.md](DEPLOYMENT.md).

---

## 6. Git workflow

### 6.1 Branching

Trunk-based. Stage work lands directly on `main` in a small number of coherent commits; risky or long-running work uses a short-lived branch that is merged back. History stays linear: no merge commits from local branches, no force-push.

### 6.2 Commit messages

Conventional Commits, imperative mood, scoped by component:

```text
<type>(<scope>): <summary>

<body: why, not what — the diff already says what>

<footer: references, breaking changes>
```

| Type | Use |
| --- | --- |
| `feat` | New capability |
| `fix` | Defect repair |
| `perf` | Performance change |
| `refactor` | Behaviour-preserving restructure |
| `test` | Test-only change |
| `docs` | Documentation |
| `build` | Build system, dependencies, CI |
| `chore` | Maintenance that fits nothing else |
| `security` | Security-specific hardening |

Scopes: `core`, `agent`, `server`, `web`, `alerts`, `sessions`, `security`, `docs`, `ci`, `packaging`.

Rejected: `update`, `changes`, `fixes`, `final`, `wip`. A commit message that would not explain itself six months later is not finished.

### 6.3 Before every commit

1. `git status` — confirm exactly the intended files.
2. `git diff` — read the whole diff; no debug output, no commented-out code, no `TODO` without an owner.
3. `git diff --check` — no whitespace errors.
4. Secret scan of the staged diff.
5. The full quality gate (§3.1) passes.

### 6.4 Push discipline

HTTPS remotes only. `git fetch` and compare before pushing. Never force-push, never rewrite shared history, never discard others' work. A failed authentication is reported to the user; credentials are never requested in chat.

---

## 7. Code conventions

### 7.1 Rust

- Edition 2024, stable toolchain, `unsafe` denied at the workspace level. `krida-agent`'s Windows platform module and `crates/krida-server/src/service_host.rs` (the `windows-service` macro entry point, D-058) opt in deliberately, with the boundary documented on every block or module header.
- Modules stay focused; a file that grows past roughly 600 lines is usually doing too much.
- Errors: `thiserror` for typed library errors, `anyhow` only in binaries and tests. No `unwrap`/`expect` on paths reachable by external input.
- Public items are documented; internal items are documented when the reason is not obvious from the signature.
- Structured logging (`tracing`) with fields, never string concatenation of values.
- Bounded channels and queues. No unbounded buffering of externally driven data.
- Naming: `snake_case` functions, `CamelCase` types, `SCREAMING_SNAKE_CASE` constants, no abbreviations that require a glossary.

### 7.2 TypeScript / React

- `strict: true`; no `any` without an inline justification comment.
- Components are function components with explicit prop types.
- Server state through the query cache; local UI state through React state. No duplicated authority.
- All network responses are parsed through a schema before use.
- Accessible by default: labelled controls, focus management, keyboard operation, visible focus.

### 7.3 SQL

- Every schema change is a migration. No manual table edits.
- Foreign keys and `CHECK` constraints are required, not optional.
- Indexes exist because a query needs them; cite the query in the migration comment.
- Parameterised statements only.

---

## 8. Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| `linker 'link.exe' not found` | MSVC build tools missing | Install Visual Studio 2022 Build Tools with the C++ workload |
| `npm.ps1 cannot be loaded` | Execution policy | Use `cmd /c "pnpm …"` |
| `unexpected argument 'clippy' found` from `rustup-init` | Components must be passed as repeated `-c` flags | `rustup component add clippy rustfmt` |
| `cargo` not found after install | `PATH` not refreshed | Restart the shell |
| `connection refused` on 5432 | Database container not running | `docker compose up -d` and wait for healthy |
| `curl` fails with "revocation status is unknown" against the venue CA | Private CA has no CRL/OCSP endpoint | Use `curl.exe --cacert venue-ca.pem --ssl-no-revoke` (chain and hostname checks remain on) |
| `KRIDAServer` service stops immediately after install | Malformed `server.env`, missing TLS file, or database unreachable | Read `C:\ProgramData\KRIDA-Server\logs\startup-error.log` and the latest daily log; inspect the install transcript |
| `msiexec` fails with Error 1923 installing the agent MSI | Service account was written as bare `LocalService` | The WiX source uses `NT AUTHORITY\LocalService`; rebuild from the repository source (D-056) |
| Clippy failure only in CI | Different toolchain version | Run `rustup show`; CI and local must match |

---

## 9. Documentation obligations

Every behavioural change updates the document that describes it, in the same commit:

| Change | Document |
| --- | --- |
| Architecture, data model, protocol | `docs/ARCHITECTURE.md` |
| Security control or credential handling | `docs/SECURITY.md` |
| Dependencies, tooling, commands | `docs/DEVELOPMENT.md` |
| Test approach, performance method | `docs/TESTING_STRATEGY.md` |
| Architectural choice with alternatives | `docs/DECISIONS.md` |
| Stage progress, results, limitations | `docs/PROJECT_STATUS.md` |
| Product-level behaviour | `README.md` |
