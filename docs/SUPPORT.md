# KRIDA Support Expectations

KRIDA is proprietary, on-premises software. This document states what support is provided for v1.0.0 and
later 1.x releases, what is in scope, how to report a problem, and what is explicitly not promised.

---

## 1. Support scope and channels

| Item | Expectation |
| --- | --- |
| Product | KRIDA v1.0.0 (Windows server, Windows agent, dashboard) |
| Supported versions | The current release and the immediately preceding MINOR line, best effort. PATCH fixes target the current MINOR line. Older lines receive security guidance only. See [VERSIONING.md](VERSIONING.md) §4 |
| Support channel | GitHub issue tracker for non-security defects and documentation questions: `https://github.com/ToTheBlankWorld/KRIDA/issues` |
| Security reports | Privately via GitHub Security Advisories: `https://github.com/ToTheBlankWorld/KRIDA/security/advisories/new` - **never** a public issue. See [SECURITY.md](SECURITY.md) §14 |
| Response commitment | Best effort. No contractual response time, resolution time or SLA applies unless separately agreed in writing. Security reports are acknowledged on a best-effort basis (target: within five business days) |
| Supported deployment | Single-venue Windows installation described in [INSTALLATION.md](INSTALLATION.md) and [DEPLOYMENT.md](DEPLOYMENT.md) |
| Languages | Documentation and support in English unless otherwise agreed |

This is a small-team proprietary project. Support capacity is limited, and honesty about that is part of
the product's operating model.

---

## 2. What is supported

- Installation guide path: verified release bundle checksum and verifier, `install-server.ps1` service
  deployment with PostgreSQL 16 on loopback, venue PKI, `krida-bootstrap.exe` first owner, and agent
  installation/enrolment through the MSI or the release binary.
- Administration procedures in [ADMINISTRATION.md](ADMINISTRATION.md): roles, operator accounts,
  enrolment tokens, PC revocation, alert rules, disconnection policy, inventory, sessions, retention,
  backup/restore, PKI custody and routine maintenance.
- Troubleshooting guidance in [TROUBLESHOOTING.md](TROUBLESHOOTING.md).
- Release integrity: SHA-256 sidecars and `scripts/release/verify-release.ps1` checks. Packages are
  **unsigned**; the sidecar and trusted distribution channel are the integrity mechanism.
- Defect fixes and security fixes in line with the versioning and support window above.

---

## 3. What is not supported or not claimed for v1.0.0

The full list is in [PROJECT_STATUS.md](PROJECT_STATUS.md) §18 (known limitations). Support is not offered
for the following as if they were working features:

- **No customer application, customer login, billing, pricing or invoicing.** Sessions are operator
  bookkeeping; the disconnection policy raises alerts and never restricts or ends a session.
- **No external notification channels** (email, SMS, Telegram, push). Alerts appear in the dashboard and
  live WebSocket stream only. A venue that does not watch the dashboard is not paged.
- **No administrative password reset, account reactivation, role editing or manual token revocation.**
  Signed-in operators change their own password from the dashboard account menu (or
  `POST /api/v1/auth/password`), and owners/managers/technicians manage accounts and enrolment tokens from
  the dashboard **Administration** screen (or the same HTTP API). There is no email-based recovery or
  administrative reset; recovery from a lost owner credential without another owner account is not a
  supported self-service operation.
- **No mobile application.** [MOBILE_ARCHITECTURE.md](MOBILE_ARCHITECTURE.md) is a design document only;
  no app is built, packaged or claimed.
- **No unattended venue CA rollover.** The two-step `rotate-ca` / `retire-ca` procedure replaces the
  venue CA with a cross-signed overlap so agents do not need to re-enrol, but distributing the new
  `venue-ca.pem` to the fleet/browsers and restarting agents before retirement remains an operator task.
  There is no automatic fleet distribution or push.
- **No signed binaries or MSI.** SmartScreen/Defender may warn; code signing is not implemented. Verify
  SHA-256 sidecars.
- **No Linux server/agent and no multi-venue/multi-tenant deployment.** Windows x64, single venue.
- **No real multi-machine venue LAN, physical USB unplug/replug or native PostgreSQL backup/restore was
  verified** on the reference host; the Stage 13/14 evidence is single-host loopback, software devices and
  Docker PostgreSQL where stated. See [PROJECT_STATUS.md](PROJECT_STATUS.md) §15-§18.
- **Browser and accessibility limits:** Edge and Chrome were tested; Firefox/WebKit, screen readers
  (NVDA/TalkBack) and viewports narrower than 1024 px are **Not tested**.
- **CI on GitHub is not active** at the time of release; gates are verified locally and recorded in
  `PROJECT_STATUS.md`.

---

## 4. Reporting a problem

Include the following so a report can be triaged without a round trip:

1. KRIDA version (from `GET /healthz` `version`/`protocol_version`, and the agent binary/MSI version),
   Windows version and build, browser name/version, and whether deployment is service or console.
2. What you did, what you expected, what happened, and the UTC timestamp window.
3. Relevant **redacted** excerpts from server/agent logs, `healthz` output, `krida-server.exe service status`
   or `krida-agent.exe status`/`probe`, and `verify-ports.ps1` / installer transcript output where relevant.
4. Whether the issue reproduces on a fresh scratch database/agent data directory.

**Never include:** `server.env`, `agent.toml` (contains the enrolment token until removed and site paths),
`venue-ca.key`, `server.key`, `credential.bin`, database dumps, cookie jars, WebSocket ticket URLs, or raw
Stage 14 evidence directories. They contain credentials or security-sensitive material. Redact internal
hostnames, account e-mails and serial numbers if they are sensitive.

For security defects, report privately through GitHub Security Advisories and include affected version,
component, reproduction steps and impact. Do not open a public issue.

---

## 5. Data handling and privacy

KRIDA runs entirely on the venue's local network; the core product makes no outbound telemetry or cloud
calls. Support is provided from information you choose to share. Remove or redact personal data before
sending logs or dumps. Database backups contain operator password hashes, agent credential digests, audit
entries and venue history; treat them as confidential, keep them access-controlled and do not upload them
to public services.

---

## 6. Escalation path for a suspected security incident

Follow [SECURITY.md](SECURITY.md) §13 and [ADMINISTRATION.md](ADMINISTRATION.md) §8.3:

- Suspected agent credential compromise: revoke the PC credential, re-enrol, review audit/events.
- Suspected staff account compromise: deactivate the account; sessions are invalidated server-side; review
  the audit trail.
- Suspected server host compromise: isolate the host, preserve evidence, treat the venue CA and all agent
  credentials as compromised, replace the CA and re-pin or re-enrol the fleet, then report the vulnerability
  privately if a product defect is suspected.

---

## 7. End of support

A release line is retired when a newer MAJOR is published or when the version policy retires it. Retired
lines receive no fixes. Upgrade instructions and rollback constraints are in
[VERSIONING.md](VERSIONING.md). Backups, PKI custody and release artefacts remain the venue's
responsibility after support ends.
