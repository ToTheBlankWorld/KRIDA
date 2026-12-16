# KRIDA Installation Guide

This guide installs **KRIDA v1.0.0** in a single gaming centre: one Windows server hosting KRIDA
Server, PostgreSQL 16 and the dashboard, and one Windows gaming PC per agent. It is the task-oriented
installation path; the deeper reference material (port contract, LAN naming, PKI custody, backup and
restore details) is in [DEPLOYMENT.md](DEPLOYMENT.md).

If something does not work, start with [TROUBLESHOOTING.md](TROUBLESHOOTING.md). Day-to-day operation is
covered in [ADMINISTRATION.md](ADMINISTRATION.md). Upgrade and compatibility rules are in
[VERSIONING.md](VERSIONING.md).

---

## 1. Supported environment

| Component | Supported for v1.0.0 | Notes |
| --- | --- | --- |
| Server host | Windows 11 x64 (10.0.26300 verified); Windows Server 2022/2025 expected but **not tested** | PowerShell 5.1, admin rights for service installation |
| Gaming PC | Windows 11 x64 (verified on the reference host) | Windows 10/other builds **not tested** |
| Database | PostgreSQL 16, loopback only | Native installation is the target; the development Docker container is not a production deployment |
| Dashboard browser | Microsoft Edge 159 / Google Chrome 158 (both tested in Stage 14) | Firefox and WebKit are **not tested** |
| Server package | `krida-v1.0.0-windows-x64.zip` or the extracted bundle | See [RELEASES.md](RELEASES.md) and [VERSIONING.md](VERSIONING.md) |
| Agent package | `krida-agent.exe` from the release bundle, or `KridaAgent-1.0.0-x64.msi` built from it | MSI requires WiX 3.14.1 to build; neither package is code-signed yet |
| Disk / memory | Small venue deployment fits comfortably on a standard server | Capacity numbers and their limits are in [PERFORMANCE.md](PERFORMANCE.md) |

**Not claimed:** a real multi-machine venue LAN run, native PostgreSQL deployment, physical USB
hardware unplug verification, assistive-technology verification, or code-signed binaries. These are
recorded in [PROJECT_STATUS.md](PROJECT_STATUS.md) known limitations.

---

## 2. Release bundle contents and verification

The release bundle is built by `scripts/release/build-release.ps1` from a clean committed tree. A typical
layout after extracting `krida-v1.0.0-windows-x64.zip`:

```text
krida-v1.0.0-windows-x64/
  bin/
    krida-server.exe
    krida-bootstrap.exe
    krida-agent.exe
  web/                       # built dashboard (index.html and assets)
  config/agent.toml.example  # agent configuration template
  scripts/deploy/            # server install, uninstall, port check, backup/restore
  scripts/package/           # agent MSI build and elevated lifecycle test
  scripts/release/           # bundle verifier
  deploy/windows/agent/      # KridaAgent.wxs MSI source
  docs/                      # product guides
  RELEASE-MANIFEST.json      # version, commit, protocol, target
  SHA256SUMS.txt             # SHA-256 of every file except itself
```

Verify the zip before extracting it. On the machine that receives the release:

```powershell
$zip = 'C:\Deploy\krida-v1.0.0-windows-x64.zip'
$sidecar = Get-Content "$zip.sha256" -TotalCount 1
$expected = ($sidecar -split '\s+')[0].ToLowerInvariant()
$actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash.ToLowerInvariant()
if ($actual -ne $expected) { throw 'Release zip SHA-256 mismatch' }
Write-Host "Verified zip SHA-256: $actual"
Expand-Archive -LiteralPath $zip -DestinationPath 'C:\Deploy'
$bundle = 'C:\Deploy\krida-v1.0.0-windows-x64'
powershell -NoProfile -ExecutionPolicy Bypass -File "$bundle\scripts\release\verify-release.ps1" `
  -Version 1.0.0 -BundleDir $bundle
```

The verifier checks every line of `SHA256SUMS.txt`, rejects unlisted or missing files, validates
`RELEASE-MANIFEST.json`, checks required files exist and rejects key/certificate/database/env/log files
and private-key blocks. A failure means stop: do not install from a modified or incomplete bundle.

**Integrity boundary.** The packages are **not Authenticode or MSI code-signed**. SHA-256 detects
corruption and accidental modification when compared with a trusted sidecar; it does not prove who built
the zip. Obtain the sidecar and zip through a trusted channel and keep both together.

---

## 3. Prepare the server host

### 3.1 Network and names

Plan the server's static LAN address and a venue name before generating certificates. Every name or IP
that a client will use must be in the server certificate SAN list. For example:

```text
Server LAN IP : 192.168.1.10
Venue name    : krida.lan
SAN list      : krida.lan,krida-server.local,192.168.1.10
```

Choose one name-resolution method (in order of preference): a router/DNS A record for `krida.lan`, a
hosts-file entry on the server and gaming PCs, or direct IP access. The product has no mDNS responder.

Ports:

- **TCP 8443** (or chosen HTTPS port): KRIDA Server HTTPS/WSS, inbound from `LocalSubnet` only, firewall
  rule restricted to the server executable.
- **TCP 5432**: PostgreSQL, loopback `127.0.0.1` only. Never open it to the LAN.
- **No inbound port** on gaming PCs; the agent is outbound-only.

### 3.2 PostgreSQL 16

Install PostgreSQL 16 on the server host, bound to loopback, then create one dedicated role and database.
The server runs migrations at startup, so the role must own and be able to create/alter objects in its
database; no superuser is required.

```sql
CREATE ROLE krida_app LOGIN PASSWORD '<choose-a-strong-password>';
CREATE DATABASE krida OWNER krida_app;
```

Confirm `postgresql.conf` restricts `listen_addresses` to localhost/127.0.0.1, `pg_hba.conf` requires
`scram-sha-256` for loopback, and Windows Firewall has no inbound allow rule for TCP 5432. Special
characters in the database password must be percent-encoded inside the connection URL. Keep the URL out
of scripts and command history; pass it via environment or secure parameter.

---

## 4. Install KRIDA Server as a Windows service

Run these steps in an **elevated PowerShell** on the server host. Extract the verified bundle to a
staging folder such as `C:\Deploy\krida-v1.0.0-windows-x64`.

```powershell
$env:KRIDA_DATABASE_URL = 'postgres://krida_app@127.0.0.1:5432/krida'  # insert the percent-encoded password before @
$bundle = 'C:\Deploy\krida-v1.0.0-windows-x64'
powershell -NoProfile -ExecutionPolicy Bypass -File "$bundle\scripts\deploy\install-server.ps1" `
  -PackageDir "$bundle\bin" `
  -WebDir "$bundle\web" `
  -Bind '0.0.0.0:8443' `
  -TlsNames 'krida.lan,krida-server.local,192.168.1.10'
Remove-Item Env:\KRIDA_DATABASE_URL
```

Replace the IP and names with the venue's real values. Note that `-PackageDir` points at `bin\` because
the release bundle keeps binaries in `bin/`; `install-server.ps1` expects `krida-server.exe` and
`krida-bootstrap.exe` directly inside `-PackageDir`, and `-WebDir` points at the bundle's `web\` folder.
It writes `server.env` under `C:\ProgramData\KRIDA-Server`; the database password is stored only in that
ACL-protected file, never in machine-wide environment variables.

What `install-server.ps1` does:

1. Stops and removes any existing `KRIDAServer` service registration (waiting up to 30 s).
2. Copies binaries and dashboard to `C:\Program Files\KRIDA Server`.
3. Creates `C:\ProgramData\KRIDA-Server` with `pki\` and `logs\`. On first install it generates the venue
   CA and server certificate with `TLS names`; on reinstall it **reuses** the existing PKI and never
   regenerates the CA.
4. Applies restrictive NTFS ACLs: data and PKI readable by Administrators/SYSTEM/`LocalService` as
   required, logs writable by `LocalService`, `venue-ca.key` kept away from `LocalService` and users,
   `server.env` restricted to Administrators/SYSTEM and `LocalService` read.
5. Writes `C:\ProgramData\KRIDA-Server\server.env` with the validated runtime configuration.
6. Adds a `LocalSubnet`-scoped inbound firewall rule naming the installed server executable (skipped for
   loopback binds or `-SkipFirewall`).
7. Registers `KRIDAServer` as an automatic `NT AUTHORITY\LocalService` service with failure restart
   actions (5 s, 30 s, 60 s; 24 h reset) and starts it, waiting up to 45 s for `Running`.
8. Writes a transcript to `%TEMP%\krida-server-install.log` and exits non-zero if any assertion fails.

If the script reports failure, read `C:\ProgramData\KRIDA-Server\logs\startup-error.log` and the latest
`krida-server.log.*` file, and see [TROUBLESHOOTING.md](TROUBLESHOOTING.md).

### 4.1 Verify the service

```powershell
& 'C:\Program Files\KRIDA Server\krida-server.exe' service status
curl.exe --silent --show-error --fail --ssl-no-revoke `
  --cacert 'C:\ProgramData\KRIDA-Server\pki\venue-ca.pem' `
  https://krida.lan:8443/healthz
powershell -NoProfile -ExecutionPolicy Bypass -File "$bundle\scripts\deploy\verify-ports.ps1"
```

`/healthz` returns JSON with `product`, `version` (`1.0.0`), `protocol_version` (`1`) and status. The
`--ssl-no-revoke` flag is required on Windows because the private venue CA publishes no CRL/OCSP;
certificate-chain and hostname checks against `--cacert` still run. `verify-ports.ps1` must run elevated.

### 4.2 Create the first owner account

There is no public sign-up. Run the bootstrap binary once on the server host. It refuses to run if any
user already exists, so it cannot reset a forgotten password.

```powershell
$env:KRIDA_DATABASE_URL = 'postgres://krida_app@127.0.0.1:5432/krida'  # with password in URL userinfo
$env:KRIDA_BOOTSTRAP_EMAIL = 'owner@venue.local'
$env:KRIDA_BOOTSTRAP_PASSWORD = '<at-least-12-characters>'
$env:KRIDA_BOOTSTRAP_NAME = 'Venue Owner'
& 'C:\Program Files\KRIDA Server\krida-bootstrap.exe'
Remove-Item Env:\KRIDA_BOOTSTRAP_PASSWORD
Remove-Item Env:\KRIDA_DATABASE_URL
```

Clear any shell history that records environment assignments. Sign in at `https://krida.lan:8443` after
importing `venue-ca.pem` into the owner workstation's Trusted Root store (or use a browser profile that
trusts the venue CA). See [ADMINISTRATION.md](ADMINISTRATION.md) for creating manager, technician and
viewer accounts through the administration API.

---

## 5. Install and enrol a gaming PC agent

### 5.1 Build (or obtain) the agent MSI

The release bundle contains `deploy\windows\agent\KridaAgent.wxs`, `scripts\package\build-agent-msi.ps1`,
`bin\krida-agent.exe` and `config\agent.toml.example`. WiX Toolset 3.14.1 is external and not vendored.
Install its binaries and point the script at the folder containing `candle.exe`, `light.exe` and
`WixUtilExtension.dll`:

```powershell
$bundle = 'C:\Deploy\krida-v1.0.0-windows-x64'
powershell -NoProfile -ExecutionPolicy Bypass -File "$bundle\scripts\package\build-agent-msi.ps1" `
  -WixBin C:\Tools\wix314 `
  -AgentExe "$bundle\bin\krida-agent.exe" `
  -ConfigFile "$bundle\config\agent.toml.example" `
  -Version 1.0.0 `
  -OutputDir C:\Deploy\msi
```

This produces `KridaAgent-1.0.0-x64.msi` and `KridaAgent-1.0.0-x64.msi.sha256`. Verify the sidecar
before copying the MSI to gaming PCs. The MSI is unsigned.

### 5.2 Install the MSI (elevated on each gaming PC)

```powershell
$msi = 'C:\Deploy\KridaAgent-1.0.0-x64.msi'
$expected = (Get-Content "$msi.sha256" -TotalCount 1).Split(' ')[0]
if ((Get-FileHash -Algorithm SHA256 -LiteralPath $msi).Hash.ToLowerInvariant() -ne $expected) {
  throw 'MSI SHA-256 mismatch'
}
Start-Process msiexec.exe -Wait -PassThru -ArgumentList @(
  '/i', "`"$msi`"", '/qn', '/norestart', '/l*v', 'C:\Windows\Temp\krida-agent-install.log')
```

The MSI installs `C:\Program Files\KRIDA Agent\krida-agent.exe`, registers the automatic
`KRIDAAgent` service under `NT AUTHORITY\LocalService` with restart-on-failure actions, seeds
`C:\ProgramData\KRIDA\agent.toml` **only when absent** (never overwritten on upgrade or deleted on
uninstall), and sets the data-directory ACL. It expects a clean machine unless the destination is managed
explicitly; see [DEPLOYMENT.md](DEPLOYMENT.md) for the verification script.

### 5.3 Configure and enrol

1. On the server, copy **only** `C:\ProgramData\KRIDA-Server\pki\venue-ca.pem` to
   `C:\ProgramData\KRIDA\venue-ca.pem` on the gaming PC. Never copy `venue-ca.key` or `server.key`.
2. Issue a single-use enrolment token (label and lifetime 1-720 hours, default 24 hours) through the
   owner/manager API shown in [ADMINISTRATION.md](ADMINISTRATION.md). The plaintext token is displayed
   once and stored only as a hash. There is no token-management screen in the dashboard yet.
3. Edit `C:\ProgramData\KRIDA\agent.toml` on the PC. At minimum in `[server]` set:
   - `url = "https://krida.lan:8443"` (HTTPS is required for any non-loopback host);
   - `ca_cert = 'C:/ProgramData/KRIDA/venue-ca.pem'`;
   - `enrollment_token = "<single-use token>"` for first enrolment;
   - optionally `machine_name = "PC-03"` for a stable fleet label.
4. The service re-reads `agent.toml` every 30 s (`service.reload_secs`). On first successful enrolment
   the agent consumes the token, stores a DPAPI-sealed credential in
   `C:\ProgramData\KRIDA\credential.bin`, and logs a warning that `server.enrollment_token` is still
   present. The agent does not rewrite `agent.toml`; delete the `enrollment_token` line from the file
   once enrolled. The token is single-use, but there is no reason to keep it.
5. Verify locally and on the server:

   ```powershell
   & 'C:\Program Files\KRIDA Agent\krida-agent.exe' status
   & 'C:\Program Files\KRIDA Agent\krida-agent.exe' probe
   ```

   `probe` prints the health file and outbox information without changing state; `outbox_unavailable`
   while the service holds the redb outbox open is expected. In the dashboard the PC appears under
   **Fleet** after the first heartbeat.

For a non-service evaluation or documentation review path (no elevation), see §7.

### 5.4 Uninstall an agent

```powershell
Start-Process msiexec.exe -Wait -PassThru -ArgumentList @(
  '/x', '"C:\Deploy\KridaAgent-1.0.0-x64.msi"', '/qn', '/norestart')
```

This stops and removes the service and binary. `C:\ProgramData\KRIDA` is deliberately preserved
(configuration, logs, outbox, sealed credential). Delete it manually only when retiring the PC or forcing
fresh enrolment after credential revocation. Before retiring a PC, revoke its credential through the API
shown in [ADMINISTRATION.md](ADMINISTRATION.md) so its old credential cannot be reused.

---

## 6. Post-installation checks and next steps

- [ ] Release zip and verifier passed on the server; no forbidden files.
- [ ] `KRIDAServer` service `Running`, account `LocalService`, `service status` reports running.
- [ ] `GET /healthz` over TLS returns `200` with `version: "1.0.0"` and `protocol_version: 1`.
- [ ] `verify-ports.ps1` passes: 8443 only `krida-server`, 5432 loopback only, no agent listener, no
      inbound allow rule for 5432.
- [ ] First owner created; owner can sign in and sees **Overview**, **Fleet**, **Alerts**, **Sessions**,
      **Inventory**, **Events**, **Audit** and **Settings** as appropriate to role.
- [ ] Dashboard assets load from the same origin; no console errors about missing static files.
- [ ] At least one test PC enrolled, appears online, and its peripherals appear in the fleet/PC detail.
- [ ] Backup taken once and restore tested on a scratch database before going live (see below).
- [ ] PKI directory copied to restricted offline backup; CA private key custody understood.

Take a first database backup and test restore before relying on the venue database:

```powershell
# native PostgreSQL client tools on PATH; password via PGPASSWORD or .pgpass
$env:PGPASSWORD = '<database-password>'
powershell -NoProfile -ExecutionPolicy Bypass -File "$bundle\scripts\deploy\backup-database.ps1" `
  -DatabaseUrl 'postgres://krida_app@127.0.0.1:5432/krida' `
  -Output 'D:\Backups\krida-initial.dump'
Remove-Item Env:\PGPASSWORD
```

The restore procedure, server leaf and CA rotation runbooks, operator management, retention settings
and upgrade procedures are in [ADMINISTRATION.md](ADMINISTRATION.md) and [DEPLOYMENT.md](DEPLOYMENT.md).

---

## 7. Portable evaluation path (no elevation; not a production install)

The service/MSI path above requires elevation. For documentation review, demos and evaluation on a
workstation or CI host, the release binaries can be run in the foreground against a scratch database:

```powershell
$bundle = 'C:\Deploy\krida-v1.0.0-windows-x64'
$work = Join-Path $env:TEMP 'krida-eval'
New-Item -ItemType Directory -Force -Path $work | Out-Null

# 1. Generate a fresh venue PKI for this evaluation.
$env:KRIDA_TLS_NAMES = 'localhost,127.0.0.1'
& "$bundle\bin\krida-server.exe" init "$work\pki"
Remove-Item Env:\KRIDA_TLS_NAMES

# 2. Start the server in the foreground with TLS and the built dashboard.
$env:KRIDA_DATABASE_URL = 'postgres://krida@127.0.0.1:5432/krida_eval'  # create this scratch database first
$env:KRIDA_BIND = '127.0.0.1:18443'
$env:KRIDA_TLS_CERT = "$work\pki\server.pem"
$env:KRIDA_TLS_KEY = "$work\pki\server.key"
$env:KRIDA_WEB_DIR = "$bundle\web"
$env:KRIDA_COOKIE_SECURE = 'true'
& "$bundle\bin\krida-server.exe"
```

Use a dedicated scratch database (`krida_eval`); never point evaluation at the venue database. In a
second terminal, bootstrap an owner against that scratch database, then open `https://localhost:18443`
after trusting `$work\pki\venue-ca.pem` or use `curl.exe --cacert` for API checks. Stop the foreground
server with Ctrl+C. Nothing is registered as a service, no firewall rule is created, and no production
state is touched.

The Stage 15 documentation review used this unprivileged release-bundle path on the reference host;
details and what was not re-run (elevated service/MSI installation) are in
[PROJECT_STATUS.md](PROJECT_STATUS.md).

---

## 8. Uninstall the server

Run elevated:

```powershell
$bundle = 'C:\Deploy\krida-v1.0.0-windows-x64'
powershell -NoProfile -ExecutionPolicy Bypass -File "$bundle\scripts\deploy\uninstall-server.ps1"
```

This stops and removes `KRIDAServer`, removes every `KRIDA Server TCP *` firewall rule and removes
`C:\Program Files\KRIDA Server`, while **preserving** `C:\ProgramData\KRIDA-Server` (config, PKI, logs)
by default because deleting the venue CA breaks every enrolled agent. Pass `-RemoveData` only when
retiring the deployment or after backing up the PKI somewhere safe.
