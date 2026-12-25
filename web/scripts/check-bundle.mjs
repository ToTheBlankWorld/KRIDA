#!/usr/bin/env node
/**
 * Production bundle budget.
 *
 * The dashboard is served from a venue server over a LAN, but it is also
 * reloaded on a five-year-old office laptop. The budget is a ceiling on the
 * compressed bytes a cold load must download, not a target: a change that makes
 * the dashboard nicer and the budget smaller needs a decision, and this script
 * is where that decision is made instead of after a complaint.
 *
 * Sizes are gzip, because that is what the server sends.
 */
import { gzipSync } from "node:zlib";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { extname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const DIST = fileURLToPath(new URL("../dist/", import.meta.url));
const KIB = 1024;

// Ceilings in KiB of gzipped bytes. They carry headroom over the measured build
// rather than sitting on top of it, so a small change does not fail the gate but
// a new dependency does. Stage 10 added five screens and dialogs; the total
// ceiling moved 200 -> 210 for that growth rather than leaving a gate that the
// next feature would trip on its first commit (D-051). The post-1.0.0 "signal
// room" refresh added animated metric counters, the branded full-screen loader
// and the toast lifetime rail; the total ceiling moved 210 -> 214 for that
// presentation-only growth (D-087), while entry and CSS stay well inside their
// ceilings. The D-088 "ledger desk" restyle removed decorative CSS and the Geist
// sans package, so both budgets sit further below their ceilings without a change.
// The D-089 motion system is CSS-only (+1.3 KiB gzip CSS) and stays inside the same
// ceilings. The D-090 "floor control" identity keeps the same ceilings: Archivo Variable's
// width-axis CSS adds ~1.4 KiB gzip CSS and the sign-in floor map, venue clock and overview
// station grid add ~2.1 KiB gzip JS (measured JS 211.6, CSS 11.9, entry 167.7).
// D-091 replaces Vite/Vitest with a Node.js Webpack + Jest toolchain and adopts
// shadcn/ui primitives. Webpack's CommonJS runtime and the shadcn/Radix dependencies
// move the measured tree to JS 244.8 KiB / entry 186.2 KiB / CSS 14.1 KiB, so the
// reviewed ceilings move 214 -> 256 KiB JS and 180 -> 196 KiB entry; CSS stays 20 KiB.
// D-093 adopts Glisse as the control system and Liquid Glass UI for WebGL glass
// surfaces and link buttons. Glisse (buttons, fields, sidebar, tab bar, menus,
// modal) is in the entry; the Liquid Glass engine is an async chunk loaded only
// on screens that use it. Radix DropdownMenu stays for table row menus because
// it portals out of the horizontal scroller. Measured JS 386.7 KiB / entry
// 228.1 KiB / CSS 23.2 KiB, so the ceilings move 256 -> 416 JS, 196 -> 244 entry,
// 20 -> 28 CSS.
// D-094 completes the adoption: every user-facing control from both libraries
// is wired into the dashboard (GlassActionButton/Input/Select/DropdownMenu/
// Dialog/SlideToConfirm/Search/Popover/Menu/Accordion/DateReel/Toaster/
// ButtonGroup/TabBar and Glisse Checkbox/Combobox/SegmentedControl/RadioGroup/
// Sheet/Dialog). Both libraries ship vendored component source and the WebGL
// engine, so the measured tree is JS 626.5 KiB / entry 361.7 KiB / CSS 23.8 KiB.
// The ceilings move 416 -> 680 JS, 244 -> 392 entry; CSS stays 28 KiB. Headroom
// is ~8% for small follow-ups; another library-size jump needs its own decision.
const BUDGET = {
  js: 680,
  css: 28,
  entry: 392,
};

if (!existsSync(DIST)) {
  console.error("dist/ is missing. Run `pnpm build` first.");
  process.exit(1);
}

function walk(directory) {
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const path = join(directory, entry.name);
    return entry.isDirectory() ? walk(path) : [path];
  });
}

const files = walk(DIST)
  .map((path) => ({
    path,
    relative: relative(DIST, path).replaceAll("\\", "/"),
    extension: extname(path),
    raw: statSync(path).size,
    gzip: gzipSync(readFileSync(path)).length,
  }))
  .filter((file) => file.extension === ".js" || file.extension === ".css")
  .sort((a, b) => b.gzip - a.gzip);

const totals = files.reduce(
  (sum, file) => {
    const key = file.extension === ".js" ? "js" : "css";
    sum[key] += file.gzip;
    return sum;
  },
  { js: 0, css: 0 },
);

const entry = files.find((file) => /\/index-[^/]+\.js$/.test(`/${file.relative}`));

for (const file of files) {
  console.log(
    `${(file.gzip / KIB).toFixed(1).padStart(7)} KiB gzip  ${(file.raw / KIB)
      .toFixed(1)
      .padStart(8)} KiB raw  ${file.relative}`,
  );
}

console.log("");
console.log(`JavaScript: ${(totals.js / KIB).toFixed(1)} KiB (budget ${BUDGET.js} KiB)`);
console.log(`CSS:        ${(totals.css / KIB).toFixed(1)} KiB (budget ${BUDGET.css} KiB)`);
console.log(
  `Entry:      ${((entry?.gzip ?? 0) / KIB).toFixed(1)} KiB (budget ${BUDGET.entry} KiB)`,
);

const failures = [];
if (totals.js > BUDGET.js * KIB) failures.push(`JavaScript ${(totals.js / KIB).toFixed(1)} KiB exceeds ${BUDGET.js} KiB`);
if (totals.css > BUDGET.css * KIB) failures.push(`CSS ${(totals.css / KIB).toFixed(1)} KiB exceeds ${BUDGET.css} KiB`);
if (entry === undefined) failures.push("no hashed entry bundle was emitted");
else if (entry.gzip > BUDGET.entry * KIB)
  failures.push(`entry ${(entry.gzip / KIB).toFixed(1)} KiB exceeds ${BUDGET.entry} KiB`);

if (failures.length > 0) {
  console.error("");
  for (const failure of failures) console.error(`BUDGET FAILED: ${failure}`);
  process.exit(1);
}

console.log("");
console.log("Bundle is within budget.");
