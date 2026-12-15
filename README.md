<div align="center">

# KRIDA

**LAN-first gaming centre infrastructure monitoring, peripheral asset protection and management.**

[![CI](https://github.com/ToTheBlankWorld/KRIDA/actions/workflows/ci.yml/badge.svg)](https://github.com/ToTheBlankWorld/KRIDA/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-proprietary-lightgrey.svg)](LICENSE)

</div>

---

## What KRIDA is

KRIDA is an on-premises monitoring and asset-protection platform for gaming centres, internet cafés and e-sports venues that operate between roughly 30 and 100+ shared gaming PCs.

Gaming centres rent equipment with every PC: gaming mice, keyboards, headsets, controllers and USB accessories. That equipment is frequently unplugged — sometimes to move it, sometimes by accident, and sometimes to steal it. KRIDA makes every one of those events visible in real time and turns the ones that matter into actionable, auditable security alerts.

Everything runs on the venue's own local network. No internet connection, no cloud account and no outbound telemetry are required for the core product to function.

### The problem KRIDA solves

| Risk | KRIDA response |
| --- | --- |
| A registered peripheral is unplugged and carried out of the venue | Event-driven device monitoring raises an attributed alert as soon as the removal outlives the venue's verification window, so a reseated cable stays quiet and a real removal does not |
| A customer swaps the centre's mouse for an identical-looking one | Device identity is tracked by hardware identity (instance ID, VID/PID, serial where available), not by appearance |
| An unknown USB device is plugged in | Unknown-device detection reports the arrival for owner review |
| A PC goes down or the agent stops reporting | Liveness tracking flags silent PCs instead of silently ignoring them |
| Peripherals vanish with no record of when | A full, filterable event history and audit trail survive restarts |
| The server or network drops out | The agent keeps a bounded local queue and drains it after reconnection |

### The design principle that keeps it honest

A device disappearing is **not** proof of theft. Dongles get reseated, hubs lose power, drivers reset, machines reboot, and laptops suspend. KRIDA classifies each disconnection against context — parent hub, session state, removal debounce, correlated system events — and only escalates what is genuinely unexplained. The owner gets signal, not noise.

---

## Architecture at a glance

```text
┌────────────────────────────  GAMING CENTRE LAN  ─────────────────────────────┐
│                                                                              │
│   ┌──────────────┐   ┌──────────────┐   ┌──────────────┐                     │
│   │  Gaming PC   │   │  Gaming PC   │   │  Gaming PC   │   ... 30-100+       │
│   │              │   │              │   │              │                     │
│   │ KRIDA Agent  │   │ KRIDA Agent  │   │ KRIDA Agent  │                     │
│   └──────┬───────┘   └──────┬───────┘   └──────┬───────┘                     │
│          │ TLS + per-agent credentials (CA-pinned)     │                             │
│          └──────────────────┼──────────────────┘                             │
│                             ▼                                                │
│                    ┌─────────────────┐          ┌──────────────────┐         │
│                    │  KRIDA Server   │◄────────►│   PostgreSQL     │         │
│                    │  (Axum + Tokio) │          │  (persistence)   │         │
│                    └────────┬────────┘          └──────────────────┘         │
│                             │ HTTPS + WebSocket                              │
│                             ▼                                                │
│                    ┌─────────────────┐                                       │
│                    │  Owner Browser  │   KRIDA Dashboard (React + TS)        │
│                    └─────────────────┘                                       │
│                                                                              │
└──────────────────────────────────────────────────────────────────────────────┘
```

| Component | Language | Responsibility |
| --- | --- | --- |
| **KRIDA Agent** | Rust (Windows service) | Native device notifications, peripheral inventory, PC health, bounded offline event queue |
| **KRIDA Server** | Rust (Tokio + Axum) | Agent authentication, event ingestion, alert engine, sessions, RBAC, audit, REST + WebSocket API |
| **KRIDA Dashboard** | React + TypeScript | Fleet overview, live monitoring, inventory, alerts, event history, administration |

See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) for the full design and [`docs/DECISIONS.md`](docs/DECISIONS.md) for the reasoning behind each architectural choice.

---

## Repository layout

```text
KRIDA/
├── Cargo.toml              Rust workspace manifest
├── crates/
│   ├── krida-core/         Domain model, protocol contracts, shared errors (no I/O)
│   ├── krida-agent/        Device detection engine, service host, authenticated transport
│   ├── krida-server/       Central server binary
│   └── krida-server/       Central server binary (service host + bootstrap binary)
├── web/                    React dashboard (Vite, React 19, TypeScript, Tailwind)
├── docs/                   Architecture, security, roadmap, testing, guides and release notes
├── deploy/                 Windows agent WiX MSI source (Stage 13) and dev compose
└── scripts/                Developer, packaging, deployment, release and acceptance automation
```

There is no separate `krida-cli` crate; the server CLI, `krida-bootstrap.exe`, the HTTP API and the dashboard cover provisioning and administration.

---

## Project status

**KRIDA v1.0.0 is the first tagged release.** It is a single-venue Windows product, ready for supported deployment under the limitations recorded in [`docs/PROJECT_STATUS.md`](docs/PROJECT_STATUS.md) §18 and §19 and [`docs/SUPPORT.md`](docs/SUPPORT.md) - it is **not** a cloud service or a multi-venue platform, packages are **not code-signed**, and several hardware, LAN, browser and PostgreSQL paths remain explicitly **Not tested**. The authoritative, always-current record of what is built, tested and outstanding is [`docs/PROJECT_STATUS.md`](docs/PROJECT_STATUS.md).

Stages 00-15 are complete: agents detect and report peripherals over pinned TLS, the server turns those events into governed alerts, and a venue owner can sign in to a dashboard that lists the fleet, works the alert queue, reads the event log and audit trail, sees a new alert arrive without reloading, keeps a register of the peripherals the venue owns - registering, assigning, retiring and reconciling them against what the PCs actually report - reads history (CPU, memory and disk trends per PC with an honest gap where a machine stopped reporting, a searchable event log with the agent's original payload, retention made explicit on every screen, and CSV export of exactly what a filter selects), and runs customer sessions: who rented which PC until when, what equipment the desk was short of at the start, every transition in the audit trail, and an opt-in disconnection policy that warns and then escalates when a rented machine stops reporting. The alert policy is editable from the settings screen. Stage 11 attacked the result: every route now declares the access it needs and is refused before its body is parsed, each request class has a per-address budget, an oversized body is answered rather than read, HSTS is sent only where TLS actually terminates, and query strings never reach a log line. Stage 12 put the real agent binary under load: 10, 30, 50 and 100 simulated PCs over pinned TLS, measured server and simulator CPU/memory, stopped and restarted the server and PostgreSQL without event loss, and documented the one-hour idle and real-LAN deviations rather than papering over them. Stage 13 added packaging and deployment: a WiX MSI for the Windows agent, a `KRIDAServer` LocalService host reading an ACL-protected `server.env`, install/uninstall scripts with a live port and firewall verifier, database backup/restore and LAN naming and certificate guidance - exercised elevated on Windows on one host, with unsigned packages and no multi-machine venue LAN run yet. Stage 14 added a reproducible thirteen-step acceptance harness under `scripts/e2e/` and executed the product-brief scenario against the release server, five separate agent runtimes with scripted peripherals and real Edge/Chrome browsers, publishing timestamped evidence, screenshots and every deviation in [`docs/END_TO_END_ACCEPTANCE.md`](docs/END_TO_END_ACCEPTANCE.md). Stage 15 completed commercial readiness: administrator, installation, troubleshooting, versioning, demo-environment, support and design-only mobile architecture documents; deterministic release bundles with `RELEASE-MANIFEST.json`, per-file `SHA256SUMS.txt` and zip SHA-256 sidecars verified by `scripts/release/verify-release.ps1`; and the tagged **v1.0.0** release with release notes and checksums in [`docs/releases/v1.0.0.md`](docs/releases/v1.0.0.md) and [`docs/RELEASES.md`](docs/RELEASES.md). Operational start points: [Installation](docs/INSTALLATION.md), [Administration](docs/ADMINISTRATION.md), [Troubleshooting](docs/TROUBLESHOOTING.md), [Versioning and upgrades](docs/VERSIONING.md) and [Support](docs/SUPPORT.md). Measurements and their caveats are in [`docs/PERFORMANCE.md`](docs/PERFORMANCE.md).

The delivery plan is defined in [`docs/PROJECT_ROADMAP.md`](docs/PROJECT_ROADMAP.md). Work proceeds one verified stage at a time; a stage is only marked complete when its functional, security and regression tests actually pass on real hardware.

To run the dashboard locally: `cd web`, `cmd /c "pnpm install"`, `cmd /c "pnpm build"`, then start the server and open it — the server serves the build from the same origin as the API. [`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md) §4.5 has the full sequence.

---

## Documentation

| Document | Purpose |
| --- | --- |
| [Project Roadmap](docs/PROJECT_ROADMAP.md) | Stages, acceptance criteria and commit strategy |
| [Architecture](docs/ARCHITECTURE.md) | System design, data model, protocol and deployment topology |
| [Security](docs/SECURITY.md) | Threat model, controls, credential lifecycle, disclosure policy |
| [Development](docs/DEVELOPMENT.md) | Toolchain, build, test and Git workflow |
| [Installation](docs/INSTALLATION.md) | Task-oriented v1.0.0 install, release verification, agent enrolment and portable evaluation |
| [Administration](docs/ADMINISTRATION.md) | Roles, accounts, enrolment tokens, daily operations, retention, backup/PKI custody, maintenance |
| [Troubleshooting](docs/TROUBLESHOOTING.md) | Symptom-driven diagnosis from server/TLS to agent, alerts, dashboard and backups |
| [Deployment](docs/DEPLOYMENT.md) | Detailed installer, server service, ports/firewall, PKI and LAN naming, backup/restore/upgrade runbook |
| [Versioning and Releases](docs/VERSIONING.md) | Semantic versioning, compatibility, upgrade/rollback, release process |
| [Releases](docs/RELEASES.md) | Released artefacts, checksums and release notes index |
| [Demo Environment](docs/DEMO_ENVIRONMENT.md) | Definition and reproduction of the acceptance and portable evaluation environments |
| [Support](docs/SUPPORT.md) | Support scope, channels, expectations and explicit v1.0.0 exclusions |
| [Mobile Architecture](docs/MOBILE_ARCHITECTURE.md) | Future companion design only - no app is built or claimed |
| [Testing Strategy](docs/TESTING_STRATEGY.md) | Test pyramid, security matrix, performance methodology, release verification |
| [Performance](docs/PERFORMANCE.md) | Measured load, recovery and soak results with hardware and method |
| [End-to-End Acceptance](docs/END_TO_END_ACCEPTANCE.md) | Stage 14 acceptance evidence: steps, timestamps, artefacts and deviations |
| [Decisions](docs/DECISIONS.md) | Architecture decision records and trade-offs |
| [Project Status](docs/PROJECT_STATUS.md) | Current state, test results, known limitations |
| [AGENTS.md](AGENTS.md) | Engineering rules for contributors and AI agents |

---

## Security

KRIDA handles authentication credentials, device fingerprints and a complete history of who did what in the venue. It is treated as security-sensitive infrastructure software:

- every agent has a unique credential — no shared secret is ever embedded in a binary;
- agent provisioning is token-based, single-use and expires;
- communication is encrypted with TLS, including on the local network;
- authorization is enforced server-side on every request;
- administrative actions are written to an append-only audit trail.

**KRIDA does not implement stealth installation, hidden surveillance, keystroke logging, screen capture, credential collection or unauthorised remote control.** The venue owner installs and authorises the agent explicitly. Any request to add such capability is out of scope for this project.

To report a vulnerability, follow [docs/SECURITY.md](docs/SECURITY.md#vulnerability-disclosure). Please do not open a public issue for a security defect.

---

## License

Proprietary. Copyright (c) 2025 KRIDA. All rights reserved. See [LICENSE](LICENSE).
