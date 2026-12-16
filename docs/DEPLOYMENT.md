# KRIDA Deployment Guide

This guide is for a venue technician installing KRIDA on a single venue: one Windows server hosting
KRIDA Server and PostgreSQL, and one Windows gaming PC per agent. It documents exactly what the
repository's installation scripts do; where something has not been exercised it says so.

The verified reference environment is Windows 11 (10.0.26300) x64, PowerShell 5.1, PostgreSQL 16,
Rust 1.100.1 (`x86_64-pc-windows-msvc`) and WiX Toolset 3.14.1. Details of the verification runs are
in [PROJECT_STATUS.md §15](PROJECT_STATUS.md).

---

## 1. Topology and ports

```text
        Venue LAN (one subnet)                    Server PC (Windows)
  +---------------------------+            +--------------------------------------+
  | Gaming PC                 |  HTTPS     | KRIDA Server (KRIDAServer service)   |
  | KRIDAAgent service        |----------->|   0.0.0.0:8443/TCP, TLS 1.3         |
  | (outbound only, no ports) |  8443/TCP  |   NT AUTHORITY\LocalService          |
  +---------------------------+            |                                      |
  +---------------------------+            | PostgreSQL 16                        |
  | Owner workstation/browser |----------->|   127.0.0.1:5432/TCP                 |
  +---------------------------+            +--------------------------------------+
```

| Port | Address | Protocol | Purpose | Exposure |
| --- | --- | --- | --- | --- |
| 8443 | Server LAN interface (default bind `0.0.0.0:8443`) | HTTPS + WSS | Dashboard, REST API, agent API, `/healthz` | Inbound from `LocalSubnet`, restricted to `krida-server.exe` |
| 5432 | `127.0.0.1` only | PostgreSQL | Database | Loopback only — no inbound firewall rule |
| none | — | — | KRIDA Agent | Outbound only; it binds no listening socket |

There is no separate health port: `/healthz` is served on the same TLS listener as the API. Port 80 is
not opened and no plaintext HTTP listener is allowed on a routable address (`ensure_listener_is_safe`).

`scripts/deploy/verify-ports.ps1` (elevated) asserts this contract against live sockets and the Windows
firewall:
- something listens on TCP 8443 and every owner is `krida-server`;
- TCP 5432 listens on loopback only;
- `krida-agent` owns no listening socket and `krida-server` opens no port other than the HTTPS port;
- every enabled inbound allow rule covering TCP 8443 or naming `krida-server.exe` has a restricted remote
  scope (never `Any`) and names the installed server executable;
- no enabled inbound allow rule opens PostgreSQL TCP 5432.

The rule created by `install-server.ps1` is named `KRIDA Server TCP <port>`, allows TCP `<port>` from
`LocalSubnet` to `C:\Program Files\KRIDA Server\krida-server.exe` only, on all profiles. Earlier rules
with the prefix `KRIDA Server TCP ` are removed before a new one is added.

> **Firewall caveat.** The verifier treats a port filter that covers the port numerically or by range as
> covering it, but a rule with `LocalPort = Any` and no server program is not attributed to the server
> port. Review any custom `Any`-port allow rules on the host separately; KRIDA does not create them.

---

## 2. PostgreSQL setup

KRIDA requires PostgreSQL 16. It must listen on loopback only and the venue database must not be reachable
from the LAN. A native PostgreSQL 16 installation on the server PC is the target deployment; the
development container (`deploy/dev/docker-compose.yml`) is a developer convenience only and its
credentials must never be reused.

1. Install PostgreSQL 16 on the server PC (or use an existing loopback-only instance).
2. Confirm `postgresql.conf` sets `listen_addresses = 'localhost'` (or `'127.0.0.1'`) and the port is
   5432 unless you choose another. Confirm `pg_hba.conf` requires `scram-sha-256` for `127.0.0.1/32`.
3. Create a dedicated login role and database owned by it. The server applies its migrations at every
   startup, so the role must be able to create and alter objects in its database:

   ```sql
   CREATE ROLE krida_app LOGIN PASSWORD '<choose-a-strong-password>';
   CREATE DATABASE krida OWNER krida_app;
   ```

   No superuser is required by the application. Use a different password in every venue; the password is
   not stored in this repository.
4. Do not open TCP 5432 in Windows Firewall or on the router. `verify-ports.ps1` fails if any enabled
   inbound allow rule covers it.

The connection string is a `postgres://` URL for `krida_app` on `127.0.0.1:5432/krida`. Special
characters in the password must be percent-encoded inside the URL.

---

## 3. Building the server package

```powershell
cargo build --workspace --release
cd web
cmd /c "pnpm install"
cmd /c "pnpm build"
```

`install-server.ps1` expects:
- `krida-server.exe` and `krida-bootstrap.exe` in `-PackageDir` (default `target\release` layout);
- the built dashboard (`index.html` and `assets`) in `-WebDir` (default `web\dist`).

The server runs its database migrations before binding the listener. A migration failure stops startup
rather than serving against a half-migrated database.

---

## 4. Installing KRIDA Server as a Windows service

Run from an **elevated PowerShell**. Pass the database URL through the environment rather than on the
command line so it is not retained in the PowerShell history:

```powershell
$env:KRIDA_DATABASE_URL = 'postgres://krida_app@127.0.0.1:5432/krida'  # insert the percent-encoded password before @
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\deploy\install-server.ps1 `
  -PackageDir E:\KRIDA\target\release `
  -WebDir E:\KRIDA\web\dist `
  -Bind '0.0.0.0:8443' `
  -TlsNames 'krida.lan,krida-server.local,192.168.1.10'
```

Replace the IP and names with the server's real LAN address and names (see §6). The database URL must
include the password as URL userinfo (role, colon, percent-encoded password, `@`, host); it is shown
without the password above so no credential-shaped URL is stored in this guide. To keep the URL out of
the calling process environment as well, omit `$env:KRIDA_DATABASE_URL` and pass `-DatabaseUrl` from a
secure prompt; the script never writes the URL to its transcript.

What the script does:

1. If `KRIDAServer` already exists, stops it and removes the registration (waiting up to 30 s until it is
   gone) because Windows will not replace a running executable.
2. Copies `krida-server.exe`, `krida-bootstrap.exe` and the dashboard into
   `C:\Program Files\KRIDA Server`.
3. Creates `C:\ProgramData\KRIDA-Server` with `pki\` and `logs\`. If `pki\server.pem` is absent, runs
   `krida-server init <pkidir>` with `KRIDA_TLS_NAMES` set to `-TlsNames`; if it is present, the existing
   PKI (including a rollover certificate if one is present) is reused and the CA is never regenerated.
4. Sets directory ACLs:
   - data directory and `pki\`: Administrators and SYSTEM full, `LocalService` read/execute;
   - `logs\`: Administrators and SYSTEM full, `LocalService` modify;
   - grants `LocalService` read on `server.pem` and `server.key`; `venue-ca.key` stays restricted to
     Administrators, SYSTEM and its owner (the generating user).
5. Writes `C:\ProgramData\KRIDA-Server\server.env` with an ACL of Administrators/SYSTEM full and
   `LocalService` read. The file contains:

   ```text
   KRIDA_DATABASE_URL=...
   KRIDA_BIND=0.0.0.0:8443
   KRIDA_TLS_CERT=C:\ProgramData\KRIDA-Server\pki\server.pem
   KRIDA_TLS_KEY=C:\ProgramData\KRIDA-Server\pki\server.key
   KRIDA_WEB_DIR=C:\Program Files\KRIDA Server\web
   KRIDA_LOG_DIR=C:\ProgramData\KRIDA-Server\logs
   KRIDA_COOKIE_SECURE=true
   KRIDA_HEALTH_RETENTION_DAYS=90
   KRIDA_EVENT_RETENTION_DAYS=365
   KRIDA_CREDENTIAL_MAX_AGE_HOURS=1440
   ```

   The file format is `KEY=VALUE`: blank lines and lines beginning `#` are ignored, keys are uppercase
   ASCII letters, digits and underscores, values are not quoted and may contain `=`. Re-running the
   install script rewrites this file from its parameters, so manual edits are lost on upgrade.
6. Adds the inbound firewall rule for the bind port (skipped for loopback binds or `-SkipFirewall`).
7. Runs `krida-server.exe service install` (registers `KRIDAServer`, automatic start,
   `NT AUTHORITY\LocalService`, launch arguments `service run`, failure actions: restart at 5 s, 30 s and
   60 s, reset after 24 h, enabled on non-crash failures) and starts it, waiting up to 45 s for `Running`.
8. Writes a transcript to `-ReportPath` (default `%TEMP%\krida-server-install.log`) and exits non-zero on
   any failed assertion.

### Service control

```powershell
& 'C:\Program Files\KRIDA Server\krida-server.exe' service status
& 'C:\Program Files\KRIDA Server\krida-server.exe' service stop
& 'C:\Program Files\KRIDA Server\krida-server.exe' service start
```

`service install` and `service uninstall` are normally driven by the deployment scripts. The service
reads its configuration only from `%ProgramData%\KRIDA-Server\server.env`; the console entry point
(no arguments) keeps reading process environment variables for development.

### Logs and first startup failure

- Daily rolling logs: `C:\ProgramData\KRIDA-Server\logs\krida-server.log.YYYY-MM-DD`, filter from
  `RUST_LOG` or `info,krida_server=info` default.
- Failures before logging starts (for example a malformed `server.env` or a missing TLS file) are appended
  to `C:\ProgramData\KRIDA-Server\logs\startup-error.log`. `install-server.ps1` prints the tail of this
  file and the latest service log when the service does not reach `Running`.
- Check health over TLS with the venue CA:

  ```powershell
  curl.exe --silent --show-error --fail --ssl-no-revoke `
    --cacert 'C:\ProgramData\KRIDA-Server\pki\venue-ca.pem' `
    https://krida.lan:8443/healthz
  ```

  `--ssl-no-revoke` is required on Windows because the venue CA publishes no CRL or OCSP responder, so
  Schannel reports the revocation status as unknown. Certificate-chain and hostname checks against the
  supplied CA still run.

### First owner account

There is no public sign-up endpoint. Create the first owner once, on the server host, using the bootstrap
binary; it takes the password from the environment and refuses to run when an owner already exists:

```powershell
$env:KRIDA_DATABASE_URL = 'postgres://krida_app@127.0.0.1:5432/krida'  # with the password in the URL userinfo
$env:KRIDA_BOOTSTRAP_EMAIL = 'owner@venue.local'
$env:KRIDA_BOOTSTRAP_PASSWORD = '<at-least-12-characters>'
$env:KRIDA_BOOTSTRAP_NAME = 'Venue Owner'
& 'C:\Program Files\KRIDA Server\krida-bootstrap.exe'
Remove-Item Env:\KRIDA_BOOTSTRAP_PASSWORD
```

Clear the shell history afterwards if the session records environment assignments.

### Uninstall

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\deploy\uninstall-server.ps1
```

Runs elevated. Stops and removes `KRIDAServer`, removes every `KRIDA Server TCP *` firewall rule, deletes
`C:\Program Files\KRIDA Server`, and **preserves** `C:\ProgramData\KRIDA-Server` (config, PKI, logs) by
default because deleting `venue-ca.key` or `venue-ca.pem` breaks every enrolled agent. Pass `-RemoveData`
only when retiring the deployment or after backing up the PKI somewhere safe.

---

## 5. Building and installing the agent MSI

### Build

WiX is not vendored. Download WiX Toolset 3.14.1 binaries (`wix314-binaries.zip` from the
`wixtoolset/wix3` release), extract them to a tools directory, and point the build script at the folder
containing `candle.exe`, `light.exe` and `WixUtilExtension.dll`:

```powershell
cargo build --release -p krida-agent --bin krida-agent
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package\build-agent-msi.ps1 `
  -WixBin C:\Tools\wix314 `
  -Version 0.1.0 `
  -OutputDir target\package
```

It compiles `deploy/windows/agent/KridaAgent.wxs`, links `KridaAgent-<Version>-x64.msi` and writes
`KridaAgent-<Version>-x64.msi.sha256` beside it. The MSI embeds the release executable and
`crates/krida-agent/agent.toml.example`; the build is warning-free. The package is **not digitally
signed** yet, so verify its SHA-256 sidecar before copying it to a gaming PC.

### What the MSI installs

| Item | Behaviour |
| --- | --- |
| `C:\Program Files\KRIDA Agent\krida-agent.exe` | Release agent binary; removed on uninstall |
| `KRIDAAgent` service | `Automatic`, runs as `NT AUTHORITY\LocalService`, restart-on-failure actions (restart at 5 s × 3, reset period 24 h), started at install and stopped on uninstall |
| `C:\ProgramData\KRIDA\agent.toml` | Seeded from `agent.toml.example` **only when absent**, marked never-overwrite/permanent: an upgrade or uninstall never replaces or deletes venue settings |
| `C:\ProgramData\KRIDA` ACL | Explicit `LocalService` read/write/delete/create-child and `Administrators` full control |

Upgrade uses `MajorUpgrade` with `AllowSameVersionUpgrades="yes"`: installing a newer MSI replaces the
binary and service while leaving `agent.toml` untouched.

### Install

Run elevated on each gaming PC:

```powershell
$msi = 'C:\Deploy\KridaAgent-0.1.0-x64.msi'
$expected = (Get-Content "$msi.sha256" -TotalCount 1).Split(' ')[0]
if ((Get-FileHash -Algorithm SHA256 $msi).Hash.ToLowerInvariant() -ne $expected) { throw 'MSI hash mismatch' }
Start-Process msiexec.exe -Wait -PassThru -ArgumentList @(
  '/i', "`"$msi`"", '/qn', '/norestart', '/l*v', 'C:\Windows\Temp\krida-agent-install.log')
```

`msiexec` returns 0 on success; 3010 indicates a required reboot (not expected for this package).

### Configure and enrol the PC

1. Copy **only** `venue-ca.pem` from the server (`C:\ProgramData\KRIDA-Server\pki\venue-ca.pem`) to
   `C:\ProgramData\KRIDA\venue-ca.pem` on the gaming PC. Never copy `venue-ca.key` or `server.key` to a
   gaming PC.
2. Edit `C:\ProgramData\KRIDA\agent.toml` on the PC. At minimum set in `[server]`:
   - `url = "https://krida.lan:8443"` (must be an `https://` URL for a non-loopback host);
   - `ca_cert = 'C:/ProgramData/KRIDA/venue-ca.pem'`;
   - `enrollment_token = "<single-use token from the server>"` for first enrolment;
   - optionally `machine_name = "PC-03"` to give the fleet a stable label.
3. Issue a single-use enrolment token on the server (owner/manager API or operator script; the token is
   shown once and stored only as a SHA-256 hash). The agent consumes it on the first successful
   registration, mints its credential sealed with DPAPI (machine scope) in
   `C:\ProgramData\KRIDA\credential.bin`, and removes `enrollment_token` from its active configuration.
   After enrolment the token line can be deleted from `agent.toml`.
4. The service reloads `agent.toml` every `service.reload_secs` (30 s default). Verify locally:

   ```powershell
   & 'C:\Program Files\KRIDA Agent\krida-agent.exe' status
   & 'C:\Program Files\KRIDA Agent\krida-agent.exe' probe
   ```

   `probe` prints the health file and outbox (it reports `outbox_unavailable` while the service holds the
   redb outbox open — that is expected, not a fault).

### Uninstall

```powershell
Start-Process msiexec.exe -Wait -PassThru -ArgumentList @(
  '/x', '"C:\Deploy\KridaAgent-0.1.0-x64.msi"', '/qn', '/norestart')
```

This stops and removes the service and removes `krida-agent.exe` and its install directory.
`C:\ProgramData\KRIDA` — `agent.toml`, logs, outbox and sealed credential — is deliberately preserved.
Delete it manually only when the PC is being retired, or to force fresh enrolment after revoking its
credential.

### Rotate an agent credential

Revoke the PC's credential in the dashboard (the next agent request receives `401`, the agent deletes
`credential.bin` and stops calling), remove the old `credential.bin` if it remains, issue a new
single-use token and add it to `agent.toml`. The service reloads and re-enrols.

---

## 6. LAN naming, certificates and CA custody

### Name resolution

The product does not run an mDNS responder. Choose one of these, in order of preference:

1. **Router DNS A record** (recommended): map a venue name such as `krida.lan` to the server's static
   LAN IP on the venue router or DNS server. A static IP or DHCP reservation for the server is required.
2. **Hosts file entry** on the owner workstation and gaming PCs:
   `192.168.1.10 krida.lan`.
3. **Direct IP address** — named access is convenience, never a requirement for the certificate, provided
   the address is included in the certificate SANs.

Every name and IP the client will use must be in the server certificate's subjectAltName list. The
default when `KRIDA_TLS_NAMES` is unset is only `localhost`, which is never valid for a venue LAN. Include
the DNS name(s), the NetBIOS/computer name if used, and the LAN IP address, for example:
`KRIDA_TLS_NAMES='krida.lan,krida-server.local,192.168.1.10'`.

### Venue PKI

`krida-server init` (called by `install-server.ps1` on first install) generates:

| File in `C:\ProgramData\KRIDA-Server\pki` | Contents | Custody |
| --- | --- | --- |
| `venue-ca.pem` | Venue root CA certificate (10-year validity, SHA-256 fingerprint printed) | Public; distribute to agents and owner trust stores |
| `venue-ca.key` | CA private key (not passphrase-protected) | Server host only; Administrators/SYSTEM/owner |
| `venue-ca-cross.pem` | New CA certificate cross-signed by the old CA; present only while a CA rollover is in progress | Server host only; contains no private key and is never copied to agents |
| `server.pem` | Server certificate chain (2-year leaf, issued by the venue CA; followed by the cross-signed CA during a rollover) | Public |
| `server.key` | Server private key | Server host; Administrators/SYSTEM/owner and `LocalService` read after deployment |

The server certificate lifetime is two years from generation; the CA lifetime is ten years.
The fingerprint printed by `init` and `rotate-server` is the SHA-256 of the **CA certificate DER**, not
the server leaf, so it can be compared directly with the `venue-ca.pem` delivered to agents. `rotate-ca`
prints both the old and the new CA fingerprint, and `retire-ca` prints the current CA fingerprint.

**Trusting the CA on the owner workstation.** Import `venue-ca.pem` into Trusted Root Certification
Authorities for the operator account or Local Machine (`certutil -addstore -user Root venue-ca.pem` for
the current user, or `certutil -addstore Root venue-ca.pem` elevated for all users), then open
`https://krida.lan:8443`. Agents do not use the Windows trust store; they trust only the file named by
`server.ca_cert`.

**Renewing or changing SANs without re-enrolling agents.** Use `rotate-server` with the same PKI
directory. It reads the existing CA, signs a new server key and leaf with the supplied names, keeps the CA
and its fingerprint unchanged, and never rewrites the CA files. During a CA rollover it also appends the
cross-signed CA certificate from `venue-ca-cross.pem` to `server.pem`, so old-root and new-root trust both
survive a leaf renewal:

```powershell
# Elevated on the server. Set the full SAN list — omitting KRIDA_TLS_NAMES yields localhost only.
$env:KRIDA_TLS_NAMES = 'krida.lan,krida-server.local,192.168.1.10'
& 'C:\Program Files\KRIDA Server\krida-server.exe' rotate-server 'C:\ProgramData\KRIDA-Server\pki'
```

Then restart `KRIDAServer`. The new `server.key` is written with the generator's restricted ACL, which
does **not** include `LocalService`; re-grant read access before starting the service, or re-run
`install-server.ps1` (which reuses the existing PKI and reapplies ACLs):

```powershell
icacls 'C:\ProgramData\KRIDA-Server\pki\server.pem' /grant '*S-1-5-19:(R)'
icacls 'C:\ProgramData\KRIDA-Server\pki\server.key' /grant '*S-1-5-19:(R)'
```

**Replacing the venue CA without re-enrolling the fleet (cross-signed rollover).** The venue CA can be
replaced in two explicit steps so agents keep working while the new root is distributed. Take an offline
backup of the `pki\` directory before starting: `rotate-ca` replaces the old CA key, so reverting after it
runs requires restoring that backup. Do not delete `venue-ca.key` as a "renewal".

1. **Rotate with `rotate-ca`.** Elevated on the server, set the full SAN list and run `rotate-ca`. It
   generates a new CA key, a new self-signed root (new subject name, printed fingerprint) written to
   `venue-ca.pem`, a cross-signed copy of the new CA signed by the old CA in `venue-ca-cross.pem`, and a
   new server leaf/key under the new CA. `server.pem` holds the leaf followed by the cross-signed CA. The
   command writes every file through staged temporary files and restores the previous files if staging or
   replacement fails.

   ```powershell
   $env:KRIDA_TLS_NAMES = 'krida.lan,krida-server.local,192.168.1.10'
   & 'C:\Program Files\KRIDA Server\krida-server.exe' rotate-ca 'C:\ProgramData\KRIDA-Server\pki'
   ```

   Re-grant `LocalService` read access on the new `server.pem` and `server.key` (or re-run
   `install-server.ps1`, which reuses the existing PKI and reapplies ACLs), then restart `KRIDAServer`.
   Record the printed old and new CA fingerprints. Agents pinned to the old root now validate
   leaf → cross-signed CA → old root; agents given the new root validate the leaf directly. A second
   `rotate-ca` is refused until `retire-ca` runs.

2. **Distribute the new root.** Replace `C:\ProgramData\KRIDA\venue-ca.pem` on every gaming PC with the
   new `C:\ProgramData\KRIDA-Server\pki\venue-ca.pem` from the server and restart `KRIDAAgent` (or the PC)
   so the agent rebuilds its pinned TLS client; agents that have not restarted keep working through the
   old root during the overlap. On the owner workstation, import the new root into Trusted Root
   Certification Authorities and remove the old venue root when convenient. Never copy `venue-ca.key` or
   `server.key` to an agent.

3. **Retire the old root with `retire-ca`.** Once every gaming PC and browser trusts the new root, run:

   ```powershell
   & 'C:\Program Files\KRIDA Server\krida-server.exe' retire-ca 'C:\ProgramData\KRIDA-Server\pki'
   ```

   `retire-ca` validates the rollover certificate against the current root and the server chain, rewrites
   `server.pem` to the leaf alone, and deletes `venue-ca-cross.pem`. Re-grant `LocalService` read on
   `server.pem` if needed and restart `KRIDAServer` so the listener stops presenting the cross-signed
   certificate. Agents still pinned to the old root then fail the TLS handshake until given the new
   `venue-ca.pem` and restarted; they do not need to re-enrol. `retire-ca` also accepts a leaf-only
   `server.pem` while `venue-ca-cross.pem` remains, so a partially completed retirement can be re-run.

If `rotate-ca` reports invalid or mismatched rollover state, stop and diagnose before deleting anything:
the commands verify that the CA key matches its certificate and refuse malformed or unknown rollover
certificates. The installed service flow for these commands was not exercised elevated on this host
(only the library and CLI commands were run); see `PROJECT_STATUS.md` §34.

**CA custody.** `venue-ca.key` is the trust anchor for every enrolled agent. Keep it on the server host
only, do not include it in workstation images, and back it up separately under restricted storage (see
§7). The key has no passphrase; host compromise is CA compromise — isolate the host, preserve evidence,
replace the CA and re-pin or re-enrol the fleet.

**Backup of PKI.** Losing `venue-ca.pem` prevents agents from being provisioned/trusted; losing
`venue-ca.key` prevents renewing or rotating leaves under the existing CA. Back up the whole `pki\`
directory (including keys and `venue-ca-cross.pem` while a rollover is in progress) encrypted/offline,
separate from database backups, and restrict the backup ACL. Restoring a PKI backup does not disturb
enrolled agents when the CA matches what they pin.

**Private CA and revocation checks.** The venue CA publishes no CRL or OCSP endpoint. Browsers accept it
once imported into their trust store; `curl.exe` on Windows needs `--ssl-no-revoke` together with
`--cacert venue-ca.pem`.

---

## 7. Backup, restore and upgrade

All database backup/restore scripts default to operating on a running database; **stop the KRIDAServer
service before a restore**.

### 7.1 Backup

`scripts/deploy/backup-database.ps1` writes a PostgreSQL custom-format dump (`pg_dump -Fc`), atomically
via a temporary file, with a SHA-256 sidecar (`<backup>.sha256`). It contains audit entries, password hashes
and agent credential digests, so the output ACL is restricted to the current user, Administrators and
SYSTEM unless `-SkipAclHardening` is passed for a share whose ACL you manage another way.

Native tools on PATH (password supplied through `PGPASSWORD` or `.pgpass`, not in the URL argument):

```powershell
$env:PGPASSWORD = '<database-password>'
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\deploy\backup-database.ps1 `
  -DatabaseUrl 'postgres://krida_app@127.0.0.1:5432/krida' `
  -Output 'D:\Backups\krida-2026-12-15.dump'
Remove-Item Env:\PGPASSWORD
```

Docker transport (development/verification only, no password on the container's local socket):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\deploy\backup-database.ps1 `
  -DockerContainer krida-postgres-dev -DockerUser krida -DockerDatabase krida `
  -Output 'D:\Backups\krida-2026-12-15.dump'
```

`-Force` overwrites an existing output. The script refuses to treat an empty dump as success. Keep the
`.sha256` sidecar beside the dump and copy both off the server to access-controlled media; take backups
on a schedule that matches the venue's tolerance for lost events (for example after closing each day and
before every upgrade).

### 7.2 Restore

```powershell
# Stop the service so it holds no connections and cannot migrate while the restore runs.
& 'C:\Program Files\KRIDA Server\krida-server.exe' service stop

$env:PGPASSWORD = '<database-password>'
# -RecreateDatabase: drop and recreate the target database first (recommended for a clean restore).
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\deploy\restore-database.ps1 `
  -DatabaseUrl 'postgres://krida_app@127.0.0.1:5432/krida' `
  -BackupFile 'D:\Backups\krida-2026-12-15.dump' -RecreateDatabase

# Or -Clean: pg_restore --clean --if-exists into an existing database (in-place overwrite).
# powershell ... -BackupFile ... -Clean

Remove-Item Env:\PGPASSWORD
& 'C:\Program Files\KRIDA Server\krida-server.exe' service start
```

The script:
- verifies the SHA-256 sidecar when present (a mismatch fails the restore; without a sidecar it warns);
- checks the archive starts with the `PGDMP` magic bytes;
- runs `pg_restore --no-owner --no-privileges --exit-on-error` (adding `--clean --if-exists` with
  `-Clean`);
- with `-RecreateDatabase` in native mode uses `psql` against the `postgres` maintenance database to
  `DROP DATABASE ... WITH (FORCE)` and `CREATE DATABASE`; in Docker mode uses `dropdb --force`/`createdb`.

Without `-RecreateDatabase` or `-Clean`, the target database must exist and be empty; restoring into a
populated schema fails instead of merging two histories. Because the script uses `--no-owner
--no-privileges`, objects belong to the restoring role; use the same `krida_app` role that serves the
application or grant it ownership/privileges afterwards. When restoring onto a fresh server, grant
`LocalService` access only through `install-server.ps1`/`server.env` as usual — the database role does
not change file ACLs.

Stopping the service is mandatory: the server applies migrations at startup and may hold connections.
Restore with a role allowed to create schema objects. After restarting, check `GET /healthz` and sign in.

### 7.3 Upgrade

Both the server and the agent preserve configuration and identity across an upgrade.

**Server upgrade**

1. Take a database backup (§7.1) and copy `C:\ProgramData\KRIDA-Server\pki` (and `server.env` if you
   customised it) to safe storage.
2. Build the new release binaries and dashboard (§3), or unpack the new release package.
3. Run `install-server.ps1` again with the same parameters (including the same `-TlsNames` — ignored
   when PKI exists, but keep the invocation consistent). It stops and removes the old service registration,
   replaces binaries and web assets, reuses the existing PKI and CA fingerprint, rewrites `server.env`,
   reaffirms ACLs and firewall rule, registers and starts the service. Migrations run automatically at
   startup.
4. Verify `GET /healthz` over TLS, sign in, and check logs. Enrolled agents continue to trust the
   unchanged CA; no re-enrolment is needed.
5. If the new build fails and a migration must be reversed, stop the service, reinstall the previous
   binaries with `install-server.ps1`, and restore the pre-upgrade database backup (§7.2). Keep the old
   package and the backup until the new build has run successfully.

**Agent upgrade**

Build a new MSI with the new `-Version`, verify its SHA-256 sidecar, and install it elevated on each PC
(`msiexec /i`). `MajorUpgrade` replaces the service and binary while `agent.toml` is never overwritten;
the service restarts automatically. Agent credentials in `C:\ProgramData\KRIDA\credential.bin` are
preserved. If you need a configuration change on all PCs, edit `agent.toml` separately; the MSI will not
overwrite it.

---

## 8. Automated verification

Three elevated scripts verify the deployment pieces and exit non-zero on any failure:

| Script | Purpose | Notes |
| --- | --- | --- |
| `scripts/package/build-agent-msi.ps1` | Build the MSI and SHA-256 sidecar | Needs WiX 3.14 `-WixBin`; fails on bad version, missing tools or missing binary |
| `scripts/package/test-agent-msi.ps1 -MsiPath <path>` | Clean install, service account/start/failure actions, seeded config/ACL, running health sample/log, silent uninstall, config preserved | Needs an elevated shell and clean machine (`%ProgramData%\KRIDA` absent unless `-ForceClean`); refuses non-elevated |
| `scripts/deploy/test-server-deployment.ps1` | Runs `install-server.ps1`, checks service/account/failure actions, ACLs, `server.env`, TLS health with the venue CA, log, `verify-ports.ps1`, reinstall preserving PKI, then uninstalls with `-RemoveData` | Needs elevated shell, clean machine, release package, built `web/dist` and reachable `KRIDA_DATABASE_URL` (dev PostgreSQL on loopback) |
| `scripts/deploy/verify-ports.ps1` | Port and firewall enumeration against a running deployment | Elevated so all firewall filters and process owners are visible |

The Stage 13 verification transcripts recorded:
- MSI built with WiX 3.14.1, 4,018,176 bytes, warning-free, embedded executable and seed config hashes
  matching the release binary and `agent.toml.example`; clean install and uninstall passed every assertion
  including `sc qfailure` showing `RESTART -- Delay = 5000 milliseconds` and reset 86 400 s.
- Server deployment verification passed every assertion: `LocalService` service account, failure delays
  5 s / 30 s / 60 s, directory and file ACLs, TLS `/healthz` with the venue CA for `localhost` and
  `127.0.0.1`, refusal without the CA, plaintext refusal on 8443, daily log written, `verify-ports.ps1`
  passing (8443 owned only by `krida-server`, 5432 loopback only, no agent listener, no inbound rule for
  5432), reinstall preserving CA cert/key and server leaf by hash, uninstall removing service, rule,
  binaries and data.
- Backup/restore verified against fresh PostgreSQL databases with a marker row: dump 46,124 bytes,
  SHA-256 sidecar matched on restore, `-RecreateDatabase` and `-Clean` both restored the marker, 16 tables
  present, negative cases (bad sidecar, non-archive, missing mode) failed with non-zero exit, and a server
  started on the restored database answered `/healthz`.

Known gaps in the automated coverage are listed in [PROJECT_STATUS.md §15.8](PROJECT_STATUS.md): the MSI
is unsigned and in-place MSI upgrade (`-UpgradeMsiPath`) was not run; the backup/restore verification used
the Docker container rather than native `pg_dump`/`pg_restore` binaries; and no deployment has been
exercised on a real multi-machine venue LAN yet.
