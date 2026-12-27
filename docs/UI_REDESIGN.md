# KRIDA Dashboard — "Night Broadcast" in Black & Blue with Liquid Glass

This document is the design-system and delivery record for the KRIDA venue-console
frontend: **Night Broadcast** (D-095), its **Liquid Glass UI v4** integration (D-096),
the owner-directed **black/blue + white/blue, ASCII Field, Geist and universal
Liquid Glass** pass (D-097) and the **Aceternity-style collapsible sidebar** (D-098). It covers the visual direction, complete token set,
typography, component rules, every route and overlay, responsive behaviour,
accessibility and the verification actually run.

The application lives in `web/` on React 19, TypeScript, Tailwind CSS 4, Webpack 5 and
Jest 30. API endpoints, mutations, URL query-state, Zod contracts, server-side
permissions and test-facing labels are unchanged.

---

## 1. Direction

**Night Broadcast** — a stadium scoreboard crossed with a broadcast control desk, lit in
black and electric blue (dark) and white and electric blue (light), with Liquid Glass v4
material on every interactive control.

- **Dark theme: black and blue.** Obsidian grounds (`#03060d`) and midnight-blue
  surfaces carry the console. One luminous electric blue (`#60a5fa`) marks the active
  channel, the primary action, the live floor strip, focus and the broadcast marquee.
- **Light theme: white and blue.** A pure white ground and white panels with deep blue
  (`#1d5fd1`) actions, text accents and highlights. Every colour token is restated for
  light mode and enforced for WCAG AA by `web/src/styles/contrast.test.ts`.
- **Status colours are reserved for state, never decoration:** critical red, warning
  amber, info sky, success mint. Text labels and square markers always accompany colour.
- **Typography is Geist.** Geist Variable (100–900) carries display headings, scoreboard
  numerals, dialogs, body copy and controls; Geist Mono carries indices, timestamps,
  identifiers, telemetry labels and keyboard hints. Both are self-hosted via
  `@fontsource` and served from the app origin.
- **ASCII Field backdrop.** The sign-in stage (desktop) and full-screen boot loader use
  the vendored Opensource UI `AsciiFieldBackground`: a 2D-canvas drifting ASCII height
  field with sculpted folds, a spring-driven electric-blue cursor wake, quiet-centre
  option and automatic dark/light response to `data-theme`. It replaces the old CSS grid
  pattern. Source: `https://opensourceui.in/components/ascii-field-background`
  (Bidyut Kundu), attributed in `web/src/components/background/AsciiFieldBackground.tsx`;
  it depends on `motion/react`.
- **Liquid Glass on every control.** Buttons and link buttons are glass pills; selects
  (filters, forms, dialogs) are `GlassSelect`; action menus and row overflow menus are
  `GlassDropdownMenu` / `GlassMenu`; popovers are `GlassPopover`; toggles are the liquid
  `Switch`; toasts are `GlassToaster`; page segmented tabs are `GlassTabs`; the mobile dock
  is a floating horizontal glass tab bar whose selection travels as a liquid lens
  (`GlassLens`). GlassPopup physics run at Liquid Glass's quick tempo (250 ms open, 200 ms
  close) set once for the page.
- **Collapsible Aceternity-style sidebar (D-098).** The desktop rail follows
  `ui.aceternity.com/components/sidebar`: a clean, border-to-border sidebar that rests as
  a 72 px icon rail and expands smoothly to 256 px on hover or keyboard focus, with labels
  sliding in, a 1 px label nudge on row hover, and active selection still travelling as a
  Liquid Glass lens (`GlassLens`, clear surface) between entries. No boxed inner track, no
  horizontal scrollbar (`overflow-x: hidden` on the rail scroller); group headings collapse
  to hairline dividers and the venue-server module becomes a round glass status button.
  No-hover/touch devices keep the labelled sidebar open.
- **No WebGL, no lost function.** Every glass host keeps a frosted pill fallback in its
  CSS, drawn before WebGL is ready and permanently when WebGL2 is unavailable; popups
  and menus fall back to a plain frosted surface.

Glisse remains removed. Liquid Glass UI v4 is vendored under
`web/src/components/liquid-glass/` from the official `liquid-glass.json` registry, with
`@ui-sdk/core` and `@ui-sdk/react` `0.1.0-beta.13`; Radix primitives, Lucide icons,
React Query and React Router remain.

---

## 2. Tokens

Tokens are declared once in `web/src/styles/index.css` and exposed to Tailwind through
`@theme inline`. `web/src/styles/contrast.test.ts` reads the same hex values and enforces
WCAG AA in both themes.

### Colour

| Semantic role | Dark (black & blue) | Light (white & blue) | Use |
| --- | --- | --- | --- |
| `--krida-bg` | `#03060d` | `#ffffff` | Page ground |
| `--krida-surface` | `#0a101c` | `#ffffff` | Panels, inputs, rail |
| `--krida-surface-2` | `#111b2e` | `#eef4fd` | Hover, table heads, tracks |
| `--krida-border` | `#1e2d47` | `#d4e0f0` | Hairline rules |
| `--krida-border-strong` | `#33507a` | `#8ba3c4` | Strong rules, secondary controls |
| `--krida-text` | `#f4f7ff` | `#050c18` | Primary copy |
| `--krida-muted` | `#9db0cc` | `#475a75` | Secondary copy, metadata |
| `--krida-accent` | `#60a5fa` | `#1d5fd1` | Primary action, links, active channel, focus |
| `--krida-accent-strong` | `#8ac2ff` | `#1649a6` | Hover |
| `--krida-accent-text` | `#03101f` | `#ffffff` | Text on accent |
| `--krida-accent-soft` | `#10243f` | `#dde9ff` | Accent tags and quiet accent fills |
| `--krida-highlight` | `#60a5fa` | `#1d5fd1` | Flat colour blocks, marquee, rails |
| `--krida-on-highlight` | `#03101f` | `#ffffff` | Text on highlight blocks |
| `--krida-critical` | `#ff7373` | `#b3261e` | Critical alerts, destructive text |
| `--krida-critical-soft` | `#3b181a` | `#f8dfdc` | Critical surface |
| `--krida-warning` | `#ffc24d` | `#805000` | Warning, needs review |
| `--krida-warning-soft` | `#3a2a0d` | `#f7ebc8` | Warning surface |
| `--krida-info` | `#86bcff` | `#1856a3` | Informational state |
| `--krida-info-soft` | `#142a46` | `#deebfa` | Info surface |
| `--krida-success` | `#45e0b2` | `#0c6b52` | Online, verified, resolved, healthy |
| `--krida-success-soft` | `#0e2f28` | `#d9f0e6` | Success surface |
| `--krida-focus` | `#8ac2ff` | `#1d5fd1` | Focus rings |

### Typography

All fonts are bundled through `@fontsource` and served from the app origin.

| Role | Family | Usage |
| --- | --- | --- |
| Display | Geist Variable 800, uppercase, tight tracking | Page titles, board status, station names, dialog titles, metric numerals |
| Body | Geist Variable 100–900 | Body copy, controls, tables, forms |
| Mono | Geist Mono Variable 100–900 | Indices, timestamps, identifiers, tags, telemetry labels, keyboard hints |

Scale: 10 / 11 / 12 / 13 / 14 / 15 / 16 / 21 / 25 / 32 / 42–60 / 84+ px (fluid display
where the board needs it). Body copy is 15–16 px with 1.5–1.6 leading; display lines
are tight (`0.86–0.95`). Accent text is uppercase mono at 10–11 px with 0.08–0.16em
tracking.

### Space, radius, elevation

- Spacing rhythm follows 4/8 px (`4, 8, 12, 16, 20, 24, 32, 48`), with 20–32 px panel padding.
- Structural panels keep 8–12 px radii; buttons, inputs, selects, menu triggers, tags
  and lens pills are fully rounded. Textareas use 18 px corners.
- Elevation: structural panels use `1px` rules plus a faint top highlight. Buttons,
  inputs and popovers carry frosted CSS fallbacks with inset highlights; once WebGL is
  ready the Liquid Glass engine draws refraction, rim light, hover swell, press glow and
  hold-and-pull over the page behind them.
- Icons: Lucide, 2 px stroke, 14–20 px functional sizes. No emoji, no mixed families.

### Motion

| Token | Value | Use |
| --- | --- | --- |
| Fast | 120–150 ms | Hover, press, focus, theme crossfade |
| Base | 180–260 ms | Dialog, drawer, data-list entrance |
| Glass quick tempo | 250 ms open / 200 ms close | Selects, dropdowns, menus, popovers (`setGlassTempo('quick')`) |
| Slow | 300–460 ms | Page enter, board reveal, list stagger |
| Easing | `cubic-bezier(0.2, 0.8, 0.2, 1)` | CSS entrances and state changes |

Motion only explains state: rows rise with 30–35 ms stagger, bars grow on `scaleX`, the
board marquee and sign-in ticker drift slowly, live dots ping, dialogs rise 12 px, right
drawers slide in, theme changes crossfade with an accent wash anchored at the toggle,
menus/selects/popovers morph or stretch out of their control, and the sidebar/mobile
dock lens glides between sections. `prefers-reduced-motion: reduce` collapses every
duration/delay to 0.01 ms and stops tickers and marquees.

---

## 3. Components

| Group | Components | Rules |
| --- | --- | --- |
| Actions | `Button`, `LinkButton`, `GlassButton`, `GlassButtonGroup`, `GlassActionButton`, `GlassSlideToConfirm` | **Every** `Button`/`LinkButton` renders a Liquid Glass pill via `GlassLayer` (primary = tinted blue, secondary/outline = clear glass, ghost = light glass, danger = tinted red, link = plain text). Labels morph via `GlassSwap`; loading spinner replaces the icon gap; sizes map to 32/40/48 px heights and icon circles. `GlassActionButton` powers the login sweep and policy save; `GlassSlideToConfirm` ends sessions after the desk check. |
| Status | `Badge`, `Stat`, `GlassBadge` | Square uppercase mono tags; dot is a 6 px square; never colour-only. |
| Surfaces | `Card` (`panel.tsx`), `GlassCard` | Ruled panel with section index and quiet description. The Overview status board and login access panel are `GlassCard`s. |
| Forms | `Input`, `Textarea`, `Select` (GlassSelect), `Switch` (glass Switch), `GlassInput`, `GlassSelect`, `GlassCheckbox`, `RangeSlider`, `Field`, `Label` | Inputs are rounded frosted pills; textareas 18 px; persistent labels, helper text, error wired with `aria-describedby`, invalid border. **All selects** — list filters, dialog pickers, assignment/role/category/PC pickers and booked length — use `GlassSelect` with compact `sm`/`md` pill triggers sized like the Audit date filters and a portalled glass list (`pointer-events-auto` so they work over modal dialogs). All switches use the Liquid Glass `Switch`. |
| Overlays | `Dialog` (`app-dialog.tsx`), `GlassDialog`, `Drawer`, `GlassMenu`, `GlassPopover` | Focus trap, Escape, opener capture and focus restore, labelled title/description, scrollable body, ruled footer. Alert action dialogs use `GlassDialog`; Venue server and Audit date filters use `GlassPopover` + `GlassDateReel`. |
| Menus | `GlassDropdownMenu`, `GlassMenu` | **All** action menus — Overview Jump-to, Inventory Data and row actions, Sessions row actions, account menu and Alert detail overflow — open as Liquid Glass surfaces (stretch-on-neck or grow-from-button) with portalled glass list, destructive item treatment, arrow-key/typeahead navigation and `pointer-events-auto`. The legacy Radix dropdown wrapper is retired from screens and re-exported over Glass. |
| Navigation | `Tabs` (GlassTabs), AppShell rail, mobile dock, `GlassTabBar` | The desktop sidebar is a collapsible Aceternity-style rail (72 px icon rail resting, 256 px expanded on hover/focus, 280 ms ease) with a travelling `GlassLens` selection and no inner glass track or horizontal scroll; the mobile dock is a floating liquid glass tab bar with the same lens; Alerts state tabs and Settings sections use `GlassTabs`; Administration sections use `GlassTabBar`. |
| Data | `Table`, `data-table`, `Pagination`, `Toolbar` (`FilterBar`, `SearchInput`, `Select`, `DateInput`), `DateReelFilter` | Contained horizontal scrolling with a focusable scroll region, sortable headers with `aria-sort`, explicit page controls; pagination buttons are glass pills; list filters sit in a ruled bar with glass pills matching Audit. |
| Feedback | `Toaster` (`GlassToaster`), `states.tsx`, `loading-skeletons.tsx`, `Spinner`, `Skeleton` | Liquid Glass toasts with page-lean/ripple gather, stack paging, swipe dismissal, Show less / Clear all, polite/assertive live regions; the full-screen loader uses the ASCII Field backdrop; skeletons and empty/error/permission states. |
| Search | `GlobalSearch` | Ctrl/⌘ + K palette over permitted pages and server-searched PCs, arrow/Enter/Escape handling, active-descendant listbox; topbar uses `GlassSearch`. |

### Liquid Glass UI v4 and ASCII Field adoption (D-096, D-097)

The official registry (42 files) is vendored in `web/src/components/liquid-glass/`; every
requested control is used in a live workflow, not just re-exported:

| Component | KRIDA usage |
| --- | --- |
| `GlassLayer` + `GlassSwap` (inside `Button`/`LinkButton`) | Every primary, secondary, ghost, danger and icon button across the shell, pages, tables, pagination, dialogs and empty states. |
| `GlassButton` / `GlassActionButton` + sweep | Sessions Start session, Inventory Register, Administration New operator / Create token, Login Sign in (sweep transition after auth), Settings Save policy confirmation. |
| `GlassButtonGroup` | Overview header Open alert queue / Sessions board actions. |
| `GlassTabs` | Settings Disconnection policy / Alert rules and Alerts state filter. |
| `GlassTabBar` | Administration Operators / Enrolment tokens sections. |
| `GlassLens` | Desktop sidebar rail (vertical clear lens over the sidebar, `[data-glass-option]` router links, collapsed and expanded), floating mobile dock (horizontal), plus the internal lenses of `GlassTabs` and `GlassTabBar`. |
| `GlassBadge` | AppShell live-channel indicator, single-label mode so all letters read at 390 px. |
| `GlassCard` | Overview venue-status board and Login access panel. |
| `RangeSlider` | Settings Warn after / Grace minutes policy sliders. |
| `Switch` | Settings policy enable toggle and RuleDialog enabled toggle. |
| `GlassCheckbox` | Inventory Needs attention, Settings Enabled only, EndSession desk-check confirmation. |
| `GlassSelect` | Every filter and form select: Alerts severity/kind/PC, Inventory category/state, Events kind/PC, Sessions state, Fleet status, Health range, Create operator role, Asset category and PC, Assign/Start/Extend/End session pickers and booked length. |
| `GlassDropdownMenu` | Account menu, Overview Jump-to, Inventory Data and per-row actions, Sessions per-row actions. |
| `GlassPopover` + `GlassDateReel` | Rail VenueServerCard health popover and Audit from/to date filter popovers. |
| `GlassMenu` | AlertDetail overflow actions. |
| `GlassDialog` | AlertDetail Acknowledge and Resolve reason dialogs. |
| `GlassSearch` | Desktop topbar quick search over permitted pages and live PCs; the mobile trigger and Ctrl/Cmd+K palette remain the compact search surface. |
| `GlassInput` | Login email field. |
| `GlassAccordion` | Settings reference cards. |
| `GlassToaster` | Application toast host behind the existing `toast.success/error/info/warning` API. |
| `AsciiFieldBackground` (Opensource UI) | Desktop login stage and full-screen boot loader, in `dark`/`light` sync with the theme. |

Integration adaptations are intentional and documented in code:

- Liquid Glass's hoisted style block uses its own `glass-host` cascade layer so React's
  head hoisting cannot push it ahead of Tailwind's `base`; unlayered `[data-glass-host]`
  focus is recoloured to KRIDA's theme-aware focus token.
- Popup contents carry `pointer-events-auto` (class and inline style) because Radix Dialog
  sets `pointer-events: none` on `<body>` while a modal is open; without it portalled
  Liquid Glass selects and menus opened inside dialogs could not be clicked.
- `GlassLens` also accepts `[data-glass-option]` elements so the sidebar's router links can
  be lens options without changing their link semantics.
- `setGlassTempo("quick")` is applied once in `web/src/main.tsx` for snappy menus.
- The QA harness launches headless Chrome with `--disable-webgl2`, exercising the kit's
  documented deterministic no-WebGL2 fallback instead of the software-GL context that can
  stall hard navigations under automation; the WebGL2 path was spot-checked separately.
- Opensource UI's ASCII Field is vendored with attribution (`AsciiFieldBackground.tsx`);
  its site terms describe free use for personal and non-commercial projects with
  attribution, so commercial deployment should confirm an appropriate licence.

Field-level states covered across these primitives: default, hover, focus-visible, active,
invalid, disabled, loading, empty, error with retry, permission denied, success toast and
destructive confirmation.

---

## 4. Shell and routes

| Route | Screen | Delivered |
| --- | --- | --- |
| `/login` | Front door | Split sign-in stage with the ASCII Field backdrop (no grid), oversized Geist editorial headline, product pipeline, ticker, numbered steps and a glass access panel (`GlassCard`, `GlassInput`, pill `Input`, `GlassActionButton` with sweep). Email + password, show/hide, inline errors, rate-limit message, loading, safe post-login redirect. |
| shell | App frame | Aceternity-style collapsible sidebar: a clean full-height rail that rests at 72 px (logo mark, centred icons, dividers, round venue-server button) and expands to 256 px on pointer hover or keyboard focus with labels and the venue-server card sliding in; active selection uses a travelling `GlassLens` and blue glass pill, with `overflow-x: hidden` so the rail never shows a horizontal scrollbar. Top utility band with breadcrumb trail, `GlassSearch` quick search, venue clock, `GlassBadge` live channel, glass theme toggle and `GlassDropdownMenu` account menu; `GlassPopover` venue-server card; floating liquid glass mobile dock + modal drawer; skip link; query progress rail. |
| `/` | Overview | "Broadcast board" signature: `GlassCard` status board with blue status marquee, colour rail, giant status word, critical/review/quiet counts, availability percentage and segmented meter; six-cell telemetry strip, venue floor grouped by location with station state, open count and glass quick actions, `GlassDropdownMenu` Jump-to and open alerts / active sessions queues. |
| `/alerts` | Alerts | `GlassTabs` state control, `GlassSelect` severity/kind/PC filters, URL state, clear filters, contained table, state/severity tags, pagination, live refetch. |
| `/alerts/:id` | Alert detail | What happened, transition timeline, PC/device/event context, raw evidence JSON or empty state, `GlassMenu` overflow actions and `GlassDialog` Acknowledge/Resolve dialogs requiring a 3–500 char reason, back link. |
| `/sessions` | Sessions | Active/ended/all filter (`GlassSelect`), search, desk totals, `GlassButton` start-session dialog (`GlassSelect` PC/booked length incl. open-ended), glass row menu for details/extend/end, session detail with equipment check and related alerts, end flow requires the `GlassCheckbox` desk/equipment confirmation before `GlassSlideToConfirm` can end. |
| `/pcs` | Fleet | Sortable/filterable/paginated table with `GlassSelect` status filter, status, device count, open alerts, last seen and agent version. |
| `/pcs/:id` | PC detail | Vitals, active session card, CPU/memory/disk health charts with range selector and visible outage gaps, connected peripherals table with register-from-device action, registered assets and recent events. |
| `/inventory` | Inventory | Register table with search, `GlassSelect` category/state filters, needs-attention checkbox, PC filter, sorting and pagination; register/edit/assign/reassign/unassign/retire/restore dialogs with glass selects; CSV import dialog with validation errors and template download; filtered export; glass row action menu. |
| `/events` | Events | Raw event table with search, `GlassSelect` kind/PC filters, keyset paging, inspection drawer with full payload and metadata, filtered export. |
| `/audit` | Audit | Append-only trail with search, `GlassPopover` + `GlassDateReel` from/to date filters, pagination, export and retention note; permission-gated view. |
| `/settings` | Settings | `GlassTabs` policy section (`Switch`, warn/grace minute `RangeSlider`s, derived escalation, `GlassActionButton` confirmation before save, last-change context), `GlassCheckbox` enabled-only filter, `GlassAccordion` reference cards, and alert-rule table with edit dialog (both severity contexts, verification/cooldown seconds, `Switch` enabled). |
| `/administration` | Administration | `GlassTabBar` Operators and enrolment-token sections, permission-aware visibility, `GlassButton` create operator, deactivate confirmation, create token with expiry and one-time reveal, pending/used/expired states. |
| `*` | 404 | Full-height "signal lost" board with oversized 404, clear explanation and routes back to the working channels. |

Shared overlays: command palette, mobile navigation drawer, event report drawer, dialog
surfaces (alert actions, start/extend/end session, session detail, register asset, assign,
retire, import CSV, save policy, rule edit, new operator, token reveal, deactivate operator,
change password), glass dropdown menus, venue-server popover, tooltips, glass toast stack,
skeletons, empty/error/permission states and the ASCII-backed boot loader.

### Responsive contract

- Breakpoints: 390 px phone, 640/768 px tablet, 1024 px rail breakpoint, 1440 px desktop.
- No horizontal page overflow at 390 px; dense tables scroll inside their own focusable
  region. Cards and headers wrap action rows rather than pushing the page wider.
- The floating mobile dock sits 12 px above the bottom/safe-area inset with matching main
  padding; overlays are viewport-bound with internal scrolling.
- Touch targets on primary/mobile controls are 36–44 px; dialogs and drawers remain usable
  on a phone and restore focus to the opener.

---

## 5. Verification evidence

Run with `web/scripts/ui-qa.mjs` against the production build and the local contract fixture
`web/scripts/ui-fixture.mjs`. Full raw output is in `docs/ui-audit-report.json`; final captures
are in `docs/screenshots/` (72 WebP images).

| Check | Result | Method |
| --- | --- | --- |
| axe-core (WCAG 2.0/2.1/2.2 A/AA + best-practice) | **0 violations** across **52 route states** (13 screens × dark/light × 1440×900/390×844) and **28 overlay states** | axe-core 4.14.1 in headless Chrome, fixture data, after entrance animations settle |
| Page overflow at 390 px | **0 failures** across all mobile route states | `documentElement.scrollWidth − innerWidth` in real Chrome |
| Console and page errors | **0 unexpected errors** across route matrix and flows | Console/pageerror listeners; only the expected pre-login `/auth/me` 401 probes are filtered |
| Browser flows | **28 / 28 passed** | Sidebar rests as the 72 px icon rail, reports 0 px horizontal overflow, expands on hover to 256 px and navigates; command palette and desktop `GlassSearch` → real PC; Overview floor quick action → filtered alert queue; acknowledge + resolve alerts via glass dialogs/menu; start/inspect/extend/verify/end session with glass selects, checkbox and slide-to-confirm; register/edit/reassign/unassign/retire/restore asset + CSV import; events drawer + audit date reel filter; events/audit/inventory CSV export + import template download; save policy confirmation + rule edit; operator create + token create/reveal + operator deactivate (role via GlassSelect); theme toggle + change password + sign out; mobile drawer navigation, palette search, session start/end, theme toggle |
| `pnpm typecheck` | **Passed** | `tsc -b --pretty false` |
| `pnpm lint` | **Passed** | ESLint 9 type-aware config; no disabled rules |
| `pnpm test` | **Passed — 17 suites, 164 tests** | Jest 30 + Testing Library + jsdom |
| `pnpm build` | **Passed** | Webpack 5 production + SWC + Tailwind 4 |
| `pnpm bundle:check` | **Passed** | JS 563.2 KiB / 640, CSS 25.6 KiB / 28, entry 379.5 KiB / 410 gzip (D-097 adds `motion` for ASCII Field; D-098 uses CSS width transition for the sidebar so the entry stays inside budget; budgets unchanged from D-096) |
| Sidebar layout / scroll | **Passed** | Browser flow measures rest width 72 px, expanded width 256 px, `scrollWidth - clientWidth = 0` on the sidebar scroller in both themes; hover/focus expansion and mouse-leave collapse verified; mobile drawer shows the expanded rail without horizontal overflow |
| WebGL2 path (manual spot check) | **Passed with caveat** | Separate headless Chromium run with software WebGL2 enabled confirmed the sidebar lens travels, selects and menus open with glass lists, and the account menu renders; software SwiftShader is slow (seconds per animation) and logs GPU stall warnings, so the QA matrix uses the documented deterministic no-WebGL2 fallback. Real-GPU animation smoothness was **not tested** in this environment. |
| ASCII Field backdrop | **Passed** | Rendered on `/login` desktop (dark/light) and boot loader; theme-reactive via `data-theme`; pointer wake uses `motion/react` springs; reduced-motion path stops drift. |
| Lighthouse / Firefox / Safari | **Not tested** | Chromium-only browser audit |
| NVDA / TalkBack screen-reader pass | **Not tested** | Automated accessibility rules and keyboard/focus behaviour were verified; manual screen-reader pass remains open |

The QA run uses the production CSP (`script-src 'self'`); axe is evaluated through CDP rather
than an inline script tag, so no CSP relaxation is required.

### Fixture boundary

`scripts/ui-fixture.mjs` is an in-memory HTTP + minimal WebSocket implementation of the
dashboard contract with deterministic demo data. It is a QA dependency, never bundled in the
app. The Rust server, PostgreSQL and real gaming PCs were not exercised by this frontend
change; the production server remains the authority for authentication, authorisation and
every mutation.
