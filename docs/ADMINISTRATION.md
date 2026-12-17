# KRIDA Administrator Guide

This guide is for the venue owner and shift managers who operate KRIDA after installation. It covers
accounts, roles, enrolment tokens, daily screens, alert rules, retention, backup and restore, PKI
custody, and routine maintenance. Installation is in [INSTALLATION.md](INSTALLATION.md); deeper
deployment details are in [DEPLOYMENT.md](DEPLOYMENT.md); failure diagnosis is in
[TROUBLESHOOTING.md](TROUBLESHOOTING.md).

---

## 1. Roles and permissions

KRIDA has four operator roles. The server enforces the matrix on every route; the dashboard only hides
navigation that a role cannot use. There is no client-side authorisation.

| Permission | Owner | Manager | Technician | Viewer | What it controls |
| --- | --- | --- | --- | --- | --- |
| `view_fleet` | yes | yes | yes | yes | Read fleet, alerts, sessions, inventory, events, overview, policy |
| `manage_devices` | yes | yes | yes | no | Revoke PC credentials, manage inventory, issue enrolment tokens |
| `acknowledge_alerts` | yes | yes | yes | no | Acknowledge and resolve alerts (reason required) |
| `manage_users` | yes | no | no | no | Create and deactivate operator accounts |
| `manage_settings` | yes | no | no | no | Edit alert rules and the disconnection policy |
| `view_audit` | yes | yes | no | no | Read the audit trail |
| `export_data` | yes | yes | no | no | Export events, audit and inventory CSV |
| `manage_sessions` | yes | yes | yes | no | Start, extend and end customer sessions |

Practical role guidance:

- **Owner** - venue principal; holds all permissions including account administration and settings.
- **Manager** - shift lead; can operate everything day to day, read/export audit and change nothing about
  accounts or venue rules.
- **Technician** - front desk and floor work; fleet, alerts, sessions and inventory, no audit or export.
- **Viewer** - read-only observer; useful for a second monitor or oversight without change rights.

A deactivated account cannot sign in, and every live session for that account is invalidated immediately.
You cannot deactivate your own account.

---

## 2. First sign-in and dashboard map

Sign in at the server URL, for example `https://krida.lan:8443`, with the first owner created by
`krida-bootstrap.exe`. The browser must trust `venue-ca.pem`; see [INSTALLATION.md](INSTALLATION.md) §4.2.

The dashboard navigation is derived from your role:

| Screen | Path | Purpose |
| --- | --- | --- |
| Overview | `/` | Fleet counts, open/critical alerts, recent events, live channel state |
| Alerts | `/alerts` | Alert queue with filters, detail drawer, acknowledge/resolve with a reason |
| Sessions | `/sessions` | Customer rental board, start/extend/end, desk check, session alerts |
| Fleet | `/pcs` | PC list, search/filter/sort, PC detail (health, devices, register, session) |
| Inventory | `/inventory` | Asset register: register, assign, unassign, retire, restore, reconcile, CSV import and export |
| Events | `/events` | Searchable event history with raw payload drawer and CSV export (role-gated) |
| Audit | `/audit` | Audit trail with filters, date range and CSV export (manager/owner only) |
| Settings | `/settings` | Disconnection policy and alert rules; editing owner-only |
| Administration | `/administration` | Operator accounts (`manage_users`) and enrolment tokens (`manage_devices`); each card appears only for operators holding its permission |

The top bar shows the live-channel badge (`Live`, `Reconnecting`, `Offline`, etc.). A new alert pushed
over WebSocket appears on **Alerts** without reloading the page. **Change password** is in the account
menu at the top right for every signed-in operator.

Sessions are **not** accounts for customers. A session is a label typed by the desk (customer name,
minutes, optional note) and the server derives the desk check from the asset register and fleet. No
customer login or customer-facing endpoint exists. The disconnection policy only raises warning and
critical alerts; it never ends a session and never restricts a PC.

---

## 3. Managing operator accounts and your password

### 3.1 Dashboard workflow

Open **Administration** in the sidebar. The navigation entry is visible when the signed-in role holds
`manage_users` or `manage_devices`; the screen is split by permission, not by role name:

| Card | Permission | Who sees it |
| --- | --- | --- |
| **Operator accounts** | `manage_users` | Owner |
| **Enrolment tokens** | `manage_devices` | Owner, manager, technician |

A viewer who reaches `/administration` directly is told the screen requires a permission. This is
presentation only: the server re-checks the permission on every request and refuses an unauthorised call
regardless of what the dashboard shows.

**Create an operator** (owner): choose **New operator**, enter a display name (1-80 characters), email,
role and initial password (12-256 characters). The role defaults to the least-privileged **Viewer**;
the dialog describes what each role can do. The email is trimmed and stored lower-case. A duplicate email
shows the server's refusal inside the dialog and leaves the form open. On success the account appears in
the list and the change is recorded as `user.create`.

**Deactivate an operator** (owner): choose **Deactivate** on an active row for any account other than
your own, then confirm **Deactivate account**. Deactivation is immediate: every live session for that
account is deleted server-side, so a stolen cookie stops working and a new sign-in is refused. The row
stays in the list marked **Deactivated**, and its email remains reserved (it cannot be reused for a new
account). Your own row shows **Current account** and has no deactivate button; the server also refuses
self-deactivation with `409 self_deactivation`. Deactivation is recorded as `user.deactivate`.

**Change your own password** (any signed-in operator): open the top-right account menu and choose
**Change password**. Enter the current password, the new password (12-256 characters, different from the
current one) and the confirmation. The current password is required even though you are already signed
in, so a stolen session alone cannot take the account over. The server verifies the current password
against Argon2id, updates the hash and deletes every other session for the account in one transaction
while keeping the session that asked; the dialog stays open with an inline error on a wrong current
password (`invalid_current_password`), a weak new password (`weak_password`) or an unchanged password
(`password_unchanged`). On success the toast confirms the change and other devices are signed out. The
change is recorded as `user.password_change` with the number of revoked sessions. Wrong current
passwords consume the same per-email login throttle as sign-in and can return `429 too_many_attempts`
with `Retry-After`.

There is **no administrative password reset and no email recovery**. An operator who forgot a password
cannot change it; an owner can create a replacement account and deactivate the inaccessible one. If
every owner account is inaccessible, recovery is not a supported self-service path; `krida-bootstrap`
is first-run only and refuses to run when any account exists.

### 3.2 Administration API

The dashboard uses these endpoints. They remain available for automation; use an owner session over
HTTPS. The examples use `curl.exe` with the venue CA and a temporary cookie jar; do not put the password
on a command line and delete the cookie jar afterwards.

```powershell
$base = 'https://krida.lan:8443'
$ca = 'C:\ProgramData\KRIDA-Server\pki\venue-ca.pem'
$jar = Join-Path $env:TEMP 'krida-admin-cookies.txt'

# Sign in. The password is read from stdin via ConvertTo-Json, not from an argument.
@{ email = 'owner@venue.local'; password = '<owner-password>' } | ConvertTo-Json |
  curl.exe --silent --show-error --fail --ssl-no-revoke --cacert $ca `
    -c $jar -H 'Content-Type: application/json' --data-binary '@-' `
    "$base/api/v1/auth/login" | Out-Null
```

Create an account (role is one of `owner`, `manager`, `technician`, `viewer`; password must be 12-256
characters; email is stored lower-case and must be unique):

```powershell
@{ email = 'manager@venue.local'; display_name = 'Shift Manager';
   password = '<at-least-12-characters>'; role = 'manager' } | ConvertTo-Json |
  curl.exe --silent --show-error --fail --ssl-no-revoke --cacert $ca `
    -b $jar -H 'Content-Type: application/json' --data-binary '@-' `
    "$base/api/v1/users"
```

List accounts and deactivate one:

```powershell
curl.exe --silent --show-error --fail --ssl-no-revoke --cacert $ca -b $jar "$base/api/v1/users"
# Use the returned account id:
curl.exe --silent --show-error --fail --ssl-no-revoke --cacert $ca -b $jar `
  -X POST "$base/api/v1/users/<account-id>/deactivate"
```

Change your own password (keeps the calling session, signs out every other session):

```powershell
@{ current_password = '<current-password>'; new_password = '<new-password>' } | ConvertTo-Json |
  curl.exe --silent --show-error --fail --ssl-no-revoke --cacert $ca `
    -b $jar -H 'Content-Type: application/json' --data-binary '@-' `
    "$base/api/v1/auth/password"
```

Sign out and remove the cookie jar:

```powershell
curl.exe --silent --show-error --ssl-no-revoke --cacert $ca -b $jar -X POST "$base/api/v1/auth/logout" | Out-Null
Remove-Item -LiteralPath $jar -ErrorAction SilentlyContinue
```

Administration notes:

- History: before post-1.0.0 dashboard administration, accounts and tokens were API-only. The API remains
  the integration surface and enforces the same permissions as the dashboard.
- There is still **no administrative password reset**, no account reactivation endpoint, no role-edit
  screen and no manual token-revocation control; a token is single-use and expires, and deactivation is
  one-way on the API.
- Every account creation, deactivation and password change is written to the audit trail (`user.create`,
  `user.deactivate`, `user.password_change`).
- A deactivated account's active sessions are deleted server-side; a stolen cookie stops working.

---

## 4. Enrolment tokens and PC credentials

A PC row is created when an agent enrols with a single-use enrollment token. There is no separate
"create PC" API. Manage tokens from **Administration -> Enrolment tokens** in the dashboard or through
the API with an owner, manager or technician session (`manage_devices`).

**Dashboard workflow.** The **Enrolment tokens** card lists the 200 most recent tokens with label,
state (`Pending`, `Used`, `Expired`), created, expires and used timestamps. Choose **New token**, enter a
label (1-80 characters) and a lifetime (1-720 hours, default 24), then **Create token**. A one-time
dialog shows the plaintext token with a **Copy token** button and a warning that it is shown only once.
The server stores only a SHA-256 digest, so closing the dialog discards the only copy the browser will
see; if it is lost, create another token. Creation is audited (`enrollment_token.create`).

**API.** Create a token (label 1-80 characters; lifetime 1-720 hours, default 24; plaintext returned
**once**):

```powershell
@{ label = 'PC-03'; hours = 24 } | ConvertTo-Json |
  curl.exe --silent --show-error --fail --ssl-no-revoke --cacert $ca `
    -b $jar -H 'Content-Type: application/json' --data-binary '@-' `
    "$base/api/v1/enrollment-tokens"
```

The response contains `id`, `label`, `token`, `expires_at`. Put `token` into the PC's `agent.toml`
`[server] enrollment_token` for first enrolment, then remove the line from the file once the PC appears
online. List tokens and their state (`pending`, `used`, `expired`):

```powershell
curl.exe --silent --show-error --fail --ssl-no-revoke --cacert $ca -b $jar "$base/api/v1/enrollment-tokens"
```

Token properties:

- Single-use and expiring; the server stores only a SHA-256 digest, so a lost token cannot be recovered
  - issue another.
- Tokens are not agent credentials: they identify who may register once, not who the PC is.
- After enrolment the PC's credential is generated by the server and sealed on the PC with DPAPI
  machine scope in `C:\ProgramData\KRIDA\credential.bin`.
- Token creation is audited (`enrollment_token.create`). There is no manual token-revocation control;
  a token is single-use and expires at its lifetime.

### Revoke a compromised PC credential

Revocation is currently API-only (the dashboard's PC detail shows `revoked_at` but has no revoke button
yet). With an owner/manager/technician session (`manage_devices`), call
`POST /api/v1/pcs/<pc-id>/revoke`. The PC's `revoked_at` is set and its credential hash is replaced with
a discarded secret. The next request from the old agent receives `401`; the agent deletes
`credential.bin` and either re-enrols if an `enrollment_token` is still configured, or enters the terminal
`Rejected` state and stops calling until restarted with a fresh token. Revocation is audited. To re-enrol
the same PC: remove any stale `credential.bin`, issue a fresh enrolment token, set it in `agent.toml`, and
let the service reload (or restart it). The PC keeps its history and devices; it appears in the fleet
with revoked status.

The agent rotates its own credential periodically (`rotate_after_hours = 720`, 30 days default) so
a copied credential stops working without interrupting the real agent. The server independently enforces
an age ceiling (`KRIDA_CREDENTIAL_MAX_AGE_HOURS`, 1440 h / 60 days default): once a credential reaches the
ceiling, ordinary agent calls return `401 credential_expired`, and the agent rotates on its next poll
without operator re-enrolment. Lower the ceiling to force rotation sooner; an expired credential can
still call the rotation endpoint, while a revoked credential cannot.

---

## 5. Daily operations

### 5.1 Alerts

- The engine raises alerts from rules stored in `alert_rules`; severity, verification window, cooldown
  and enabled state are data, not code.
- Lifecycle is `open -> acknowledged -> resolved`. Acknowledging or resolving requires a reason of 3-500
  characters; the reason and operator are recorded in the alert history and audit trail.
- A second transition from the wrong state is a conflict, not a silent success.
- Reattached devices can auto-resolve the associated removal alert with a system transition; the reason
  explains the recovery.
- `pc_offline` fires when a PC is silent past `KRIDA_OFFLINE_AFTER_SECS` (default 45 s; the server
  requires it not to be shorter than the heartbeat interval). The sweep runs periodically; alert timing
  therefore includes sweep alignment.
- There is no external notification channel (email/Telegram): alerts live in the dashboard queue and
  live WebSocket stream. A `notifiers` outbox is a documented evolution item, not built.

### 5.2 Alert rules and disconnection policy (Settings)

Only the Owner (`manage_settings`) sees edit controls on **Settings**; the server refuses writes from
other roles.

- **Alert rules**: edit severity (`info`, `warning`, `critical`), verification seconds (0-3600), cooldown
  seconds (0-86400) and enabled. Changing a rule does not rewrite alerts already raised.
- **Disconnection policy**: opt-in and default off; decides when to raise a warning and then a critical
  alert for a session whose PC stops reporting. It does not end sessions or touch PCs. Values are
  validated server-side; each change records previous and new values in the audit trail
  (`settings.policy`).
- `tamper_suspected` has a seeded rule but no producer in v1.0.0 (documented limitation).

### 5.3 Asset register

Use **Inventory** to register owned peripherals (mouse, keyboard, headset, controller, other), assign
them to a PC, unassign, retire and restore. The list supports search/filter/sort/paging. Serials are
normalised and unique case-insensitively among live units. An assigned unit cannot be retired; a retired
unit cannot be assigned until restored. `attention=true` surfaces units needing reconciliation against
what agents report. The desk check for sessions is derived from the register at session start; it cannot
be posted or forged by the API.

**Bulk import.** Operators with `manage_devices` can use **Import CSV** to add stock from a file. Download
the template first (or create a UTF-8 CSV with a header) using the columns `label`, `category`, `serial`,
`notes` and `pc`. Only `label` and `category` are required; `serial`, `notes` and `pc` may be left blank.
Category values are the same twelve codes the register accepts (`mouse`, `keyboard`, `headset`,
`controller`, `webcam`, `storage`, `printer`, `network_adapter`, `audio`, `hub`, `receiver`, `other`).
A non-blank `pc` cell must match exactly one enrolled PC's name, ignoring case and surrounding spaces;
leave it blank to import the unit into stock and assign it later. A file may hold at most 1 000 data rows
and 512 KiB of UTF-8 text; commas, quotes and line breaks inside a field must follow normal CSV quoting
(RFC 4180), and Excel's UTF-8 BOM and CRLF line endings are accepted.

An import only **adds** new units. It never edits, assigns or retires an existing row, and an export is
not a valid file to feed back in: the export carries derived columns (`state`, `observation`,
`registered_at`) that import refuses, and it formula-guards values with a leading quote. Every row is
checked before anything is saved — field rules, duplicate serials inside the file, serials already held
by live units, and PC names. One bad row rejects the whole batch with messages naming the row. A retired
unit's serial is free for a replacement, and the retired row is kept. A successful import writes one
`assets.import` audit entry with the imported, assigned and serial-bearing counts.

**Export CSV.** Managers and owners (`export_data`, `view_fleet`) can use **Export CSV** to download the
current filter and sort, ignoring the current page. The file has the columns
`label,category,serial,notes,state,pc,observation,registered_at` and is audited as `assets.export` with
the filter metadata. At most 20 000 rows are written; when more units match, the screen warns before the
download and the file ends with a `# TRUNCATED` row. Cells that begin with `=`, `+`, `-`, `@`, a tab or
a carriage return are prefixed with a single quote so a spreadsheet does not treat them as formulas.

### 5.4 Sessions

Use **Sessions** to start a rental (customer label, minutes or open-ended, optional note), extend or end
it (end reason `customer_left` or `operator_ended`; `pc_offline` is server-derived). Only one live
session per PC is allowed, enforced by a database partial unique index. Viewers see the board but cannot
change it; technicians, managers and owners can. Every transition is audited.

Sessions record duration and end reason but no price or billing; there is no invoicing feature.

### 5.5 Events and history

**Events** lists ingested events with search, filters, cursor/paging and a raw payload drawer. The
server applies retention and states it on screen. **Export CSV** (managers/owners; `export_data`) exports
exactly the current filter up to the documented 20 000-row cap, hardens fields against spreadsheet
formula injection and is itself audited. Per-PC health trends are on the PC detail page with visible gaps
when a PC stopped reporting; health samples default to 90 days.

### 5.6 Audit trail

**Audit** (managers/owners; `view_audit`) is the primary forensic record. `audit_log` rejects `UPDATE`
and `DELETE` at the database level. Login, logout, operator creation/deactivation, password changes,
token creation, PC revocation, inventory mutations and imports/exports, alert actions, rule/policy
changes and exports are recorded with actor, target, metadata and timestamp (query strings are never
logged). Audit export is audited too.

---

## 6. Retention and configuration

The Windows service reads `%ProgramData%\KRIDA-Server\server.env` at start-up. Important variables
(defaults in parentheses):

| Variable | Meaning |
| --- | --- |
| `KRIDA_DATABASE_URL` | PostgreSQL URL (required; password in URL userinfo; stored in the ACL-protected file) |
| `KRIDA_BIND` | Listen address (`127.0.0.1:8080` console default; installed service uses `0.0.0.0:8443`) |
| `KRIDA_TLS_CERT`, `KRIDA_TLS_KEY` | TLS certificate and key paths (must be set together) |
| `KRIDA_SESSION_TTL_HOURS` | Operator session lifetime in hours (12; range 1-720) |
| `KRIDA_HEARTBEAT_SECS` | Agent heartbeat interval in seconds (15; range 5-3600) |
| `KRIDA_OFFLINE_AFTER_SECS` | Silence before a PC is considered offline (45; must be >= heartbeat interval) |
| `KRIDA_CREDENTIAL_MAX_AGE_HOURS` | Maximum age of an agent credential before ordinary calls require rotation (1440; range 1-8760; rotation is still accepted while expired) |
| `KRIDA_COOKIE_SECURE` | `true` (default) sends Secure cookies; never set false on a LAN deployment unless you accept plaintext cookies |
| `KRIDA_WEB_DIR` | Built dashboard directory (`web/dist` for console; installed service points at Program Files) |
| `KRIDA_LOG_DIR` | Directory for daily rolling server logs (unset for console stdout) |
| `KRIDA_HEALTH_RETENTION_DAYS` | Days host health samples are kept (90; range 1-3650) |
| `KRIDA_EVENT_RETENTION_DAYS` | Days event log rows are kept (365; range 1-3650) |

`server.env` format is `KEY=VALUE`, unquoted, values may contain `=` after the first, keys restricted to
upper-case ASCII letters/digits/underscores; a malformed file stops startup. **Re-running
`install-server.ps1` rewrites `server.env` from its parameters**, so manual edits are overwritten on
upgrade; keep a copy of your intended settings and pass matching parameters or re-apply edits after
install. The retention settings and the credential age ceiling are also parameters on
`install-server.ps1` (`-HealthRetentionDays`, `-EventRetentionDays`, `-CredentialMaxAgeHours`).

Agent configuration (`C:\ProgramData\KRIDA\agent.toml`) is preserved across MSI upgrade/uninstall. The
template in the bundle documents presence settle times (2000/3000/15000 ms), outbox cap (50 000 events,
30 days), health sample (60 s, 10 % free-disk warning), logging (info, 14 files), reload (30 s),
heartbeat (15 s), request timeout (5 s), batch size (50), retry (2-300 s) and rotation (720 h). The server
ceiling may force rotation sooner; the agent handles that automatically. Changing
`data_dir` or logging directory requires an agent restart; most other settings reload every 30 s. An
invalid file is logged and the previous configuration stays in force. A configuration path cannot escape
`data_dir`.

Retention notes and limitations:

- The maintenance sweep purges history older than the configured windows; the API cannot read deleted
  history. **Operator session rows are not deleted after expiry** - expired sessions cannot be used, but
  the table grows until housekeeping is added (known limitation).
- Static dashboard text assets are gzip-compressed (`Content-Encoding: gzip`, `Vary: Accept-Encoding`)
  when the client offers gzip; API responses, fonts, images and assets under 256 bytes remain
  unencoded (D-067).
- The agent compacts `outbox.redb` at startup and hourly when the file is at least 4 MiB and `redb`
  reports more than twice the stored payload plus 512 KiB of fragmented or free space. Queued events
  survive compaction; a smaller or mostly live file keeps its high-water mark (D-070).

---

## 7. Logs and service control

Server service commands (elevated where needed):

```powershell
& 'C:\Program Files\KRIDA Server\krida-server.exe' service status
& 'C:\Program Files\KRIDA Server\krida-server.exe' service start
& 'C:\Program Files\KRIDA Server\krida-server.exe' service stop
```

- Server daily logs: `C:\ProgramData\KRIDA-Server\logs\krida-server.log.YYYY-MM-DD`. Log level can be
  adjusted with `RUST_LOG` (default `info,krida_server=info`); logs redact credentials and query strings.
- Pre-logging start failures: `C:\ProgramData\KRIDA-Server\logs\startup-error.log`.
- Install/uninstall transcripts: `%TEMP%\krida-server-install.log`,
  `%TEMP%\krida-server-uninstall.log`, `%TEMP%\krida-port-verification.log`.
- Agent daily logs: `C:\ProgramData\KRIDA\logs\` (14 files default); agent health snapshot:
  `C:\ProgramData\KRIDA\health.json`; local probe: `krida-agent.exe probe`.

Do not post raw logs, database dumps, `server.env`, `agent.toml`, PKI keys, cookie jars or harness
evidence publicly: dumps and evidence contain hashes/digests, session cookies and internal paths. Redact
before sharing with support.

---

## 8. Backup, restore and PKI custody

### 8.1 Database backup

`scripts\deploy\backup-database.ps1` produces a PostgreSQL custom-format dump atomically with a SHA-256
sidecar and hardens the output ACL (current user, Administrators, SYSTEM) unless `-SkipAclHardening`.

Native PostgreSQL client tools:

```powershell
$env:PGPASSWORD = '<database-password>'
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\deploy\backup-database.ps1 `
  -DatabaseUrl 'postgres://krida_app@127.0.0.1:5432/krida' `
  -Output 'D:\Backups\krida-2026-12-15.dump'
Remove-Item Env:\PGPASSWORD
```

The `-DatabaseUrl` mode requires `pg_dump.exe` on PATH and passes the URL without a password (the
password comes from `PGPASSWORD` or `.pgpass`). Docker transport mode (`-DockerContainer ...`) exists for
development verification only; do not run production PostgreSQL in the dev container. Take backups at a
schedule matching your tolerance for lost events - at least daily after closing and before every upgrade
or change. Copy dump and sidecar off the server to access-controlled media.

### 8.2 Restore

Stop the server service first so it holds no connections and does not migrate during restore.

```powershell
& 'C:\Program Files\KRIDA Server\krida-server.exe' service stop
$env:PGPASSWORD = '<database-password>'
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\deploy\restore-database.ps1 `
  -DatabaseUrl 'postgres://krida_app@127.0.0.1:5432/krida' `
  -BackupFile 'D:\Backups\krida-2026-12-15.dump' -RecreateDatabase
Remove-Item Env:\PGPASSWORD
& 'C:\Program Files\KRIDA Server\krida-server.exe' service start
```

The script verifies the sidecar when present, checks the `PGDMP` archive magic, and runs `pg_restore`
with `--no-owner --no-privileges --exit-on-error`. `-RecreateDatabase` drops and recreates the target
database (recommended clean restore); `-Clean` restores in place with `--clean --if-exists`. Without
either switch the target must be empty. Restore with a role that may create schema objects (the same
`krida_app` role is fine). After restart check `/healthz` and sign in. Test restore on a scratch database
before relying on the procedure. Native PostgreSQL restore has not been exercised on the reference host
(Docker transport was used in Stage 13; see known limitations).

### 8.3 PKI and certificate custody

The venue PKI lives in `C:\ProgramData\KRIDA-Server\pki`:

| File | Contents | Custody |
| --- | --- | --- |
| `venue-ca.pem` | Venue root CA certificate (10-year) | Public; copy only this to agents and owner trust store |
| `venue-ca.key` | CA private key (no passphrase) | Server host only; Administrators/SYSTEM and owner rights (the provisioning account); not `LocalService`. Back up separately offline |
| `venue-ca-cross.pem` | New CA certificate cross-signed by the old CA (present only during a CA rollover) | Server host only; no private key; never copied to agents |
| `server.pem` | Server certificate chain (2-year leaf, signed by venue CA; followed by the cross-signed CA during a rollover) | Public |
| `server.key` | Server private key | Server host; readable by owning admins and `LocalService` after install |

- Losing `venue-ca.pem` prevents trust; losing `venue-ca.key` prevents renewing leaves under the CA.
  Back up the whole `pki` directory encrypted/offline (including `venue-ca-cross.pem` during a rollover),
  separate from database backups, with restricted ACL.
- Renewing the server leaf or changing SANs without re-enrolling agents: run elevated
  `krida-server.exe rotate-server C:\ProgramData\KRIDA-Server\pki` with `KRIDA_TLS_NAMES` set, then
  re-grant `LocalService` read on `server.pem` and `server.key` (or re-run `install-server.ps1`, which
  reuses the existing PKI and reapplies ACLs) and restart the service. The CA fingerprint stays the same.
- Replacing the venue CA without re-enrolling the fleet: back up `pki`, then run elevated
  `krida-server.exe rotate-ca C:\ProgramData\KRIDA-Server\pki` with the full `KRIDA_TLS_NAMES`, reapply
  `LocalService` read ACLs and restart the service. The new root is in `venue-ca.pem`; old-root-pinned
  agents keep validating through `venue-ca-cross.pem` while you distribute the new `venue-ca.pem` and
  restart agents/browsers. Then run `krida-server.exe retire-ca C:\ProgramData\KRIDA-Server\pki`, reapply
  ACLs and restart the service to end old-root trust. The full runbook, refusal conditions and recovery
  notes are in [DEPLOYMENT.md](DEPLOYMENT.md) §6; never delete `venue-ca.key` as a "renewal".
- Host compromise is CA compromise. Isolate the host, preserve evidence, replace the CA and re-pin or
  re-enrol the fleet; revoke affected agent credentials.

---

## 9. Maintenance checklist

**Daily / weekly:** review open and critical alerts; confirm all expected PCs are online; check disk free
space and that the latest backup exists with its sidecar; review audit trail for unexpected
account/token/revocation/settings changes.

**Monthly:** test a restore to a scratch database; check certificate expiry dates (leaf 2 years, CA 10
years) and confirm no rollover is left half-finished (`venue-ca-cross.pem` present) after the fleet has
moved to the new root; confirm `verify-ports.ps1` still passes after firewall or network changes; review
operator list and remove dormant accounts by deactivation; export/archive required reporting CSVs.

**Before every upgrade:** read [VERSIONING.md](VERSIONING.md); back up the database and PKI; verify the
new release zip and checksums; keep the previous release bundle and backup until the new build has run
successfully. Re-running `install-server.ps1` preserves PKI and identity; agent MSI upgrade preserves
`agent.toml` and credentials.

**After every upgrade:** check `service status`, `/healthz` version and protocol version, logs, sign-in,
fleet online count, one live alert or test event, and ports. If a migration must be reversed, stop the
service, reinstall the previous binaries and restore the pre-upgrade database backup.
