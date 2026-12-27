<div align="center">

# KRIDA

**LAN-first monitoring, peripheral asset protection and venue operations for gaming centres.**

[![CI](https://github.com/ToTheBlankWorld/KRIDA/actions/workflows/ci.yml/badge.svg)](https://github.com/ToTheBlankWorld/KRIDA/actions/workflows/ci.yml)
[![Version](https://img.shields.io/badge/version-v1.0.0-14b8a6.svg)](docs/releases/v1.0.0.md)
[![License](https://img.shields.io/badge/license-proprietary-lightgrey.svg)](LICENSE)
[![Dashboard](https://img.shields.io/badge/dashboard-React%2019%20%2B%20TypeScript-0ea5e9.svg)](web/)
[![Accessibility](https://img.shields.io/badge/axe--core%20audit-0%20violations-22c55e.svg)](#dashboard-experience)

</div>

---

<p align="center">
  <img src="docs/screenshots/overview-dark.webp" alt="KRIDA venue console overview in the Night Broadcast design: critical venue status board, fleet availability, telemetry strip and venue floor map" width="100%">
</p>

> **KRIDA v1.0.0** is the first tagged release: a single-venue, on-premises product for
> Windows gaming centres. It runs entirely on the venue LAN — no cloud account, no
> subscription and no outbound telemetry are required for the core product.

---

## Screenshots

The gallery was recaptured from the production build in the **Night Broadcast** redesign
with its black-and-blue / white-and-blue palette, Geist typography, ASCII Field backdrop and
**Liquid Glass UI v4** controls (D-095, D-096, D-097, D-098). Every image is a real 1440×900 desktop or 390×844 mobile viewport in dark or light
theme, driven through the same-origin UI fixture by `web/scripts/ui-qa.mjs`. The full set of
72 WebP images — all 52 route states (13 screens × dark/light × 1440×900/390×844) plus
key command-palette, navigation, dialog and drawer captures — lives in
[`docs/screenshots/`](docs/screenshots/).

### Dashboard tour — dark theme

| Overview | Alerts |
| :---: | :---: |
| <img src="docs/screenshots/overview-dark.webp" alt="Overview: critical status board, availability meter, telemetry strip and venue floor map" width="100%"> | <img src="docs/screenshots/alerts-dark.webp" alt="Alerts queue with state tabs, severity, kind and PC filters and the alert table" width="100%"> |
| **Overview** — the venue's live status board, six telemetry cells, floor map grouped by zone and the open queues. | **Alerts** — URL-driven state, severity, kind and PC filters with a contained, count-announced table. |

| Alert detail | Sessions |
| :---: | :---: |
| <img src="docs/screenshots/alert-detail-dark.webp" alt="Alert detail with what happened, history, evidence and acknowledge and resolve actions" width="100%"> | <img src="docs/screenshots/sessions-dark.webp" alt="Sessions desk board listing active and ended rentals with customer, PC, elapsed time and booked end" width="100%"> |
| **Alert detail** — evidence, transition history and reason-required acknowledge/resolve dialogs. | **Sessions** — who is on which machine, start, inspect, extend and end with the desk equipment check. |

| Fleet | PC detail |
| :---: | :---: |
| <img src="docs/screenshots/fleet-dark.webp" alt="Fleet table with sortable columns for status, devices, open alerts, last seen and agent version" width="100%"> | <img src="docs/screenshots/pc-detail-dark.webp" alt="PC detail with vitals, session card, CPU, memory and disk history charts with visible gaps" width="100%"> |
| **Fleet** — every enrolled PC with heartbeat status, device count, open alerts and agent version. | **PC detail** — vitals, session state, health history with honest outages, peripherals and the register. |

| Inventory | Register dialog |
| :---: | :---: |
| <img src="docs/screenshots/inventory-dark.webp" alt="Inventory register with search, category, state and needs-attention filters and observation badges" width="100%"> | <img src="docs/screenshots/register-dialog-dark.webp" alt="Register a peripheral dialog with label, category, serial, notes and PC assignment" width="100%"> |
| **Inventory** — owned equipment, observation state, assignments, CSV import/export and row actions. | **Register dialog** — labelled, validated form in the ruled focus-managed dialog surface. |

| Events | Event report drawer |
| :---: | :---: |
| <img src="docs/screenshots/events-dark.webp" alt="Event log with occurred timestamp, kind, PC, device and inspect action" width="100%"> | <img src="docs/screenshots/event-drawer-dark.webp" alt="Event report drawer showing identifiers, received timestamp and raw JSON payload" width="100%"> |
| **Events** — raw agent reports with filters, keyset paging and CSV export. | **Event report** — right-hand inspection drawer with metadata and the untouched payload. |

| Audit | Settings |
| :---: | :---: |
| <img src="docs/screenshots/audit-dark.webp" alt="Audit trail table with date filters, search, export and retention note" width="100%"> | <img src="docs/screenshots/settings-dark.webp" alt="Settings page with disconnection policy controls and alert rules tab" width="100%"> |
| **Audit** — append-only trail with date bounds, actor/action/target detail and export. | **Settings** — opt-in disconnection policy, derived escalation threshold, confirmation dialog and per-kind rules. |

| Rule dialog | Administration |
| :---: | :---: |
| <img src="docs/screenshots/rule-dialog-dark.webp" alt="Alert rule edit dialog with outside-session and in-session severity choices, verification and cooldown seconds" width="100%"> | <img src="docs/screenshots/administration-dark.webp" alt="Administration screen with Operators and Enrolment tokens tabs, roles, status and deactivation actions" width="100%"> |
| **Rule dialog** — both severity contexts, exact whole-second fields with validation and an enabled switch. | **Administration** — operator accounts and one-time enrolment tokens, split by permission. |

| Operator sign-in | Page not found |
| :---: | :---: |
| <img src="docs/screenshots/login-dark.webp" alt="KRIDA sign-in with oversized Night Broadcast headline, pipeline steps and ruled access panel" width="100%"> | <img src="docs/screenshots/not-found-dark.webp" alt="On-brand 404 screen with oversized numerals and routes back to the console" width="100%"> |
| **Sign-in** — the product's front door, with safe post-login redirect and inline error states. | **404** — a useful dead end with direct links to the working channels. |

### Light theme

| Overview | Inventory |
| :---: | :---: |
| <img src="docs/screenshots/overview-light.webp" alt="Overview in light theme: white ground, blue primary actions and glass controls" width="100%"> | <img src="docs/screenshots/inventory-light.webp" alt="Inventory in light theme" width="100%"> |

| PC detail | Settings |
| :---: | :---: |
| <img src="docs/screenshots/pc-detail-light.webp" alt="PC detail in light theme" width="100%"> | <img src="docs/screenshots/settings-light.webp" alt="Settings in light theme" width="100%"> |

| Command palette | Sign-in |
| :---: | :---: |
| <img src="docs/screenshots/command-palette-light.webp" alt="Command palette in light theme showing page and live PC results" width="100%"> | <img src="docs/screenshots/login-light.webp" alt="Sign-in in light theme" width="100%"> |

### Responsive and mobile

| Sign-in (mobile, light) | Overview (mobile, dark) |
| :---: | :---: |
| <img src="docs/screenshots/login-mobile-light.webp" alt="KRIDA sign-in on a 390px phone viewport" width="100%"> | <img src="docs/screenshots/overview-mobile.webp" alt="Overview on a 390px phone viewport with stacked status board, telemetry and floor tiles" width="100%"> |

| Navigation drawer | Alerts (mobile, dark) |
| :---: | :---: |
| <img src="docs/screenshots/navigation-mobile.webp" alt="Mobile navigation drawer opened over the console, with the grouped section links and venue server card" width="100%"> | <img src="docs/screenshots/alerts-mobile-dark.webp" alt="Alert queue on a 390px phone viewport" width="100%"> |

More mobile captures: `sessions-mobile-dark.webp`, `pc-detail-mobile-dark.webp`,
`inventory-mobile-light.webp`, `settings-mobile-light.webp`,
`administration-mobile-light.webp` and the `*-mobile-light.webp` set in
[`docs/screenshots/`](docs/screenshots/).

---

## What KRIDA is

KRIDA is an on-premises monitoring and asset-protection platform for gaming centres,
internet cafés and e-sports venues operating shared gaming PCs. A Windows agent runs on
every PC, an Axum server aggregates events into alerts, and a React dashboard shows the
venue owner what is happening right now.

Gaming centres rent equipment with every PC: gaming mice, keyboards, headsets, controllers
and USB accessories. That equipment is frequently unplugged — to move it, by accident, or to
steal it. KRIDA makes every one of those events visible in real time and turns the ones that
matter into actionable, auditable alerts.

| Risk | KRIDA response |
| --- | --- |
| A registered peripheral is unplugged and carried out of the venue | Event-driven monitoring raises an attributed alert once a removal outlives the venue's verification window; a reseated cable stays quiet |
| A customer swaps the centre's mouse for an identical-looking one | Device identity follows hardware identity (instance ID, VID/PID and serial where available), not appearance |
| An unknown USB device is plugged in | Unknown-device detection reports the arrival for operator review |
| A PC goes down or the agent stops reporting | Heartbeat-driven liveness flags silent PCs instead of ignoring them |
| Peripherals vanish with no record of when | Filterable event history and an append-only audit trail survive restarts |
| The server or network drops out | The agent keeps a bounded local outbox and drains it after reconnection |

A device disappearing is **not** proof of theft. Dongles get reseated, hubs lose power,
drivers reset, machines reboot and laptops suspend. KRIDA classifies each disconnection
against context — parent hub, session state, removal debounce and correlated system events —
and only escalates what is genuinely unexplained.

---

## Dashboard experience

The dashboard carries the **"Night Broadcast"** identity: a stadium scoreboard crossed
with a broadcast control desk, dressed with **Liquid Glass UI v4** material across every
control. Obsidian black and midnight blue carry dark mode with one electric-blue signature;
light mode is white and blue. Hard 1–2 px rules and oversized Geist headings hold the
hierarchy, while critical red, amber, sky and mint stay reserved for state.

- **Typography** — self-hosted **Geist Variable** for display, scoreboard numerals and body
  copy, with **Geist Mono** for indices, timestamps and identifiers. Fonts are bundled
  through `@fontsource`; there are no external font requests.
- **Two complete themes** — black and electric blue in dark mode, white and blue in light
  mode, with independent palette values enforced by a contrast test, no flash before first
  paint (`public/theme-init.js`) and a synced `theme-color`.
- **ASCII Field backdrop** — the sign-in stage and the boot loader use the vendored
  Opensource UI `AsciiFieldBackground` (attributed in source): a drifting 2D-canvas ASCII
  height field with a spring-driven blue wake that follows the pointer and adapts to the
  active theme. The old CSS grid backdrop is retired.
- **Liquid Glass control shell** — the desktop sidebar follows the Aceternity UI
  `Sidebar` pattern: a clean full-height 72 px glass-and-obsidian icon rail at rest that
  expands to 256 px on hover or keyboard focus, sliding its labels in while the active
  selection still travels as a Liquid Glass lens (`GlassLens`). It has no inner boxed
  track and never scrolls horizontally. The utility band carries a breadcrumb trail,
  Ctrl/⌘ + K command palette, venue clock, live-channel badge, glass theme toggle, glass
  account dropdown and a venue-server popover. On phones the five-item dock is a floating
  liquid glass tab bar with the same travelling lens and a modal navigation drawer.
  No-hover devices keep the labelled sidebar open.
- **Every control is Liquid Glass** — `Button` and `LinkButton` render glass pills for
  primary, secondary, ghost, danger and icon actions; every form and list filter uses
  `GlassSelect` (compact glass pills matching the Audit date filters); all action menus
  use `GlassDropdownMenu`/`GlassMenu`; popovers use `GlassPopover`; toggles use the
  liquid `Switch`; and toasts use `GlassToaster` with page-lean, ripple and swipe. Selects,
  menus and popovers open with Liquid Glass `GlassPopup` physics at the quick tempo.
- **Overview signature** — a composited status board: electric-blue broadcast marquee,
  colour rail, oversized status word, critical / needs-review / quiet counts, a large
  fleet-availability percentage with segmented meter, six-cell telemetry strip, and a
  venue floor laid out by real PC location with station state, open count and glass
  Open / Alerts quick actions.
- **Every workflow present** — login, alerts queue and detail with acknowledge/resolve
  reasons, sessions start/detail/extend/end with desk-equipment confirmation, fleet and PC
  detail with CPU/memory/disk histories that draw outages as gaps, inventory register /
  edit / assign / retire with CSV import and export, raw events with an inspection drawer,
  audit with date bounds, policy and alert-rule settings, and permission-aware operator and
  enrolment-token administration.
- **Liquid Glass UI v4 components** — the official `liquid-glass.json` registry is vendored
  under `web/src/components/liquid-glass/` with `@ui-sdk/core` and `@ui-sdk/react`. All 22
  requested controls are wired into real screens: `GlassButton`, `GlassActionButton` with
  sweep, `GlassTabs`, `GlassTabBar`, `GlassBadge`, `GlassSlideToConfirm`, `GlassCard`,
  `RangeSlider`, `GlassSwitch`, `GlassCheckbox`, `GlassSelect`, `GlassButtonGroup`,
  `GlassDropdownMenu`, `GlassPopover`, `GlassMenu`, `GlassSearch`, `GlassInput`,
  `GlassDialog`, `GlassAccordion`, `GlassToaster` and `GlassDateReel`.
- **Motion** — page reveals, staggered tables and lists, board rise, dialog/drawer/palette
  entrances, bar fills, live-dot pings, Liquid Glass lens travel, hover swell, press light,
  hold-and-pull, popup morph/stretch, theme-swap crossfade with an anchored accent wash,
  and slow ticker marquees. Motion only explains state and fully collapses under
  `prefers-reduced-motion`.
- **Responsive by construction** — 390 px layouts have no horizontal page overflow; dense
  tables scroll inside focusable local containers; headers wrap their action rows; dialogs,
  drawers and menus stay inside the viewport.
- **Accessible by construction** — semantic landmarks and headings, labelled controls,
  visible focus rings, keyboard operation for every menu/tab/dialog/command-palette control,
  focus trap + Escape + opener focus restore, live announcements, sufficient contrast in
  both themes and reduced-motion support.

The complete design system, token tables, component rules, per-route inventory, verification
evidence and fixture boundary are recorded in [`docs/UI_REDESIGN.md`](docs/UI_REDESIGN.md).

### Verification evidence

| Check | Result | Method |
| --- | --- | --- |
| axe-core automated audit (WCAG 2.0/2.1/2.2 A/AA and best-practice rules) | **Passed — 0 violations** across **52 route states** and **28 overlay states** | axe-core 4.14.1 in headless Chrome against the production build, both themes, 1440×900 and 390×844, after entrance animations settle |
| Page overflow at 390 px | **Passed — 0 failures** across every mobile route state | Live `documentElement.scrollWidth − innerWidth` measurement |
| Console / page errors | **Passed — 0 unexpected errors** | Console and pageerror listeners; only the expected pre-login `/auth/me` 401 probes are filtered |
| Browser flows | **Passed - 28 / 28** | Sidebar rests as a 72 px icon rail with no horizontal scroll, expands on hover and navigates; command palette → real PC; Overview glass quick search → real PC; floor quick action → filtered alerts; acknowledge + resolve alert with glass action dialogs; start / detail / extend / verify / end session with glass select, checkbox and slide-to-confirm; inventory register, edit, reassign, unassign, retire, restore and CSV import; events drawer and audit date filter; events, audit and inventory CSV exports plus template download; policy confirmation and rule edit; operator create, token create/reveal and operator deactivate; theme toggle, change password and sign out; mobile drawer, palette, session flow and theme toggle |
| `pnpm typecheck` | **Passed** | `tsc -b --pretty false` |
| `pnpm lint` | **Passed** | ESLint 9 with type-aware rules; no checks disabled |
| `pnpm test` | **Passed — 17 suites, 164 tests** | Jest 30 + Testing Library + jsdom |
| `pnpm build` | **Passed** | Webpack 5 production build with SWC and Tailwind CSS 4 |
| `pnpm bundle:check` | **Passed** | JS 563.2 KiB / 640, CSS 25.6 KiB / 28, entry 379.5 KiB / 410 (gzip) |
| Firefox / Safari | **Not tested** | Browser evidence is Chromium-only |
| NVDA / TalkBack screen-reader pass | **Not tested** | Automated rules and keyboard/focus flows passed; a manual screen-reader pass remains open |

Raw QA output is in [`docs/ui-audit-report.json`](docs/ui-audit-report.json). The browser tests
run against `web/scripts/ui-fixture.mjs`, an in-memory implementation of the dashboard's HTTP
and WebSocket contract with realistic demo data. The fixture is a QA dependency and is never
bundled; the Rust server, PostgreSQL and physical gaming PCs were not part of this frontend
change and remain the production authorities.

---

## Run the dashboard locally

### One-click local stack (Windows)

Double-click `start.bat` in the project root (or run it from a terminal). It checks the
prerequisites (Docker Desktop running, `cargo`, Node.js 22+, `pnpm`, `curl`), starts the
development PostgreSQL container (`deploy/dev/docker-compose.yml`), runs
`cargo build --workspace --release`, installs/builds the web dashboard with `pnpm` only
when `web/dist` is missing or stale, creates the local database `krida_local`, starts
`krida-server.exe` on `http://127.0.0.1:8080` serving `web/dist`, creates a local owner
account on first run (the generated password is printed and stored in the git-ignored
`target/dev-run/owner-password.txt`), starts a local `krida-agent.exe console` that enrols
with a one-time token and reports this PC to the dashboard, opens the dashboard in the
default browser and prints status and stop instructions.

Press any key in the launcher window to stop the agent, server and PostgreSQL container.
If the window was already closed, run `start.bat stop` from the project root (or use the
`taskkill` / `docker compose ... stop` commands printed by the launcher). Set
`KRIDA_START_PORT` to change port 8080 or `KRIDA_START_AGENT=0` to skip the local agent.
Runtime logs and state live in the git-ignored `target/dev-run/` directory.

### Manual dashboard build

```powershell
cd web
cmd /c "pnpm install"
cmd /c "pnpm test"          # 17 suites, 164 tests
cmd /c "pnpm typecheck"
cmd /c "pnpm lint"
cmd /c "pnpm build"         # emits web/dist, served by the Rust server
cmd /c "pnpm bundle:check"
```

For UI work without a venue server:

```powershell
cd web
cmd /c "pnpm build"
cmd /c "pnpm fixture"       # http://127.0.0.1:4173 — production build + in-memory API
# sign in with owner@venue.local / krida-demo-pass
cmd /c "pnpm ui:qa"         # full browser matrix, axe audit, flows; add --screenshots ../docs/screenshots
```

`pnpm dev` starts the Webpack dev server at `http://127.0.0.1:3000` and proxies `/api` and
`/healthz` to the local KRIDA server (`KRIDA_DEV_SERVER`, default `https://127.0.0.1:8080`).
The production dashboard is served same-origin by the Rust server from `web/dist` with a
strict `script-src 'self'` Content Security Policy and no external requests.

---

## Architecture at a glance

```text
+---------------------------- GAMING CENTRE LAN -----------------------------+
|                                                                            |
|   +--------------+   +--------------+   +--------------+                   |
|   |  Gaming PC   |   |  Gaming PC   |   |  Gaming PC   |   ... 30-100+     |
|   | KRIDA Agent  |   | KRIDA Agent  |   | KRIDA Agent  |                   |
|   +------+-------+   +------+-------+   +------+-------+                   |
|          |                  |                  |                           |
|          +-------- TLS + per-agent credentials (CA-pinned) ----+          |
|                                 |                              |          |
|                                 v                              |          |
|                      +-------------------+      +--------------+-------+  |
|                      |   KRIDA Server    |<---->|      PostgreSQL       |  |
|                      |   (Axum + Tokio)  |      |      (persistence)    |  |
|                      +---------+---------+      +-----------------------+  |
|                                | HTTPS + WebSocket                         |
|                                v                                           |
|                      +-------------------+                                 |
|                      |  Owner Browser    |   KRIDA Dashboard (React + TS)  |
|                      +-------------------+                                 |
|                                                                            |
+----------------------------------------------------------------------------+
```

| Component | Language | Responsibility |
| --- | --- | --- |
| **KRIDA Agent** | Rust (Windows service) | Native device notifications, peripheral inventory, PC health, bounded offline event queue |
| **KRIDA Server** | Rust (Tokio + Axum) | Agent authentication, event ingestion, alert engine, sessions, RBAC, audit, REST + WebSocket API |
| **KRIDA Dashboard** | React 19 + TypeScript | Fleet overview, live monitoring, alerts, sessions, inventory, event history, audit, settings and administration |

See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) for the full design and
[`docs/DECISIONS.md`](docs/DECISIONS.md) for the reasoning behind each architectural choice.

---

## Repository layout

```text
KRIDA/
├── Cargo.toml              Rust workspace manifest
├── crates/
│   ├── krida-core/         Domain model, protocol contracts, shared errors (no I/O)
│   ├── krida-agent/        Device detection engine, service host, authenticated transport
│   └── krida-server/       Central Axum server, bootstrap binary and service host
├── web/                    React dashboard (React 19, TypeScript, Radix UI, Tailwind CSS 4, Webpack 5, Jest 30)
│   ├── scripts/            Bundle budget, UI fixture and browser QA harness
│   └── src/                App shell, design tokens, primitives, routes and tests
├── docs/                   Architecture, security, operations, testing, screenshots and design record
├── deploy/                 Windows agent packaging assets and local Docker Compose
└── scripts/                Developer, packaging, release, smoke and acceptance automation
```

---

## Project status

**KRIDA v1.0.0 is the first tagged release.** It is a single-venue Windows product ready
for supported deployment under the limitations recorded in
[`docs/PROJECT_STATUS.md`](docs/PROJECT_STATUS.md) and
[`docs/SUPPORT.md`](docs/SUPPORT.md) — it is **not** a cloud service or multi-venue
platform, packages are **not code-signed**, and several hardware, LAN, browser and
PostgreSQL paths remain explicitly **Not tested**.

Stages 00–15 are complete: agents detect and report peripherals over pinned TLS; the
server turns events into governed alerts with an editable rule set; the dashboard lists
the fleet, works the alert queue, reads the raw event log and audit trail, and receives
new alerts live without reloading. The venue can register, assign, retire and reconcile
owned peripherals against what PCs actually report, import stock from CSV in one
all-or-nothing batch and export the filtered register, read CPU, memory and disk history
with honest gaps, and run customer sessions with equipment checks and an opt-in
disconnection policy. The authoritative record is [`docs/PROJECT_STATUS.md`](docs/PROJECT_STATUS.md).

The 2026 frontend redesigns (D-095 Night Broadcast, D-096 Liquid Glass UI v4 integration,
D-097 blue palette, ASCII Field backdrop, Geist typography and universal Liquid Glass
controls, D-098 Aceternity-style collapsible sidebar) change presentation and interaction only: routes, URL query state, API endpoints, mutation
payloads, Zod schemas, server-side authorisation and permission gates are unchanged. No
backend, agent or database code was modified.

---

## Documentation

| Document | Purpose |
| --- | --- |
| [UI Redesign and Design System](docs/UI_REDESIGN.md) | Night Broadcast direction, tokens, components, routes and verification evidence |
| [UI Audit Report](docs/ui-audit-report.json) | Raw browser QA output: route states, overlays, flows and axe results |
| [Project Roadmap](docs/PROJECT_ROADMAP.md) | Stages, acceptance criteria and commit strategy |
| [Architecture](docs/ARCHITECTURE.md) | System design, data model, protocol and deployment topology |
| [Security](docs/SECURITY.md) | Threat model, controls, credential lifecycle, disclosure policy |
| [Development](docs/DEVELOPMENT.md) | Toolchain, build, test and Git workflow |
| [Installation](docs/INSTALLATION.md) | Install, release verification, agent enrolment and portable evaluation |
| [Administration](docs/ADMINISTRATION.md) | Roles, accounts, enrolment tokens, operations, retention, backup/PKI custody |
| [Troubleshooting](docs/TROUBLESHOOTING.md) | Symptom-driven diagnosis from server/TLS to agent, alerts, dashboard and backups |
| [Deployment](docs/DEPLOYMENT.md) | Installer, server service, ports/firewall, PKI, LAN naming, backup/restore/upgrade |
| [Versioning and Releases](docs/VERSIONING.md) | Semantic versioning, compatibility, upgrade/rollback and release process |
| [Releases](docs/RELEASES.md) | Released artefacts, checksums, release notes index |
| [Demo Environment](docs/DEMO_ENVIRONMENT.md) | Acceptance and portable evaluation environment definition and reproduction |
| [Support](docs/SUPPORT.md) | Support scope, channels, expectations and explicit v1.0.0 exclusions |
| [Mobile Architecture](docs/MOBILE_ARCHITECTURE.md) | Future companion design only — no mobile app is built or claimed |
| [Testing Strategy](docs/TESTING_STRATEGY.md) | Test pyramid, security matrix, accessibility auditing and performance methodology |
| [Performance](docs/PERFORMANCE.md) | Measured load, recovery and soak results with hardware and method |
| [End-to-End Acceptance](docs/END_TO_END_ACCEPTANCE.md) | Acceptance evidence: steps, timestamps, artefacts and deviations |
| [Decisions](docs/DECISIONS.md) | Architecture decision records and trade-offs |
| [Project Status](docs/PROJECT_STATUS.md) | Current state, test results, known limitations |
| [AGENTS.md](AGENTS.md) | Engineering rules for contributors and AI agents |

---

## Security

KRIDA handles authentication credentials, device fingerprints and a complete history of
who did what in the venue. It is treated as security-sensitive infrastructure software:

- every agent has a unique credential — no shared secret is ever embedded in a binary — rotated
  automatically and subject to a server-enforced maximum age;
- agent provisioning is token-based, single-use and expires;
- communication is encrypted with TLS, including on the local network, pinned to the venue CA and
  replaceable through a cross-signed rollover without re-enrolling the fleet;
- authorization is enforced server-side on every request, with a strict Content Security
  Policy on the dashboard;
- administrative actions are written to an append-only audit trail.

**KRIDA does not implement stealth installation, hidden surveillance, keystroke logging,
screen capture, credential collection or unauthorised remote control.** The venue owner
installs and authorises the agent explicitly. Any request to add such capability is out
of scope for this project.

To report a vulnerability, follow
[`docs/SECURITY.md`](docs/SECURITY.md#vulnerability-disclosure). Please do not open a
public issue for a security defect.

---

## License

Proprietary. Copyright (c) 2025–2026 KRIDA. All rights reserved. See [LICENSE](LICENSE).
