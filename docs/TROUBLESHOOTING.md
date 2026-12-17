# KRIDA Troubleshooting Guide

Use this guide when installation, sign-in, agent enrolment, monitoring or maintenance does not behave as
expected. Work from the first failing layer outwards: server process -> TLS -> database -> authentication
-> agent -> device/events -> alerts -> dashboard. Record what you changed and keep logs redacted.

**Never send** `server.env`, `agent.toml`, `venue-ca.key`, `server.key`, `credential.bin`, database dumps,
raw evidence files with session cookies/tickets, or cookie jars to a support channel. Logs may still
contain internal paths and identifiers; redact account names and hostnames as appropriate.

Reference locations:

| Item | Path / command |
| --- | --- |
| Server binary/logs | `C:\Program Files\KRIDA Server\krida-server.exe`; `C:\ProgramData\KRIDA-Server\logs\` |
| Server pre-log failure | `C:\ProgramData\KRIDA-Server\logs\startup-error.log` |
| Server config | `C:\ProgramData\KRIDA-Server\server.env` |
| Venue PKI | `C:\ProgramData\KRIDA-Server\pki\` |
| Agent binary/logs | `C:\Program Files\KRIDA Agent\krida-agent.exe`; `C:\ProgramData\KRIDA\logs\` |
| Agent config/state | `C:\ProgramData\KRIDA\agent.toml`, `health.json`, `credential.bin`, `outbox.redb` |
| Installer transcripts | `%TEMP%\krida-server-install.log`, `%TEMP%\krida-port-verification.log` |
| Service commands | `krida-server.exe service status|start|stop`; `krida-agent.exe status|probe` |

---

## 1. Server fails to start or the service will not stay running

**Symptoms:** `install-server.ps1` fails; `service status` is Stopped; `msc` shows restarts; `/healthz`
does not answer.

**Checks and fixes:**

1. Read the last lines of `C:\ProgramData\KRIDA-Server\logs\startup-error.log`. Failures before logging
   starts (malformed `server.env`, missing TLS file, bad path) are recorded there.
2. Read the newest `C:\ProgramData\KRIDA-Server\logs\krida-server.log.*`. Look for configuration,
   database connection, migration or bind errors.
3. Verify `server.env`: `KEY=VALUE`, no quotes, keys `[A-Z0-9_]+`, no stray spaces in keys. Required
   `KRIDA_DATABASE_URL` must be a `postgres://` URL with any special characters percent-encoded.
   `KRIDA_TLS_CERT` and `KRIDA_TLS_KEY` must be set together. `KRIDA_COOKIE_SECURE` must be `true` or
   `false`. `KRIDA_OFFLINE_AFTER_SECS` must not be shorter than `KRIDA_HEARTBEAT_SECS`.
4. Confirm PostgreSQL is running on `127.0.0.1:5432`, the role/database exist, and the role can connect
   and create objects in its database (migrations run at every start and a failure stops startup). Check
   `pg_hba.conf` uses `scram-sha-256` for loopback and the password in the URL matches.
5. Confirm the TLS files exist and `LocalService` can read `server.pem` and `server.key`. If
   `rotate-server`, `rotate-ca` or `retire-ca` was just run, its rewritten key or certificate ACL may not
   include `LocalService`; re-grant read or re-run `install-server.ps1`, then restart. Check
   `venue-ca.pem`/`venue-ca.key` were not deleted and that `venue-ca-cross.pem` exists only during a
   rollover.
6. Confirm the bind port is free: another process listening on 8443 prevents startup. Check with
   `Get-NetTCPConnection -LocalPort 8443 -State Listen`. Stop the conflicting process or choose another
   port and update the firewall rule via `install-server.ps1`.
7. Confirm the service runs as `NT AUTHORITY\LocalService` and starts automatically:
   `sc.exe qc KRIDAServer`; `sc.exe qfailure KRIDAServer`.
8. Confirm the server was not started in console mode from a shell with stale environment variables. The
   service ignores process environment and reads only `server.env`.

---

## 2. `/healthz`, browser TLS or certificate problems

**Symptoms:** `curl` reports certificate verify failure or revocation unknown; browser shows certificate
warning; dashboard cannot load.

- **Revocation unknown on Windows curl:** add `--ssl-no-revoke`. The private venue CA publishes no
  CRL/OCSP. Keep `--cacert venue-ca.pem`; never use `-k`/`--insecure` except for a documented throwaway
  loopback harness.
- **Wrong CA / unknown authority:** confirm you are using `C:\ProgramData\KRIDA-Server\pki\venue-ca.pem`
  from this venue. On the owner workstation, import it into Trusted Root Certification Authorities
  (`certutil -addstore -user Root venue-ca.pem`) and reopen the browser.
- **Hostname mismatch:** the browser/agent must use a name or IP present in the server certificate SANs.
  The default PKI without `KRIDA_TLS_NAMES` includes only `localhost`; a venue LAN name must be listed.
  Check the certificate SANs, then reissue the leaf with `krida-server.exe rotate-server` and the full
  `KRIDA_TLS_NAMES`, reapply `LocalService` read ACLs and restart. Agents do not need re-enrolment when
  the CA is unchanged.
- **Name does not resolve:** use the router DNS entry, hosts file, or the IP address included in SANs.
  KRIDA does not run mDNS.
- **Certificate expired:** server leaf is valid 2 years and CA 10 years. Inspect with
  `certutil -dump server.pem`; renew the leaf via `rotate-server` without changing the CA.
- **CA rollover in progress or agents fail after `retire-ca`:** `venue-ca-cross.pem` means `rotate-ca`
  ran and `retire-ca` has not completed. Old-root-pinned agents continue to validate through the
  cross-signed CA until retirement; after `retire-ca` and a server restart they fail TLS until the new
  `venue-ca.pem` is copied to `C:\ProgramData\KRIDA\venue-ca.pem` and `KRIDAAgent` is restarted. Do not
  re-enrol; do not copy `venue-ca.key` or `server.key` to agents. If `rotate-ca` refuses, it reports a
  CA/key mismatch, an existing rollover (`run retire-ca first`) or invalid rollover state; stop and
  diagnose rather than deleting files, and restore the pre-rotation `pki` backup if reverting.
- **Plaintext HTTP fails:** expected. The server refuses plaintext on a routable bind. Use HTTPS.

---

## 3. Sign-in and authorisation problems

| Symptom | Likely cause / check | Resolution |
| --- | --- | --- |
| `401 invalid_credentials` | Wrong email/password, deactivated account, or missing first owner | Use the exact email (case-insensitive) and password; check account `is_active` in `GET /api/v1/users`; create first owner with `krida-bootstrap.exe` only when no user exists |
| `429 too_many_attempts` with `Retry-After` | Login throttle after repeated failures for that email | Wait for `Retry-After` seconds; do not hammer. The backoff starts 15 min and doubles to a 1 h cap. A server restart clears in-memory throttles, but do not use that as a routine workaround |
| Login succeeds but API returns `401` | Cookie not stored or not sent; used `http://` when Secure cookie required; session expired; account deactivated | Use HTTPS on the same host; check time; sign in again; verify account active |
| Login succeeds but routes return `403 permission_denied` | Role lacks the permission | Check the role matrix in [ADMINISTRATION.md](ADMINISTRATION.md); use an account with the needed permission. The server is authoritative; hidden UI is not the control |
| Dashboard redirects to `/login` | No valid session or cookie rejected | Sign in; check browser allows cookies for the server origin and trusts the venue CA |
| Cookie lost on server restart | Sessions are stored in PostgreSQL and survive restart; the cookie is `HttpOnly`, `SameSite=Strict`, `Secure` when `KRIDA_COOKIE_SECURE=true` | Confirm `KRIDA_COOKIE_SECURE` matches your scheme; keep HTTPS. Session TTL defaults 12 h |
| Cross-site request refused | `SameSite=Strict` and origin protections | Use the dashboard same-origin; do not embed or script cross-site |
| `400 invalid_current_password` on Change password | Wrong current password (or empty/over-long current password); the server rejects the change inline | Re-enter the exact current password. Repeated wrong attempts consume the per-email login throttle and then return `429 too_many_attempts` with `Retry-After`; wait before retrying |
| `400 password_unchanged` / `weak_password` on Change password | New password equals the current password or is outside 12-256 characters | Choose a different password of 12-256 characters |
| Forgot password / no reset | There is no administrative password reset or email recovery; bootstrap is first-run only. A signed-in operator changes their own password from the account menu | Use another owner account to create a replacement operator and deactivate the inaccessible account; if every owner credential is lost, recovery is not a supported self-service path |

Check the server log for `login failed` / `login blocked by throttle` entries; passwords are never
written to logs.

---

## 4. Agent will not enrol

**Symptoms:** PC never appears in Fleet; agent logs show enrolment/TLS/HTTP errors; `credential.bin`
absent.

1. `krida-agent.exe status` and `krida-agent.exe probe` on the PC. Read
   `C:\ProgramData\KRIDA\logs\krida-agent.log.*`.
2. Verify `agent.toml` `[server]` has `url` with `https://` for a non-loopback host, a valid `ca_cert`
   path to a readable `venue-ca.pem` from this venue, and a current `enrollment_token`.
3. Confirm the token is pending in **Administration -> Enrolment tokens** or through
   `GET /api/v1/enrollment-tokens`, which lists `pending`, `used` or `expired`.
   Tokens are single-use; an expired or used token needs a fresh one. Tokens default to 24 hours
   (1-720 allowed). The plaintext token is shown only once at creation; a lost token cannot be
   retrieved, so issue another.
4. Confirm the PC can reach the server name/IP on the HTTPS port and the server firewall rule allows
   `LocalSubnet`; test from the PC:
   `curl.exe --ssl-no-revoke --cacert C:\ProgramData\KRIDA\venue-ca.pem https://krida.lan:8443/healthz`.
5. Check the PC clock. A large clock skew breaks TLS and token expiry checks. Use a valid date/time.
6. Confirm the agent binary and server are compatible protocol versions (both v1.0.0 are protocol 1).
   A protocol mismatch is refused rather than silently misinterpreted.
7. After changing `agent.toml`, wait up to `service.reload_secs` (30 s) or restart the service. An invalid
   config is logged and the previous configuration remains active; check for the parse error.
8. Confirm `server.env` has the correct database and the server is healthy; logs show enrolment activity
   without secrets.

---

## 5. Agent offline, unresponsive, or stopped reporting

**Symptoms:** PC shown offline; `pc_offline` alert; `agent_unresponsive` alert; events stop.

- Confirm the `KRIDAAgent` service is running: `krida-agent.exe status` and `Get-Service KRIDAAgent`.
  Service failure actions restart it after 5 s, 30 s and 60 s.
- Read the latest agent log and `health.json`. Check outbox depth and dropped counters. A full disk or
  denied write to `C:\ProgramData\KRIDA` degrades the agent; check free space and ACLs
  (`LocalService` modify, Administrators full).
- Check the network path and server health; the agent uses bounded retries (2 s base to 300 s ceiling)
  and drains its outbox after reconnection without loss for accepted batches. A lost acknowledgement can
  replay duplicates, which the server deduplicates by event id.
- Confirm heartbeat config matches server policy. Defaults: agent `heartbeat_secs = 15`, server
  `KRIDA_HEARTBEAT_SECS = 15`, offline threshold `KRIDA_OFFLINE_AFTER_SECS = 45`. If the server advertises
  a longer interval, its answer wins. Making the offline threshold shorter than the heartbeat interval
  is refused.
- If the PC credential was revoked, the agent receives `401 unauthorized`, deletes `credential.bin` and
  either re-enrols if an `enrollment_token` is still configured or stops calling in the terminal
  `Rejected` state. Issue a new token, then configure/re-enrol (or restart the agent after configuring
  the token).
- If the credential reached the server's `KRIDA_CREDENTIAL_MAX_AGE_HOURS` ceiling, the agent log reports
  `credential_expired` and schedules a rotation; it should recover automatically on the next poll without
  deleting `credential.bin` or re-enrolling. If it keeps failing, check connectivity, server logs and the
  agent's `credential.bin` ACL. A revoked PC is different: it cannot rotate back into a live credential.
- If the PC was decommissioned or renamed, revoke its credential so stale state is explicit.
- `OUTBOX FULL`/overflow: security events are not evicted by the cap; low-value telemetry is evicted up
  to limits and loss is counted. Drain requires server connectivity. The outbox file is compacted at
  startup and hourly when it is at least 4 MiB and `redb` reports more than twice the stored payload
  plus 512 KiB of fragmented or free space (D-070). A smaller or mostly live file may keep its
  high-water mark; the documented budget is ~38 MiB at 50 000 events.

---

## 6. Peripherals are not detected or events are missing

**Symptoms:** a mouse/keyboard/headset is unplugged or plugged in but Fleet/PC detail and Events do not
show it, or a `peripheral_removed` alert does not appear.

- Confirm the device appears in the agent's inventory/PC detail at all. Unknown or composite/wireless
  devices can have ambiguous identity; `topology:` devices without a serial cannot enter the asset
  register. This is a documented device-identity limitation, not a server fault; physical USB unplug and
  port-change behaviour has not been verified on physical hardware in this repository (unit tests and
  software device changes only).
- Presence settle times intentionally filter noise: default arrival settle 2000 ms, removal settle
  3000 ms, silent disappearance grace 15000 ms. A quick reseat is a reconnect, not a theft. A device that
  vanishes without a notification can take up to the grace period before being reported.
- Alert timing adds the rule's verification window (default 20 s for `peripheral_removed`) and the
  periodic sweep alignment plus cooldown 300 s. A removal may take tens of seconds to raise an alert by
  design. Check **Settings -> Alert rules** that the rule is enabled and its verification/cooldown are
  appropriate.
- Check **Events** search for `device_connected` / `device_disconnected` / `unknown_device` and the PC
  health/outbox. If the server was down, the agent queues events and drains after restart; verify outbox
  drain.
- Confirm the PC is online and its credential valid; events from a revoked PC are refused.
- Check whether the device is in the asset register and assigned correctly; `attention=true` surfaces
  mismatches. Alerts fire for event rules regardless of register ownership, but desk checks use the
  register.
- If the service was installed from the MSI, confirm `agent.toml` in `ProgramData` is the file being
  read and the service restarted/reloaded after edits.

---

## 7. Alerts do not appear or do not update live

- Open **Alerts** and check the top-bar live badge. If it says Reconnecting/Offline, check the network and
  sign-in; the WebSocket uses a single-use ticket and reconnects with a fresh ticket.
- New alerts also appear on refresh if the live socket is down; live push is an optimisation, not the
  only read path.
- Check **Settings -> Alert rules**: `enabled`, `severity`, verification seconds, cooldown seconds.
  Disabling a rule stops new alerts; it does not delete existing ones.
- `pc_offline` uses the offline threshold and sweep; `peripheral_removed` uses verification + sweep;
  `unknown_device` fires per rule; `agent_unresponsive` is a rule; `tamper_suspected` has no producer.
- Check alert state filters: default queue may show open alerts; an already acknowledged/resolved alert
  appears under its state filter and in history.
- A removal alert can auto-resolve when the device reattaches; check alert history for the system
  transition rather than assuming the alert vanished.
- For session disconnection alerts, confirm the disconnection policy is enabled and a session is active
  on that PC; the policy never ends sessions or restricts PCs.

---

## 8. Dashboard fails to load or shows stale assets

- Confirm `KRIDA_WEB_DIR` (service: `C:\Program Files\KRIDA Server\web`) contains `index.html` and
  `assets\`. A missing dashboard installed alongside the server cannot be served; reinstall with
  `-WebDir` pointing at the extracted bundle's `web` folder or copy the built `web` directory and
  reapply ACLs via `install-server.ps1`.
- Check `/healthz` works; if the API is down the SPA cannot authenticate.
- A missing asset returns `404` JSON rather than HTML; the content-type-aware CSP is applied to
  `text/html` only. Browser console errors about CSP or missing assets usually mean a mismatched or
  incomplete `web` directory.
- Hard-refresh after upgrading the server to load new asset hashes; old hashed assets may remain in the
  browser cache.
- If only some screens are missing, check the role permissions: navigation is derived from the same
  matrix; `/audit` is hidden and refused for technicians/viewers.
- Static dashboard text assets negotiate gzip (`Content-Encoding: gzip`, `Vary: Accept-Encoding`);
  API responses, fonts, images and assets under 256 bytes stay unencoded. If a proxy or client strips
  `Accept-Encoding`, the load falls back to identity without corruption (D-067).
- Firefox/WebKit are not tested for v1.0.0; use Edge or Chrome if you hit a browser-specific issue.

---

## 9. Port and firewall verifier failures

`scripts\deploy\verify-ports.ps1` must run **elevated** (it needs all firewall filters and process
owners). Common failures:

- *TCP 8443 not listening / wrong owner:* service stopped, wrong bind, or another process owns the port.
  Check `service status`, server logs, `Get-NetTCPConnection -LocalPort 8443 -State Listen`.
- *TCP 5432 on a routable address or inbound allow rule for 5432:* PostgreSQL is listening beyond
  loopback or a firewall rule exposes it. Set `listen_addresses = 'localhost'` in `postgresql.conf`,
  remove exposing firewall rules, and never port-forward 5432 on the router.
- *Firewall rule remote scope is Any or does not name the server exe:* re-run `install-server.ps1`
  (it replaces `KRIDA Server TCP *` rules with a `LocalSubnet` rule naming the installed exe), or fix
  custom rules manually. The verifier treats a rule with `LocalPort = Any` and no server program as not
  attributed; review custom any-port rules separately.
- *Agent listening socket found:* an unexpected listener on the PC is not KRIDA; the agent binds nothing.
  Investigate the owning process.

---

## 10. Backup and restore failures

| Symptom | Cause / fix |
| --- | --- |
| `pg_dump` / `pg_restore` not found | Install PostgreSQL 16 client tools on PATH, or use Docker transport only for development verification |
| `Output already exists` | Choose a new file name or pass `-Force` intentionally |
| `Backup SHA-256 mismatch` | The dump or sidecar was modified/corrupted; do not restore it. Take a new backup or recover another copy |
| `archive does not start with PGDMP` | Not a custom-format dump; check you passed the `.dump` file from `backup-database.ps1`, not a text SQL file |
| Restore says target is not empty | Pass `-RecreateDatabase` (clean restore) or `-Clean` (in-place), after stopping the service |
| Restore fails on ownership/privileges | Use a role that can create schema objects in its database; script uses `--no-owner --no-privileges`; grant/krida_app ownership as documented |
| Server fails after restore | Confirm restore completed with exit 0, service start, migrations apply, `/healthz`; check logs for migration or connection errors |
| Native path not tested | The repository verified backup/restore through Docker transport; native `pg_dump`/`pg_restore` deployment remains **Not tested** in [PROJECT_STATUS.md](PROJECT_STATUS.md) |

Back up the PKI separately and offline. Never include `venue-ca.key` in the same plain share as database
dumps.

---

## 11. Upgrade or rollback problems

- **Service failed after upgrade:** read logs; check `server.env` was not edited unexpectedly (and note
  install rewrites it). Roll back by stopping the service, reinstalling the previous release bundle with
  `install-server.ps1`, and restoring the pre-upgrade database backup. Migrations are forward-only;
  do not run old binaries against a database already migrated by a newer version without restoring the
  matching backup.
- **Agents do not reconnect after server upgrade or CA rotation:** within the same major/protocol version
  they continue using their credential and pinned CA; no re-enrolment is needed. A credential older than
  the server's `KRIDA_CREDENTIAL_MAX_AGE_HOURS` ceiling is rotated automatically on the first poll (`401
  credential_expired` → rotation), so a server deployed with a stricter ceiling does not require fleet
  re-enrolment. During a `rotate-ca` overlap, old-root-pinned agents keep working through the cross-signed
  CA. If agents fail after `retire-ca`, they were not given the new `venue-ca.pem` or not restarted;
  distribute the new root and restart the agent. Check certificate SANs and expiry after `rotate-server`.
- **Agent MSI upgrade:** `MajorUpgrade` replaces binary and service; `agent.toml` and `credential.bin`
  are preserved. Verify MSI sidecar before installing. The in-place MSI major-upgrade run has not been
  executed on the reference host (known limitation); test on one PC before rolling out.
- **Checksum mismatch on release zip:** stop. The download or storage is corrupt or tampered; obtain the
  release again through a trusted channel.
- **Protocol mismatch after upgrading only one side:** server and agent v1.0.0 are both protocol 1; a
  future breaking protocol change will require a coordinated upgrade as described in
  [VERSIONING.md](VERSIONING.md).

---

## 12. Known limitations to check before escalating

Some behaviour is documented and intentional for v1.0.0; do not treat it as a defect:

- MSI and binaries are unsigned; SmartScreen/Defender may warn. Verify SHA-256 sidecars.
- There is no password reset/recovery endpoint, email channel or account reactivation; operator
  accounts, enrolment tokens and self-service password change are available in the dashboard
  (ADMINISTRATION.md), and password recovery needs another owner account.
- No email/Telegram notifications; alerts are in-dashboard/live only.
- No customer app or customer login; sessions are desk-managed labels.
- Browser coverage is Chromium (Edge/Chrome); Firefox/WebKit and NVDA/TalkBack are **Not tested**.
- Physical USB removal/replug, real multi-machine venue LAN and native PostgreSQL backup/restore remain
  **Not tested** as listed in [PROJECT_STATUS.md](PROJECT_STATUS.md); the one-hour idle agent CPU budget
  was measured post-1.0.0 (`PERFORMANCE.md` §12) and a two-hour mixed + concurrent idle soak was measured
  (§13) with a small slow server working-set drift disclosed; month-long stability remains **Not tested**.
- Session rows are never deleted after expiry; `tamper_suspected` has no producer; outbox compaction is
  threshold-based (a file below 4 MiB or mostly live keeps its high-water mark) and was not measured at
  the full 50 000-event cap.

When escalating, include: KRIDA version (`/healthz` and `agent.toml`/binary version), Windows version,
exact symptom and timestamps (UTC), relevant redacted log excerpts, `healthz` output and the output of
`verify-ports.ps1` / `krida-agent.exe probe` if applicable. See [SUPPORT.md](SUPPORT.md) for support
scope and expectations.
