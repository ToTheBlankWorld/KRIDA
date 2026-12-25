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
  <img src="docs/screenshots/overview-dark.webp" alt="KRIDA dashboard overview in dark theme showing venue status, equipment and alert counters, the open alert queue and the fleet list" width="100%">
</p>

> **KRIDA v1.0.0** is the first tagged release: a single-venue, on-premises product for
> Windows gaming centres. It runs entirely on the venue LAN — no cloud account, no
> subscription and no outbound telemetry are required for the core product.

---

## Screenshots

All screenshots were captured from the release server (`krida-server.exe`) serving the
production dashboard over loopback TLS with a scratch PostgreSQL database and a scratch
venue CA. Demo data was seeded through the product's own HTTP API (enrollment tokens,
agent heartbeats and events, inventory, sessions, alerts and policy) - never through raw
SQL inserts.

> **Gallery note:** the images below were captured before the December 2026
> dashboard refreshes (D-086 through D-094). Routes, controls and flows are unchanged;
> the palette, K-tile logo, shell and overview/login layout now follow the "floor control"
> identity described under [Dashboard experience](#dashboard-experience), with the full
> Glisse control set and Liquid Glass UI surfaces/animations added by D-093 and D-094.

### Dashboard tour — dark theme

| Overview | Alerts |
| :---: | :---: |
| <img src="docs/screenshots/overview-dark.webp" alt="Overview: venue status banner, six KPI cards, open alert queue and fleet summary" width="100%"> | <img src="docs/screenshots/alerts-dark.webp" alt="Alerts queue with severity, state, PC and filter controls" width="100%"> |
| **Overview** — venue health, critical alert count, open queue and fleet at a glance. | **Alerts** — every rule-engine alert with filters, state badges and pagination. |

| Alert detail | Sessions |
| :---: | :---: |
| <img src="docs/screenshots/alert-detail-dark.webp" alt="Alert detail with what happened, history and raw evidence JSON" width="100%"> | <img src="docs/screenshots/sessions-dark.webp" alt="Sessions board listing active and ended rentals with customer, PC, duration and state" width="100%"> |
| **Alert detail** — what happened, history, raw evidence and acknowledge/resolve actions. | **Sessions** — who is on which PC, booked end, extensions and ended sessions. |

| Fleet | PC detail |
| :---: | :---: |
| <img src="docs/screenshots/fleet-dark.webp" alt="Fleet table listing eight enrolled PCs with status, device count, open alerts and agent version" width="100%"> | <img src="docs/screenshots/pc-detail-dark.webp" alt="PC detail with vitals, active session, health history chart and peripheral table" width="100%"> |
| **Fleet** — enrolled gaming PCs with heartbeat-driven status and sortable columns. | **PC detail** — vitals, active session, CPU/memory/disk history and connected peripherals. |

| Inventory | Register dialog |
| :---: | :---: |
| <img src="docs/screenshots/inventory-dark.webp" alt="Inventory register of venue peripherals with state, observation, assigned PC and serial" width="100%"> | <img src="docs/screenshots/register-dialog-dark.webp" alt="Register a peripheral dialog with label, category, serial, notes and PC assignment" width="100%"> |
| **Inventory** — owned equipment, in-place/missing observation and assignment to PCs, with CSV import and filtered export. | **Register dialog** — accessible modal form with focus handling and validation. |

| Events | Audit |
| :---: | :---: |
| <img src="docs/screenshots/events-dark.webp" alt="Event log with occurred timestamp, kind, PC, device and inspect action" width="100%"> | <img src="docs/screenshots/audit-dark.webp" alt="Audit trail showing actor, action and target for operator and system activity" width="100%"> |
| **Events** — raw agent reports kept as evidence, filterable and keyset-paginated. | **Audit** — append-only record of who did what, with CSV export. |

| Settings | Sign-in |
| :---: | :---: |
| <img src="docs/screenshots/settings-dark.webp" alt="Settings page with disconnection policy and editable alert rules table" width="100%"> | <img src="docs/screenshots/login-dark.webp" alt="KRIDA split sign-in screen with product highlights and operator sign-in form" width="100%"> |
| **Settings** — disconnection policy and per-kind alert rules. | **Sign-in** — LAN-first operator sign-in with a secure HTTP-only session cookie. |

### Light theme

| Overview | Alerts | Sessions |
| :---: | :---: | :---: |
| <img src="docs/screenshots/overview-light.webp" alt="Overview in light theme" width="100%"> | <img src="docs/screenshots/alerts-light.webp" alt="Alerts in light theme" width="100%"> | <img src="docs/screenshots/sessions-light.webp" alt="Sessions in light theme" width="100%"> |

| Fleet | Inventory | Settings |
| :---: | :---: | :---: |
| <img src="docs/screenshots/fleet-light.webp" alt="Fleet in light theme" width="100%"> | <img src="docs/screenshots/inventory-light.webp" alt="Inventory in light theme" width="100%"> | <img src="docs/screenshots/settings-light.webp" alt="Settings in light theme" width="100%"> |

<p align="center">
  <img src="docs/screenshots/login-light.webp" alt="KRIDA sign-in screen in light theme" width="72%">
</p>

### Responsive and mobile

| Sign-in (mobile) | Overview (mobile) |
| :---: | :---: |
| <img src="docs/screenshots/login-mobile.webp" alt="KRIDA sign-in on a 390px mobile viewport" width="100%"> | <img src="docs/screenshots/overview-mobile.webp" alt="Overview on a 390px mobile viewport with stacked KPI cards" width="100%"> |

| Navigation drawer (mobile) | Alerts (mobile) |
| :---: | :---: |
| <img src="docs/screenshots/navigation-mobile.webp" alt="Mobile navigation drawer opened over the dashboard" width="100%"> | <img src="docs/screenshots/alerts-mobile.webp" alt="Alerts list on a 390px mobile viewport" width="100%"> |

---

## What KRIDA is

KRIDA is an on-premises monitoring and asset-protection platform for gaming centres,
internet cafés and e-sports venues operating shared gaming PCs. A Windows agent runs on
every PC, an Axum server aggregates events into alerts, and a React dashboard shows the
venue owner what is happening right now.

Gaming centres rent equipment with every PC: gaming mice, keyboards, headsets,
controllers and USB accessories. That equipment is frequently unplugged — to move it, by
accident, or to steal it. KRIDA makes every one of those events visible in real time and
turns the ones that matter into actionable, auditable alerts.

### The problem KRIDA solves

| Risk | KRIDA response |
| --- | --- |
| A registered peripheral is unplugged and carried out of the venue | Event-driven monitoring raises an attributed alert once a removal outlives the venue's verification window; a reseated cable stays quiet |
| A customer swaps the centre's mouse for an identical-looking one | Device identity follows hardware identity (instance ID, VID/PID and serial where available), not appearance |
| An unknown USB device is plugged in | Unknown-device detection reports the arrival for operator review |
| A PC goes down or the agent stops reporting | Heartbeat-driven liveness flags silent PCs instead of ignoring them |
| Peripherals vanish with no record of when | Filterable event history and an append-only audit trail survive restarts |
| The server or network drops out | The agent keeps a bounded local outbox and drains it after reconnection |

### The design principle that keeps it honest

A device disappearing is **not** proof of theft. Dongles get reseated, hubs lose power,
drivers reset, machines reboot and laptops suspend. KRIDA classifies each disconnection
against context — parent hub, session state, removal debounce and correlated system
events — and only escalates what is genuinely unexplained. The owner gets signal, not
noise.

---

## Dashboard experience

The dashboard carries a **"floor control"** identity built for a gaming venue's front desk:
deep ink-navy surfaces in dark and cool paper surfaces in light, one electric sky-blue accent
for primary actions and focus, and amber, coral and emerald reserved for live floor status.
Archivo Variable's width axis gives headings and scoreboard numerals a condensed broadcast
voice while body text stays normal width, with Geist Mono kept for identifiers and numeric
data. The geometric **K** tile is the only brand ornament, and the layout itself carries the
product story: a venue floor grid, an availability meter and a sign-in LAN schematic.
Since D-093/D-094 the controls use the complete **Glisse** (Apple-style Liquid Glass for
React) control set over a subtle ambient colour/grid backdrop, while **Liquid Glass UI**
provides WebGL2 glass and animated effects for the overview status board, Settings tabs,
link buttons, sign-in action sweep, inputs, selects, dropdowns, dialogs, slide-to-confirm,
search palette, popovers, menus, accordion, date reels, toaster, button group, tab bar and
policy controls. Both libraries are themed from the KRIDA tokens; tables stay plain
readable surfaces so dense operational data never sits on a refraction effect.

- **New brand mark** - the flat K tile is a shared React component
  (`web/src/components/Brand.tsx`) and the same blue tile with a green signal dot is exported
  as `web/public/favicon.svg`.
- **Two complete themes** - ink-navy dark default (`#070b13`) and cool paper light
  (`#eef2f7`), with no flash before first paint (`public/theme-init.js`) and `theme-color`
  synced for browser chrome.
- **Bundled typography** — Archivo Variable (`@fontsource-variable/archivo/wdth.css`,
  weight 100–900 and width 62–125%) for interface, display and scoreboard text, and Geist
  Mono Variable for identifiers and numerics, served from the same origin through
  `@fontsource-variable/*` (no external font request, compatible with the strict CSP).
  Display headings use 84% width, section titles 90% and metric numerals 78%.
- **Sign-in floor schematic** - the sign-in page opens with a condensed headline and a
  token-drawn SVG **venue signal path**: 24 gaming stations in three rows, one alert station
  and one active session, a server rack, an operator desk and an animated LAN backbone, with
  a legend and the three-step pipeline (gaming PCs → venue server → operator desk). The panel
  is hidden below `sm` so the form stays immediately reachable on a phone.
- **Operations shell and overview** — the sidebar is a floating glass rail with the brand
  header, sentence-case navigation groups, an active glass selection and a server
  card (version, protocol, LAN scope); the sticky glass top bar adds a local **venue
  clock**, live channel badge, theme switch and glass account menu. The overview is a
  WebGL `GlassCard` status board with an alert-colour rail, condensed headline and a
  **segmented fleet-availability meter**, followed by a six-cell metric strip and the
  **Venue floor** station grid (identity LED, device count or offline state, location, open
  alert rail/badge, right-click actions and legend). A live **On the floor now** panel lists
  active customer sessions beside the open **Needs attention** queue.
- **Deliberate motion** — every screen opens with a short rise/slide sequence, the sign-in
  page choreographs its columns and boots the floor-map stations, data tables and list rows
  stagger in, dialogs/menus/tooltips open and close, the mobile drawer slides in, buttons
  press, the availability meter fills and values count up. **Data loading uses
  layout-matched skeletons built from shadcn Skeleton**: the overview renders a
  status-board/stat-strip/station-grid skeleton, list screens render table skeletons with
  row placeholders and footer controls, detail screens render a detail skeleton, and
  embedded cards/panels render compact skeleton rows. The boot/session check keeps the
  branded full-screen loader, while `LoadingState` is now a skeleton block with a status
  label. Skeletons announce `role="status"` / `aria-busy` and keep the existing visible
  loading labels (`Loading alerts`, `Loading the alert`, `Loading the PC`, etc.). Toasts
  stack behind each other with Liquid Glass UI's page-lean, swipe dismissal, Show less and
  Clear all controls, announced through polite/assertive live regions, and a thin top
  progress bar appears while queries are in flight. Under `prefers-reduced-motion`,
  durations, delays and iterations all collapse so nothing waits invisible; the ambient
  backdrop is static decoration and Glisse/Liquid Glass also honour reduced transparency
  and reduced motion. Liquid Glass action buttons sweep the page on sign-in and policy
  save, popups and menus morph/grow/stretch from their trigger, tab lenses glide, policy
  range sliders roll their digits, slide-to-confirm gates ending a session, and the Audit
  dates use draggable reels. Glass menus, dialogs, tabs and the mobile tab bar remain real
  keyboard-operable controls, and table row menus stay on the portal-based Radix
  DropdownMenu so they are never clipped by horizontal table scrolling.
- **Shared design system** — semantic tokens for surfaces, borders, text and status
  colours; consistent cards, tables, filters, badges, inputs, dialogs, menus, pagination,
  tooltips, toasts and empty/loading/error states across every route.
- **Toolchain, Glisse and Liquid Glass UI** — React 19 + TypeScript built with Webpack 5
  and SWC on Node.js, styled with Tailwind CSS 4. **Glisse 1.0.2** supplies its complete
  glass control set: Button, Input/SearchField, Select, Combobox, Switch, Slider, Stepper,
  Checkbox, RadioGroup, SegmentedControl, Menu, ContextMenu, Modal/Dialog, Sheet,
  Progress, Spinner, Sidebar, TabBar, Toolbar, ScrollArea and Glass surfaces; KRIDA
  wrappers in `web/src/components/ui/` keep the console's call-site APIs and focus
  behaviour. **Liquid Glass UI** (MIT, vendored verbatim in
  `web/src/components/liquid-glass/` with `@ui-sdk/core` + `@ui-sdk/react` 0.1.0-beta.13)
  supplies every user-facing component and effect: `GlassCard`, `GlassBadge`, `GlassTabs`,
  `GlassButton`, `GlassActionButton` (sweep), `GlassInput`, `GlassSelect`,
  `GlassDropdownMenu`, `GlassDialog`, `GlassSlideToConfirm`, `GlassButtonGroup`,
  `GlassSearch`, `GlassPopover`, `GlassMenu`, `GlassAccordion`, `GlassDateReel`,
  `GlassToaster`, `GlassTabBar` and the Checkbox, RangeSlider (with `GlassCounter`) and
  Switch controls. `components.json` and the remaining `ui/*` primitives keep the
  shadcn/Radix layer for tables, tooltips, the shadcn Textarea fallback and portal-based
  row menus. Tests run on Jest 30 + Testing Library. `pnpm dev` starts a Node.js Webpack dev
  server on `http://127.0.0.1:3000` and proxies `/api` and `/healthz` to the KRIDA server;
  `pnpm build` emits the static `web/dist` bundle that the Rust server serves same-origin in
  production. There is no Vite or Vitest dependency.
- **Responsive by construction** — floating glass sidebar on desktop, a fixed floating
  primary tab bar (Overview / Alerts / Sessions / Fleet) plus a modal navigation drawer on
  small screens (focus moves inside, Tab stays inside, Escape or the close button dismisses
  it and returns focus to the menu button), stacking KPI grids and horizontally contained
  tables at a 390 px viewport.
- **Accessible** — labelled controls, visible focus rings, skip-to-content link, proper
  landmarks, semantic headings, reduced-motion support and WCAG AA contrast tokens.
  Controlled dialogs return focus to the control that opened them.

### Accessibility and UI audit evidence

| Check | Result | Method |
| --- | --- | --- |
| axe-core automated audit (WCAG 2.0/2.1 A/AA, WCAG 2.2 AA and best-practice rules) | **Passed** - 0 violations across 17 page states (plus 6 administration states in the post-1.0.0 administration scope); the D-090, D-091 and D-092 refreshes re-checked login, overview, alerts and settings in both themes with 0 violations; D-093 audited 25 glass-layer states with 0 violations; D-094 audited 26 glass-component states with 0 violations | axe-core 4.14.1 in headless Chrome; D-094 ran against the Node dev server with a local mock API fixture after entrance animations settled (8 desktop dark routes, 6 desktop light routes, 3 mobile light routes, login desktop dark/light and mobile light, rule dialog dark/light, End Session/Retire/Event Sheet/Audit Date Reel overlays) |
| Screens audited | **Passed** — login (dark/light/mobile), overview, alerts, alert detail, sessions, fleet, PC detail, inventory, register dialog, events, audit, settings, overview light, mobile overview, mobile navigation; post-1.0.0: administration, new operator / new token / token reveal / change password dialogs, administration mobile | 1440 × 900 desktop (PC detail 1440 × 1060) and 390 × 844 mobile @2x |
| Runtime console errors | **Passed** — 0 unexpected errors | CDP runtime/log capture; unauthenticated `/api/v1/auth/me` 401 probes on the login screen are expected, as are the deliberate duplicate-operator 409 and wrong-current-password 400 refusals in the administration harness |
| Theme and contrast tokens | **Passed** | Token contrast unit test + dark/light captures and toggle verification |
| Keyboard, landmarks and focus behaviour | **Passed** — 18 of 18 checks, plus 35 of 35 administration checks | Headless Chrome CDP keyboard run: skip link, theme toggle, account menu, dialog focus return, focus rings, reduced motion, modal drawer focus trap/Escape, login landmark; administration run: operator/token/password flows, dialog focus, mobile layout, CSP and runtime cleanliness |
| Assistive technology (NVDA/TalkBack) | **Not tested** | Screen-reader pass remains a documented open item |
| Firefox / WebKit | **Not tested** | Audit and captures ran in Chromium (Chrome) |

Static UI test suite: **17 files, 164 tests passed** (`pnpm test`, Jest 30). Production
build budgets measured by `pnpm bundle:check` after D-094: JavaScript **626.5 KiB** (budget
680 KiB), CSS **23.8 KiB** (budget 28 KiB), entry chunk **361.7 KiB** (budget 392 KiB).

### Post-1.0.0 changes

- Refreshed every dashboard screen and shared primitive without changing API contracts or
  server-side authorisation.
- Completed the **full glass component adoption** (D-094): every user-facing component and
  effect from Glisse 1.0.2 and Liquid Glass UI is now used in real flows — action-button
  sweep on login and policy save, glass input/select/dropdowns/dialog/slide-to-confirm,
  Overview button group, lazy topbar search palette with real PC results, Venue server and
  date-filter popovers, Alert detail menu, Settings accordion and range sliders with rolling
  counters, Audit date reels, Liquid Glass toaster with live regions/stack/swipe, and
  Administration tab bar — plus Glisse Checkbox, Combobox, SegmentedControl, RadioGroup,
  Sheet and Dialog. Fixed the mobile hero action stack and tab-bar canvas overflow, and kept
  the Venue server trigger's accessible name aligned with its visible text. Raised the
  bundle ceilings after measuring JS **626.5 KiB** / 680, CSS **23.8 KiB** / 28, entry
  **361.7 KiB** / 392; 17 files / 164 tests pass; axe-core 0 violations on 26 states.
- Added the **glass interface layer** (D-093): **Glisse 1.0.2** replaces the everyday
  controls (glass buttons, inputs, selects, switches, sliders, steppers, checkboxes,
  floating sidebar, tab bar, modal, progress/spinner, account menu and overview context
  menu) over a decorative ambient backdrop mapped to the KRIDA palette; **Liquid Glass UI**
  (MIT, vendored verbatim with `@ui-sdk/core` + `@ui-sdk/react`) adds WebGL2 `GlassCard` +
  `GlassBadge`, `GlassTabs` and `GlassButton` link buttons. Fixed dark-theme tab-label
  contrast, hidden the desktop menu button on the sidebar layout, moved the overview badge
  off the availability inset, made the mobile tab bar float and clear content, restored
  exact whole-second rule inputs with server-range validation beside the sliders, and kept
  table row menus on portal-based Radix DropdownMenu so they are not clipped. Raised the
  bundle ceilings after measuring JS **386.7 KiB** / 416, CSS **23.2 KiB** / 28, entry
  **228.1 KiB** / 244; 17 files / 167 tests pass; axe-core 0 violations on 25 states in
  dark/light desktop, login, rule dialog and mobile.
- Restyled the console to the "arcade after dark" identity (D-086), then the "signal
  room" identity (D-087), then replaced both with the "ledger desk" identity (D-088) after
  owner feedback: green-ink/porcelain surfaces, a muted petrol accent and status-only
  semantic colours in both themes; Schibsted Grotesk + Geist Mono bundled typography; the
  K tile mark in the shell, sign-in screen and favicon; a flat sidebar and top bar; a
  composed overview with status panel, availability bar and one divided metric strip; a
  two-column sign-in page; and no glow, gradient, orbit, signal-bar or tracked uppercase
  decoration (D-088). Autofill colours are brought back inside the palette; no animation or
  UI library was added, and the documented JS ceiling stays at 214 KiB from D-087 (measured
  209.1 KiB, entry 166.2 KiB / 180, CSS 9.3 KiB / 20).
- Added layout-matched **skeleton loading states** (D-092): a full overview skeleton
  (status board, six metric cells, venue-floor tiles and bottom panels), table skeletons
  for alerts, fleet, inventory, events, sessions and audit, a detail skeleton for alert and
  PC detail, skeleton blocks for `LoadingState` in settings/administration/health/session
  panels, and skeleton rows in the PC session card. Accessible `role="status"` and
  `aria-busy` announcements keep the existing loading labels; the shimmer collapses under
  `prefers-reduced-motion`. Verified with delayed-API Chromium captures in both themes and
  axe-core 0 violations.
- Migrated the frontend toolchain to **React + Node.js without Vite** (D-091): removed
  `vite`, `@vitejs/plugin-react`, `@tailwindcss/vite` and `vitest`; added Webpack 5 + SWC +
  PostCSS (Tailwind 4) and Jest 30 + Testing Library; added the Node.js Webpack dev server
  on `http://127.0.0.1:3000` (API proxy to `KRIDA_DEV_SERVER`) while production remains the
  static `web/dist` served same-origin by the Rust server. Adopted shadcn/ui (`radix-ui`,
  `cn`, `class-variance-authority`, `components.json`) and moved shared primitives onto
  shadcn Button, Badge, Card, Input, Label, Textarea, Dialog, DropdownMenu, Tooltip, Table,
  NativeSelect, Switch, Skeleton, Separator and Alert with KRIDA token customisation;
  React Router moved from 8.5.4 to 7.18.8 for the Jest CJS path with no app API changes.
  Added touch/focus/overflow guidelines polish (switch-based policy toggles, scroll padding,
  overscroll containment, text-balance headings). Measured ceilings raised to JS 256 KiB /
  entry 196 KiB (CSS 20 KiB unchanged); trimmed build measures JS **244.8 KiB**, CSS
  **14.1 KiB**, entry **186.2 KiB**; 17 files / 163 tests pass; axe-core 0 violations.
- Adopted the **"floor control"** identity (D-090): ink-navy dark and cool paper light
  themes with an electric sky-blue accent and amber/coral/emerald status colours; Archivo
  Variable width-axis display/scoreboard typography replacing Schibsted Grotesk (Geist Mono
  retained); the sign-in venue floor schematic; a control-rail shell with venue clock; the
  overview status board with segmented availability meter, venue-floor station grid and live
  active-session panel; restyled primitives, dialogs and menus; and reduced-motion collapse
  of animation delays. Measured after D-090: JS **211.6 KiB** / 214, CSS **11.9 KiB** / 20,
  entry **167.7 KiB** / 180; axe-core 0 violations on login, overview, alerts and settings in
  both themes.
- Added the opening/loading/interaction motion system (D-089): CSS-only page, header,
  panel, metric, list and table-row choreography; login reveal; shell/sidebar/top-bar and
  mobile-drawer entrances; active nav indicator; button press feedback; bar fills and live
  dot pings; open/close animations for dialogs, menus and tooltips; branded full-screen and
  inline loading states; query-driven top progress bar. Measured after D-089: JS 209.5 KiB,
  CSS 10.6 KiB, entry 166.4 KiB, all within the unchanged D-087 ceilings. Reduced-motion
  collapses all durations to 0.01ms.
- Fixed accessibility findings surfaced by the browser audit: the login screen now
  exposes a single `main` landmark, the account menu's accessible name matches its
  visible text, controlled dialogs return focus to their opener, the mobile navigation
  drawer is a labelled modal with a Tab trap, and small font subsets are emitted as
  same-origin files instead of CSP-blocked `data:` URLs.
- Added the responsive mobile navigation drawer and consistent table wrappers across
  Alerts, Fleet, Inventory, Events, Audit and Sessions.
- Added `docs/screenshots/` (23 optimised WebP screenshots, about 1.2 MiB total) and
  refreshed this README with a complete screen gallery.
- Dashboard text assets now negotiate gzip (`Content-Encoding: gzip`, with
  `Vary: Accept-Encoding`) when the browser offers it; API responses, fonts, images and
  assets under 256 bytes remain unencoded.
- Added unit tests for dialog focus restoration and the mobile navigation drawer; the
  suite grew to 14 files and 124 tests in the refresh scope.
- Added dashboard **Administration** (`/administration`): permission-split operator accounts
  (`manage_users`) and enrolment tokens (`manage_devices`), with create, deactivate, one-time
  token reveal and audit entries. Added self-service **Change password** in the account menu
  (`POST /api/v1/auth/password`), requiring the current password and revoking every other
  session while keeping the caller's. The server remains the authorisation boundary.
- Made Zod run `jitless` so schema parsing never probes `new Function` under the strict
  `script-src 'self'` CSP, and made the horizontal table scroll wrapper keyboard focusable.
- Alert rules now have separate severities for outside and during a customer session
  (D-077): the settings table shows both columns and the rule dialog edits both, while the
  server chooses from the PC's live session and records it on the alert.
- Inventory now has bulk CSV entry: an **Import CSV** dialog (strict UTF-8, all-or-nothing
  batch of up to 1 000 rows, optional PC assignment by name, template download) and a
  formula-guarded **Export CSV** of the current filter capped at 20 000 rows with a
  `# TRUNCATED` marker (D-081). Both are server-authorised: import/template need
  `manage_devices`, export needs `export_data` plus `view_fleet`.
- Agent event batches are persisted in one set-based database transaction (D-082): device
  state, events and liveness commit or roll back together, and replay remains idempotent.
  The per-event write round trips were removed (debug in-process 200-event batches measured
  0.25–2.23 ms/event, down from 13.24–15.56 ms/event before the change).
- The agent link now records a bounded per-batch latency histogram and each load run reports
  the merged distribution (D-083). On the release TLS loopback path (10 / 50 / 100 simulated
  PCs for 30 s) p50 was 19.2 / 13.3 / 14.3 ms and p95 was 48.6 / 39.9 / 63.5 ms with zero
  failures, duplicates or dropped events; a 60 s 100-agent confirmation measured p50 11.5 ms
  and p95 32.3 ms. Real-LAN transport remains untested.
- The release agent's idle CPU budget was verified over a full hour (D-084): a release console
  agent with 4 devices and no server measured 0.471 % of one core over 3 600.3 s (719 5-second
  samples, 16.906 CPU-seconds), below the 0.5 % budget; peak working set was 17.43 MiB and peak
  private bytes 8.74 MiB. The 250 ms tick was not changed; installed-service, networked-idle and
  real-LAN idle measurements remain untested.
- A two-hour (7 200 s) mixed soak with a concurrent idle console agent delivered 108 146 events
  exactly once with zero failures, duplicates or dropped events (D-085). On loopback TLS with 30
  simulated agents, accepted-batch p95 was 42.5 ms, server peak working set was 28.70 MiB (4.2 % of
  one core), and the idle agent measured 0.485 % of one core from 34.891 CPU-seconds and a 23.76 MiB
  peak working set. Post-warm-up server working set drifted slowly upward (+0.58 MiB between halves,
  10-minute block means 27.40 → 28.33 MiB); month-long stability, real-LAN transport and dashboard
  under load remain untested.
- The refresh itself added no product capability, hidden monitoring or client-side
  authorisation; the separate administration scope is the only new capability and is fully
  server-authoritative. Static suite is now 17 files and 163 tests.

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
| **KRIDA Dashboard** | React 19 + TypeScript | Fleet overview, live monitoring, alerts, sessions, inventory, event history, audit and settings |

See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) for the full design and
[`docs/DECISIONS.md`](docs/DECISIONS.md) for the reasoning behind each architectural
choice.

---

## Repository layout

```text
KRIDA/
├── Cargo.toml              Rust workspace manifest
├── crates/
│   ├── krida-core/         Domain model, protocol contracts, shared errors (no I/O)
│   ├── krida-agent/        Device detection engine, service host, authenticated transport
│   └── krida-server/       Central Axum server, bootstrap binary and service host
├── web/                    React dashboard (React 19, TypeScript, Glisse, Liquid Glass UI, shadcn/ui, Tailwind CSS 4, Webpack 5, Jest)
├── docs/                   Architecture, security, operations, testing and screenshots
├── deploy/                 Windows agent packaging assets and local Docker Compose
└── scripts/                Developer, packaging, release, smoke and acceptance automation
```

There is no separate `krida-cli` crate: the server CLI, `krida-bootstrap.exe`, the HTTP
API and the dashboard cover provisioning and administration.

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
owned peripherals against what PCs actually report, import stock from CSV in one all-or-nothing batch and
export the filtered register, read CPU, memory and disk history
with honest gaps; export filtered history CSV; and run customer sessions with equipment checks
and an opt-in disconnection policy that warns and then escalates when a rented machine
stops reporting. Each stage was verified with functional, security, recovery,
performance and regression tests; the authoritative record is
[`docs/PROJECT_STATUS.md`](docs/PROJECT_STATUS.md).

To run the dashboard locally: `cd web`, `cmd /c "pnpm install"`,
`cmd /c "pnpm build"`, then start the server — it serves the build from the same origin
as the API. For UI work, `cmd /c "pnpm dev"` starts the Node.js Webpack dev server at
`http://127.0.0.1:3000` (with hot reload and `/api` proxying to `KRIDA_DEV_SERVER`,
default `https://127.0.0.1:8080`). [`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md) has the full sequence; the
[`Installation`](docs/INSTALLATION.md) and [`Demo Environment`](docs/DEMO_ENVIRONMENT.md)
guides cover release bundles, portable evaluation and API-only demo seeding.

---

## Documentation

| Document | Purpose |
| --- | --- |
| [Project Roadmap](docs/PROJECT_ROADMAP.md) | Stages, acceptance criteria and commit strategy |
| [Architecture](docs/ARCHITECTURE.md) | System design, data model, protocol and deployment topology |
| [Security](docs/SECURITY.md) | Threat model, controls, credential lifecycle, disclosure policy |
| [Development](docs/DEVELOPMENT.md) | Toolchain, build, test and Git workflow |
| [Installation](docs/INSTALLATION.md) | Install, release verification, agent enrolment and portable evaluation |
| [Administration](docs/ADMINISTRATION.md) | Roles, accounts, enrolment tokens, operations, retention, backup/PKI custody |
| [Troubleshooting](docs/TROUBLESHOOTING.md) | Symptom-driven diagnosis from server/TLS to agent, alerts, dashboard and backups |
| [Deployment](docs/DEPLOYMENT.md) | Installer, server service, ports/firewall, PKI, LAN naming, backup/restore/upgrade |
| [Versioning and Releases](docs/VERSIONING.md) | Semantic versioning, compatibility, upgrade/rollback and release process |
| [Releases](docs/RELEASES.md) | Released artefacts, checksums and release notes index |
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
