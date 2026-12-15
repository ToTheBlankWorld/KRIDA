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
│   └── krida-cli/          Operator CLI for provisioning            (planned)
├── web/                    React dashboard (Vite, React 19, TypeScript, Tailwind)
├── docs/                   Architecture, security, roadmap, testing, deployment
├── deploy/                 Windows agent WiX MSI source (Stage 13)
└── scripts/                Developer, packaging, deployment and acceptance automation
```

Components marked *(planned)* are introduced by their roadmap stage; they are listed here so the layout is stable and predictable from the start.

---

## Project status

KRIDA is under active development and is **not yet production-ready**. The authoritative, always-current record of what is built, tested and outstanding is [`docs/PROJECT_STATUS.md`](docs/PROJECT_STATUS.md).

Stages 00–14 are complete: agents detect and report peripherals over pinned TLS, the server turns those events into governed alerts, and a venue owner can sign in to a dashboard that lists the fleet, works the alert queue, reads the event log and audit trail, sees a new alert arrive without reloading, keeps a register of the peripherals the venue owns — registering, assigning, retiring and reconciling them against what the PCs actually report — reads history (CPU, memory and disk trends per PC with an honest gap where a machine stopped reporting, a searchable event log with the agent's original payload, retention made explicit on every screen, and CSV export of exactly what a filter selects), and runs customer sessions: who rented which PC until when, what equipment the desk was short of at the start, every transition in the audit trail, and an opt-in disconnection policy that warns and then escalates when a rented machine stops reporting. The alert policy is editable from the settings screen. Stage 11 attacked the result: every route now declares the access it needs and is refused before its body is parsed, each request class has a per-address budget, an oversized body is answered rather than read, HSTS is sent only where TLS actually terminates, and query strings never reach a log line. Stage 12 put the real agent binary under load: 10, 30, 50 and 100 simulated PCs over pinned TLS, measured server and simulator CPU/memory, stopped and restarted the server and PostgreSQL without event loss, and documented the one-hour idle and real-LAN deviations rather than papering over them. Stage 13 added packaging and deployment: a WiX MSI for the Windows agent, a `KRIDAServer` LocalService host reading an ACL-protected `server.env`, install/uninstall scripts with a live port and firewall verifier, database backup/restore and LAN naming and certificate guidance — exercised elevated on Windows on one host, with unsigned packages and no multi-machine venue LAN run yet. Stage 14 added a reproducible thirteen-step acceptance harness under `scripts/e2e/` and executed the product-brief scenario against the release server, five separate agent runtimes with scripted peripherals and real Edge/Chrome browsers, publishing timestamped evidence, screenshots and every deviation in [`docs/END_TO_END_ACCEPTANCE.md`](docs/END_TO_END_ACCEPTANCE.md). Commercial readiness is the remaining stage. Measurements and their caveats are in [`docs/PERFORMANCE.md`](docs/PERFORMANCE.md); deployment instructions are in [`docs/DEPLOYMENT.md`](docs/DEPLOYMENT.md).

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
| [Deployment](docs/DEPLOYMENT.md) | Installer, server service, ports/firewall, PKI and LAN naming, backup/restore/upgrade |
| [Testing Strategy](docs/TESTING_STRATEGY.md) | Test pyramid, security matrix, performance methodology |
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
