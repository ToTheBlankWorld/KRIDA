#!/usr/bin/env node
/**
 * Browser QA for the KRIDA dashboard redesign.
 *
 * Boots the in-memory fixture (`scripts/ui-fixture.mjs`) and the production
 * build in headless Chrome, then checks every route in dark/light at 1440x900
 * and 390x844: axe-core WCAG 2.2 AA + best-practice rules, page overflow,
 * console/page errors, and final gallery screenshots.
 *
 *   node scripts/ui-qa.mjs [--screenshots docs/screenshots] [--port 4180]
 *
 * Use --screenshots to refresh the README gallery as part of the run.
 */
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";

const require = createRequire(import.meta.url);
const AXE_PATH = require.resolve("axe-core/axe.min.js");
const AXE_SOURCE = readFileSync(AXE_PATH, "utf8");
const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
function arg(name, fallback) {
  const index = args.indexOf(name);
  return index >= 0 && args[index + 1] !== undefined ? args[index + 1] : fallback;
}
const PORT = Number.parseInt(arg("--port", "4180"), 10);
const BASE = `http://127.0.0.1:${PORT}`;
const SHOTS = arg("--screenshots", "");
const SCREENSHOT_DIR = SHOTS === "" ? "" : resolve(ROOT, SHOTS);
const REPORT_PATH = arg("--report", "");
const FLOWS_ONLY = args.includes("--flows-only");

const ID = (n) => `018f0000-0000-7000-8000-${String(n).padStart(12, "0")}`;
const ROUTES = [
  { name: "overview", path: "/" },
  { name: "alerts", path: "/alerts" },
  { name: "alert-detail", path: `/alerts/${ID(0x501)}` },
  { name: "sessions", path: "/sessions" },
  { name: "fleet", path: "/pcs" },
  { name: "pc-detail", path: `/pcs/${ID(0x102)}` },
  { name: "inventory", path: "/inventory" },
  { name: "events", path: "/events" },
  { name: "audit", path: "/audit" },
  { name: "settings", path: "/settings" },
  { name: "administration", path: "/administration" },
  { name: "not-found", path: "/this-screen-does-not-exist" },
];

function findBrowser() {
  const candidates = [
    process.env.KRIDA_BROWSER_PATH,
    "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
    "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
  ].filter(Boolean);
  const found = candidates.find((path) => existsSync(path));
  if (found === undefined) throw new Error("No Chrome/Edge executable found. Set KRIDA_BROWSER_PATH.");
  return found;
}

async function waitForFixture() {
  for (let attempt = 0; attempt < 80; attempt += 1) {
    try {
      const response = await fetch(`${BASE}/healthz`);
      if (response.ok) return;
    } catch {
      // still starting
    }
    await new Promise((resolvePromise) => setTimeout(resolvePromise, 150));
  }
  throw new Error("UI fixture did not start");
}

async function resetFixture() {
  const response = await fetch(`${BASE}/__fixture/reset`, { method: "POST" });
  if (!response.ok) throw new Error("Could not reset the UI fixture");
}

async function runAxe(page) {
  // Evaluated through CDP Runtime.evaluate rather than an injected script tag:
  // the production CSP is `script-src 'self'` and correctly blocks inline tags.
  await page.evaluate(AXE_SOURCE);
  return page.evaluate(async () => {
    const result = await window.axe.run(document, {
      runOnly: {
        type: "tag",
        values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa", "best-practice"],
      },
    });
    return result.violations.map((violation) => ({
      id: violation.id,
      impact: violation.impact,
      help: violation.help,
      nodes: violation.nodes.map((node) => ({
        target: node.target.join(" "),
        summary: node.failureSummary ?? "",
        html: node.html.slice(0, 220),
      })),
    }));
  });
}

function attachErrorCollectors(page, bucket) {
  page.on("pageerror", (error) => bucket.push(`pageerror: ${error.message}`));
  page.on("console", (message) => {
    if (message.type() !== "error") return;
    const location = message.location();
    if (message.text().includes("status of 401") && location.url.includes("/auth/me")) return;
    bucket.push(`console: ${message.text()} @ ${location.url}`);
  });
}

async function login(page, theme) {
  await page.goto(`${BASE}/login`, { waitUntil: "domcontentloaded" });
  await page.evaluate((nextTheme) => localStorage.setItem("krida.theme", nextTheme), theme);
  await page.reload({ waitUntil: "domcontentloaded" });
  await page.getByRole("heading", { name: "Operator sign-in" }).waitFor();
  await page.getByLabel("Email", { exact: true }).fill("owner@venue.local");
  await page.getByLabel("Password", { exact: true }).fill("krida-demo-pass");
  await page.getByRole("button", { name: "Sign in" }).click();
  await page.waitForURL(`${BASE}/`);
  await page.locator("main").waitFor();
  // The sign-in action owns a Sweep view transition; let it settle before a
  // test-driven hard navigation so headless Chrome is not mid-turn.
  await page.waitForTimeout(2200);
}

const report = { generatedAt: new Date().toISOString(), routes: [], overlays: [], flows: [], errors: [] };

async function auditMatrix(browser) {
  for (const theme of ["dark", "light"]) {
    for (const viewport of [
      { key: "desktop", width: 1440, height: 900 },
      { key: "mobile", width: 390, height: 844 },
    ]) {
      const context = await browser.newContext({ viewport: { width: viewport.width, height: viewport.height } });
      const page = await context.newPage();
      const errors = [];
      attachErrorCollectors(page, errors);

      await resetFixture();
      await page.goto(`${BASE}/login`, { waitUntil: "domcontentloaded" });
      await page.evaluate((nextTheme) => localStorage.setItem("krida.theme", nextTheme), theme);
      await page.reload({ waitUntil: "domcontentloaded" });
      await page.getByRole("heading", { name: "Operator sign-in" }).waitFor();
      await page.waitForTimeout(500);
      if (SCREENSHOT_DIR !== "") {
        mkdirSync(SCREENSHOT_DIR, { recursive: true });
        await page.screenshot({
          path: join(SCREENSHOT_DIR, `login-${viewport.key === "desktop" ? theme : `${viewport.key}-${theme}`}.webp`),
          type: "webp",
          quality: 84,
        });
      }
      let violations = await runAxe(page);
      report.routes.push({ route: "login", theme, viewport: viewport.key, overflow: 0, violations });
      if (violations.length > 0) {
        console.log(`AXE login ${viewport.key} ${theme}: ${violations.map((v) => v.id).join(", ")}`);
      }

      await page.getByLabel("Email", { exact: true }).fill("owner@venue.local");
      await page.getByLabel("Password", { exact: true }).fill("krida-demo-pass");
      await page.getByRole("button", { name: "Sign in" }).click();
      await page.waitForURL(`${BASE}/`);
      await page.locator("main").waitFor();
      await page.waitForTimeout(2200);

      for (const route of ROUTES) {
        errors.length = 0;
        await page.goto(`${BASE}${route.path}`, { waitUntil: "domcontentloaded" });
        await page.locator("main").waitFor();
        await page.waitForTimeout(route.name === "alert-detail" || route.name === "pc-detail" ? 1100 : 650);
        const overflow = await page.evaluate(() => Math.max(0, document.documentElement.scrollWidth - window.innerWidth));
        violations = await runAxe(page);
        report.routes.push({ route: route.name, path: route.path, theme, viewport: viewport.key, overflow, violations, errors: [...errors] });
        if (violations.length > 0 || overflow > 1 || errors.length > 0) {
          console.log(
            `ISSUE ${route.name} ${viewport.key} ${theme}: overflow=${overflow} axe=${violations.map((v) => v.id).join(",") || "ok"} errors=${errors.length}`,
          );
        }
        if (SCREENSHOT_DIR !== "") {
          const name =
            viewport.key === "desktop"
              ? `${route.name}-${theme}.webp`
              : `${route.name}-${viewport.key}-${theme}.webp`;
          await page.screenshot({ path: join(SCREENSHOT_DIR, name), type: "webp", quality: 84, fullPage: false });
          if (viewport.key === "mobile" && route.name === "overview" && theme === "dark") {
            await page.screenshot({ path: join(SCREENSHOT_DIR, "overview-mobile.webp"), type: "webp", quality: 84 });
          }
        }
      }

      // A couple of gallery overlays per matrix cell: command palette on desktop,
      // mobile navigation on phone.
      await page.goto(`${BASE}/`, { waitUntil: "domcontentloaded" });
      await page.locator("main").waitFor();
      await page.waitForTimeout(500);
      if (viewport.key === "desktop") {
        await page.keyboard.press("Control+k");
        const dialog = page.getByRole("dialog", { name: "Search pages and gaming PCs" });
        await dialog.waitFor();
        await page.waitForTimeout(250);
        violations = await runAxe(page);
        report.overlays.push({ overlay: "command-palette", theme, viewport: viewport.key, violations });
        if (violations.length > 0) console.log(`AXE palette ${theme}: ${violations.map((v) => v.id).join(", ")}`);
        if (SCREENSHOT_DIR !== "") {
          await page.screenshot({ path: join(SCREENSHOT_DIR, `command-palette-${theme}.webp`), type: "webp", quality: 84 });
        }
        await page.keyboard.press("Escape");
      } else {
        await page.getByRole("button", { name: "Open navigation" }).click();
        const drawer = page.getByRole("dialog", { name: "Navigation" });
        await drawer.waitFor();
        await page.waitForTimeout(250);
        violations = await runAxe(page);
        report.overlays.push({ overlay: "mobile-navigation", theme, viewport: viewport.key, violations });
        if (violations.length > 0) console.log(`AXE mobile nav ${theme}: ${violations.map((v) => v.id).join(", ")}`);
        if (SCREENSHOT_DIR !== "" && theme === "dark") {
          await page.screenshot({ path: join(SCREENSHOT_DIR, "navigation-mobile.webp"), type: "webp", quality: 84 });
        }
        await page.keyboard.press("Escape");
      }
      await context.close();
    }
  }
}

async function openDialog(page, name) {
  const dialog = page.getByRole("dialog", { name }).or(page.getByRole("alertdialog", { name }));
  await dialog.waitFor({ state: "visible" });
  await page.waitForTimeout(220);
  return dialog;
}

/** Picks an option from a Liquid Glass select (the list is portalled to body). */
async function pick(page, scope, label, option) {
  await scope.getByRole("combobox", { name: label, exact: true }).click();
  await page.getByRole("option", { name: option, exact: true }).click();
}

async function screenshotIfEnabled(page, name) {
  if (SCREENSHOT_DIR === "") return;
  await page.screenshot({ path: join(SCREENSHOT_DIR, `${name}.webp`), type: "webp", quality: 84 });
}

async function auditOverlay(page, name, theme, viewport) {
  const violations = await runAxe(page);
  report.overlays.push({ overlay: name, theme, viewport, violations });
  if (violations.length > 0) {
    console.log(`AXE ${name} ${viewport} ${theme}: ${violations.map((v) => v.id).join(", ")}`);
  }
}

async function auditFlows(browser) {
  for (const theme of ["dark", "light"]) {
    const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
    const page = await context.newPage();
    const errors = [];
    attachErrorCollectors(page, errors);
    await resetFixture();
    await login(page, theme);

    const flows = [];
    const flow = async (name, fn) => {
      try {
        await fn();
        flows.push({ name, theme, ok: true });
      } catch (error) {
        flows.push({ name, theme, ok: false, error: String(error).slice(0, 700) });
        console.log(`FLOW FAILED [${theme}] ${name}: ${String(error).slice(0, 500)}`);
      }
    };

    await flow("Aceternity sidebar expands on hover, never scrolls sideways and navigates", async () => {
      await page.goto(`${BASE}/`, { waitUntil: "domcontentloaded" });
      await page.locator("main").waitFor();
      await page.mouse.move(900, 450);
      await page.waitForTimeout(400);
      const sidebar = page.getByRole("complementary", { name: "Sidebar" });
      const restWidth = await sidebar.evaluate((el) => el.getBoundingClientRect().width);
      if (restWidth > 100) throw new Error(`Sidebar should rest as an icon rail, got ${restWidth}px`);
      const sideways = await sidebar.evaluate((el) => {
        const scroller = el.querySelector(".overflow-y-auto");
        return scroller === null ? 0 : scroller.scrollWidth - scroller.clientWidth;
      });
      if (sideways > 1) throw new Error(`Sidebar scrolls horizontally by ${sideways}px`);
      const alertsLink = sidebar.getByRole("link", { name: "Alerts", exact: true });
      await alertsLink.hover();
      await page.waitForTimeout(450);
      const openWidth = await sidebar.evaluate((el) => el.getBoundingClientRect().width);
      if (openWidth < 200) throw new Error(`Sidebar should expand on hover, got ${openWidth}px`);
      await alertsLink.click();
      await page.waitForURL(`${BASE}/alerts`);
      await page.mouse.move(900, 450);
      await page.waitForTimeout(400);
    });

    await flow("GlassSearch quick lookup opens a real PC", async () => {
      await page.goto(`${BASE}/`, { waitUntil: "domcontentloaded" });
      const quick = page.getByRole("combobox", { name: "Quick search pages and gaming PCs" });
      await quick.click();
      await quick.fill("PC-05");
      const option = page.getByRole("option", { name: /PC-05/ });
      await option.waitFor();
      await option.click();
      await page.waitForURL(`${BASE}/pcs/${ID(0x105)}`);
      await page.getByRole("heading", { name: "PC-05", exact: true }).waitFor();
    });

    await flow("command palette opens a real PC", async () => {
      await page.goto(`${BASE}/`, { waitUntil: "domcontentloaded" });
      await page.locator("main").waitFor();
      await page.keyboard.press("Control+k");
      const dialog = await openDialog(page, "Search pages and gaming PCs");
      await dialog.getByRole("combobox").fill("PC-02");
      await dialog.getByRole("option", { name: /PC-02/ }).waitFor();
      await dialog.getByRole("option", { name: /PC-02/ }).click();
      await page.waitForURL(`${BASE}/pcs/${ID(0x102)}`);
      await page.getByRole("heading", { name: "PC-02", exact: true }).waitFor();
    });

    await flow("floor quick action filters the alert queue to one PC", async () => {
      await page.goto(`${BASE}/`, { waitUntil: "domcontentloaded" });
      await page.locator("main").waitFor();
      await page.getByRole("link", { name: /Alerts for PC-02, 1 open/ }).click();
      await page.waitForURL(`${BASE}/alerts?pc_id=${ID(0x102)}`);
      await page.getByText("1 alert", { exact: true }).waitFor();
      await page.getByText("Headset removed during a session").waitFor();
      if (await page.getByText("PC-08 stopped reporting").count() !== 0) throw new Error("PC filter did not narrow the queue");
    });

    await flow("alert acknowledge then resolve with reasons", async () => {
      await page.goto(`${BASE}/alerts/${ID(0x501)}`, { waitUntil: "domcontentloaded" });
      await page.getByRole("button", { name: "Acknowledge" }).click();
      let dialog = await openDialog(page, "Acknowledge this alert");
      await auditOverlay(page, "acknowledge-alert-dialog", theme, "desktop");
      await screenshotIfEnabled(page, `alert-action-dialog-${theme}`);
      await dialog.getByLabel("Reason").fill("Desk checked the headset cable with the customer.");
      await dialog.getByRole("button", { name: "Acknowledge" }).click();
      await page.getByText("Alert acknowledged").waitFor();
      await dialog.waitFor({ state: "detached" });
      // The glass alert dialog settles its exit before another can take the stack.
      await page.waitForTimeout(800);
      await page.getByRole("button", { name: "Resolve" }).click();
      dialog = await openDialog(page, "Resolve this alert");
      await dialog.getByLabel("Reason").fill("Headset returned and confirmed at the desk.");
      await dialog.getByRole("button", { name: "Resolve" }).click();
      await page.getByText("Alert resolved").waitFor();
      await dialog.waitFor({ state: "detached" });
      await page.getByRole("button", { name: "Resolve" }).waitFor({ state: "detached" });
      await page.getByText(/acknowledged\s*→\s*resolved/).first().waitFor();
    });

    await flow("session start, inspect, extend, verify and end", async () => {
      await page.goto(`${BASE}/sessions`, { waitUntil: "domcontentloaded" });
      await page.getByRole("button", { name: "Start session" }).click();
      let dialog = await openDialog(page, "Start a session");
      await auditOverlay(page, "start-session-dialog", theme, "desktop");
      await screenshotIfEnabled(page, `start-session-dialog-${theme}`);
      await pick(page, dialog, "PC", "PC-01");
      await dialog.getByLabel("Customer").fill("Desk 9 — QA");
      await dialog.getByRole("combobox", { name: "Booked length" }).click();
      await page.getByRole("option", { name: "Open-ended" }).click();
      await dialog.getByRole("button", { name: "Start session" }).click();
      await page.getByText("Desk 9 — QA started on PC-01").waitFor();
      await page.getByRole("button", { name: "Desk 9 — QA", exact: true }).click();
      dialog = await openDialog(page, "Desk 9 — QA on PC-01");
      await dialog.getByText("Equipment").waitFor();
      await auditOverlay(page, "session-detail-dialog", theme, "desktop");
      await dialog.getByRole("button", { name: "Extend" }).click();
      dialog = await openDialog(page, "Extend Desk 9 — QA");
      await pick(page, dialog, "Add", "30 minutes");
      await dialog.getByRole("button", { name: "Extend" }).click();
      await page.getByText(/now booked until/).waitFor();
      await page.getByRole("button", { name: "Actions for Desk 9 — QA" }).click();
      await page.getByRole("menuitem", { name: "End session" }).click();
      dialog = await openDialog(page, "End Desk 9 — QA");
      await auditOverlay(page, "end-session-dialog", theme, "desktop");
      await screenshotIfEnabled(page, `end-session-dialog-${theme}`);
      const slider = dialog.getByRole("slider", { name: "Slide to end session" });
      if (!(await slider.isDisabled())) throw new Error("Slide to end should wait for the desk check");
      await dialog.getByText(/I checked the desk and equipment/).click();
      await slider.waitFor();
      await page.waitForTimeout(300);
      const box = await slider.boundingBox();
      if (box === null) throw new Error("End-session slider is not visible");
      await page.mouse.move(box.x + 24, box.y + box.height / 2);
      await page.mouse.down();
      await page.mouse.move(box.x + box.width - 8, box.y + box.height / 2, { steps: 25 });
      await page.waitForTimeout(150);
      await page.mouse.up();
      await page.getByText(/Desk 9 — QA ended after/).waitFor();
      await page.goto(`${BASE}/sessions?state=ended&q=Desk%209`, { waitUntil: "domcontentloaded" });
      await page.getByRole("button", { name: "Desk 9 — QA", exact: true }).waitFor();
    });

    await flow("inventory register, edit, reassign, unassign, retire, restore and CSV import", async () => {
      await page.goto(`${BASE}/inventory`, { waitUntil: "domcontentloaded" });
      await page.getByRole("button", { name: "Register", exact: true }).first().click();
      let dialog = await openDialog(page, "Register a peripheral");
      await auditOverlay(page, "register-dialog", theme, "desktop");
      await screenshotIfEnabled(page, `register-dialog-${theme}`);
      await dialog.getByLabel("Label").fill("QA-HEADSET-01");
      await pick(page, dialog, "Category", "Headset");
      await dialog.getByLabel("Serial number").fill("QA-HS-0001");
      await pick(page, dialog, "Assign to", "PC-01");
      await dialog.getByRole("button", { name: "Register" }).click();
      await page.getByText("Peripheral registered").waitFor();
      const search = page.getByLabel("Search the inventory");
      await search.fill("QA-HEADSET-01");
      await page.getByText("QA-HEADSET-01").first().waitFor();
      const row = () => page.locator("tbody tr", { hasText: "QA-HEADSET-01" });
      await row().getByRole("button", { name: "Actions for QA-HEADSET-01" }).click();
      await page.getByRole("menuitem", { name: "Edit details" }).click();
      dialog = await openDialog(page, "Edit QA-HEADSET-01");
      await dialog.getByLabel("Notes").fill("Added by the browser QA flow.");
      await dialog.getByRole("button", { name: "Save changes" }).click();
      await page.getByText("Peripheral updated").waitFor();
      await row().getByRole("button", { name: "Actions for QA-HEADSET-01" }).click();
      await page.getByRole("menuitem", { name: "Reassign" }).click();
      dialog = await openDialog(page, "Assign QA-HEADSET-01");
      await pick(page, dialog, "PC", "PC-03");
      await dialog.getByRole("button", { name: "Assign", exact: true }).click();
      await page.getByText("QA-HEADSET-01 assigned to PC-03").waitFor();
      await row().getByRole("button", { name: "Actions for QA-HEADSET-01" }).click();
      await page.getByRole("menuitem", { name: "Unassign" }).click();
      await page.getByText("QA-HEADSET-01 is back in stock").first().waitFor();
      await row().getByRole("button", { name: "Actions for QA-HEADSET-01" }).click();
      await page.getByRole("menuitem", { name: "Retire" }).click();
      dialog = await openDialog(page, "Retire QA-HEADSET-01?");
      await dialog.getByRole("button", { name: "Retire" }).click();
      await page.getByText("QA-HEADSET-01 retired").waitFor();
      await row().getByRole("button", { name: "Actions for QA-HEADSET-01" }).click();
      await page.getByRole("menuitem", { name: "Restore to stock" }).click();
      await page.getByText("QA-HEADSET-01 is back in stock").last().waitFor();
      await search.fill("");
      const exportLink = page.getByRole("link", { name: "Export CSV" });
      if (!(await exportLink.getAttribute("href"))?.includes("/inventory/export")) throw new Error("Inventory export link missing");
      await page.getByRole("button", { name: "Data" }).click();
      await page.getByRole("menuitem", { name: "Import CSV" }).click();
      dialog = await openDialog(page, "Import peripherals");
      await auditOverlay(page, "import-csv-dialog", theme, "desktop");
      await dialog.locator('input[type="file"]').setInputFiles({
        name: "qa-stock.csv",
        mimeType: "text/csv",
        buffer: Buffer.from("label,category,serial,notes,pc\nQA-CSV-1,keyboard,QA-CSV-1,Imported by QA,\n"),
      });
      await dialog.getByText("Ready to import qa-stock.csv.").waitFor();
      await dialog.getByRole("button", { name: "Import" }).click();
      await page.getByText("Imported 1 peripheral").waitFor();
    });

    await flow("events sheet and audit date filter", async () => {
      await page.goto(`${BASE}/events`, { waitUntil: "domcontentloaded" });
      await page.getByRole("button", { name: "Inspect" }).first().click();
      const drawer = await openDialog(page, "Event report");
      await auditOverlay(page, "event-report-drawer", theme, "desktop");
      await screenshotIfEnabled(page, `event-drawer-${theme}`);
      await page.keyboard.press("Escape");
      await drawer.waitFor({ state: "detached" });
      await page.goto(`${BASE}/audit`, { waitUntil: "domcontentloaded" });
      await page.getByRole("button", { name: /^From date:/ }).click();
      await page.getByText("From date").last().waitFor();
      await page.waitForTimeout(250);
      await page.getByRole("button", { name: "Done" }).click();
      const exportHref = await page.getByRole("link", { name: "Export CSV" }).getAttribute("href");
      if (!exportHref?.includes("/audit/export")) throw new Error("Audit export link missing");
    });

    await flow("CSV exports and import template deliver real files", async () => {
      const grab = async (trigger) => {
        const [download] = await Promise.all([page.waitForEvent("download"), trigger()]);
        return download;
      };
      await page.goto(`${BASE}/events`, { waitUntil: "domcontentloaded" });
      let download = await grab(() => page.getByRole("link", { name: "Export CSV" }).click());
      if (download.suggestedFilename() !== "krida-events.csv") throw new Error(`Unexpected events export name: ${download.suggestedFilename()}`);
      await page.goto(`${BASE}/audit`, { waitUntil: "domcontentloaded" });
      download = await grab(() => page.getByRole("link", { name: "Export CSV" }).click());
      if (download.suggestedFilename() !== "krida-audit.csv") throw new Error(`Unexpected audit export name: ${download.suggestedFilename()}`);
      await page.goto(`${BASE}/inventory`, { waitUntil: "domcontentloaded" });
      download = await grab(() => page.getByRole("link", { name: "Export CSV" }).click());
      if (download.suggestedFilename() !== "krida-inventory.csv") throw new Error(`Unexpected inventory export name: ${download.suggestedFilename()}`);
      await page.getByRole("button", { name: "Data" }).click();
      await page.getByRole("menuitem", { name: "Import CSV" }).click();
      const dialog = await openDialog(page, "Import peripherals");
      download = await grab(() => dialog.getByRole("link", { name: "Download template" }).click());
      if (!download.suggestedFilename().endsWith(".csv")) throw new Error("Template download is not a CSV");
      await dialog.getByRole("button", { name: "Cancel" }).click();
    });

    await flow("settings policy confirmation and alert rule edit", async () => {
      await page.goto(`${BASE}/settings`, { waitUntil: "domcontentloaded" });
      const warn = page.getByLabel("Warn after (minutes)", { exact: true });
      await warn.fill("6");
      await page.getByRole("button", { name: "Save policy" }).click();
      let dialog = await openDialog(page, "Save disconnection policy?");
      await auditOverlay(page, "save-policy-dialog", theme, "desktop");
      await screenshotIfEnabled(page, `save-policy-dialog-${theme}`);
      await dialog.getByRole("button", { name: "Save policy" }).click();
      await page.getByText("Disconnection policy enabled").waitFor();
      await page.getByRole("radiogroup", { name: "Settings sections" }).getByText("Alert rules", { exact: true }).click();
      await page.getByRole("button", { name: "Edit" }).first().click();
      dialog = await openDialog(page, "Peripheral removed rule");
      await auditOverlay(page, "rule-dialog", theme, "desktop");
      await screenshotIfEnabled(page, `rule-dialog-${theme}`);
      const duringGroup = dialog.getByRole("radiogroup", { name: "Severity during a session" });
      await duringGroup.getByText("Warning", { exact: true }).click();
      await dialog.getByRole("button", { name: "Save rule" }).click();
      await page.getByText(/Peripheral removed rule updated/).waitFor();
    });

    await flow("administration creates an operator and token, then deactivates the operator", async () => {
      const email = `qa.${theme}@venue.local`;
      await page.goto(`${BASE}/administration`, { waitUntil: "domcontentloaded" });
      await page.getByRole("button", { name: "New operator" }).click();
      let dialog = await openDialog(page, "New operator");
      await auditOverlay(page, "new-operator-dialog", theme, "desktop");
      await dialog.getByLabel("Display name").fill(`QA Operator ${theme}`);
      await dialog.getByLabel("Email", { exact: true }).fill(email);
      await pick(page, dialog, "Role", "Manager");
      await dialog.getByLabel("Initial password").fill("a-long-initial-password");
      await dialog.getByRole("button", { name: "Create operator" }).click();
      await page.getByText(`Operator ${email} created`).waitFor();
      await page.locator("tbody tr", { hasText: email }).waitFor();
      await page.getByRole("tab", { name: "Enrolment tokens" }).click();
      await page.getByRole("button", { name: "New token" }).click();
      dialog = await openDialog(page, "New enrolment token");
      await dialog.getByLabel("Label").fill(`QA Floor ${theme} — PC-99`);
      await dialog.getByLabel("Lifetime (hours)").fill("24");
      await dialog.getByRole("button", { name: "Create token" }).click();
      dialog = await openDialog(page, "Enrolment token created");
      await auditOverlay(page, "token-reveal-dialog", theme, "desktop");
      if (!(await dialog.getByLabel("Enrolment token").inputValue()).startsWith("krida_enrol_")) throw new Error("Token secret not revealed");
      await screenshotIfEnabled(page, `token-reveal-dialog-${theme}`);
      await dialog.getByRole("button", { name: "Done" }).click();
      await dialog.waitFor({ state: "detached" });
      await page.getByRole("tab", { name: "Operators" }).click();
      const row = page.locator("tbody tr", { hasText: email });
      await row.getByRole("button", { name: "Deactivate" }).click();
      dialog = await openDialog(page, "Deactivate operator");
      await auditOverlay(page, "deactivate-operator-dialog", theme, "desktop");
      await dialog.getByRole("button", { name: "Deactivate account" }).click();
      await page.getByText(`${email} deactivated`).waitFor();
      await row.getByText("Deactivated").waitFor();
    });

    await flow("theme toggle, change password and sign out", async () => {
      await page.goto(`${BASE}/`, { waitUntil: "domcontentloaded" });
      const before = await page.evaluate(() => document.documentElement.dataset.theme);
      await page.getByRole("button", { name: /Switch to (light|dark) theme/ }).click();
      const after = await page.evaluate(() => document.documentElement.dataset.theme);
      if (before === after) throw new Error("Theme toggle did not change the document theme");
      await page.getByRole("button", { name: /Switch to (light|dark) theme/ }).click();
      await page.getByRole("button", { name: /Account menu/ }).click();
      await page.getByRole("menuitem", { name: "Change password" }).click();
      const dialog = await openDialog(page, "Change password");
      await dialog.getByLabel("Current password").fill("krida-demo-pass");
      await dialog.getByLabel("New password", { exact: true }).fill("new-demo-password-123");
      await dialog.getByLabel("Confirm new password").fill("new-demo-password-123");
      await dialog.getByRole("button", { name: "Change password" }).click();
      await page.getByText("Password changed").waitFor();
      await dialog.waitFor({ state: "detached" });
      await page.getByRole("button", { name: /Account menu/ }).click();
      await page.getByRole("menuitem", { name: "Sign out" }).click();
      await page.waitForURL(`${BASE}/login`);
    });

    report.flows.push(...flows);
    if (errors.length > 0) report.errors.push(...errors.map((error) => `[${theme}] ${error}`));
    await context.close();
  }

  // Mobile spot checks: drawer navigation, palette, session flow and theme.
  const context = await browser.newContext({ viewport: { width: 390, height: 844 } });
  const page = await context.newPage();
  const errors = [];
  attachErrorCollectors(page, errors);
  await resetFixture();
  await login(page, "dark");
  const flow = async (name, fn) => {
    try {
      await fn();
      report.flows.push({ name: `mobile: ${name}`, theme: "dark", ok: true });
    } catch (error) {
      report.flows.push({ name: `mobile: ${name}`, theme: "dark", ok: false, error: String(error).slice(0, 700) });
      console.log(`FLOW FAILED [mobile] ${name}: ${String(error).slice(0, 500)}`);
    }
  };
  await flow("drawer navigates to alerts and closes", async () => {
    await page.getByRole("button", { name: "Open navigation" }).click();
    const drawer = await openDialog(page, "Navigation");
    await drawer.getByRole("link", { name: /Alerts/ }).click();
    await page.waitForURL(`${BASE}/alerts`);
    await drawer.waitFor({ state: "detached" });
  });
  await flow("search icon opens the command palette and finds a PC", async () => {
    await page.getByRole("button", { name: /Search pages and gaming PCs/ }).click();
    const dialog = await openDialog(page, "Search pages and gaming PCs");
    await dialog.getByRole("combobox").fill("PC-05");
    await dialog.getByRole("option", { name: /PC-05/ }).click();
    await page.waitForURL(`${BASE}/pcs/${ID(0x105)}`);
  });
  await flow("start and end a session on a phone", async () => {
    await page.goto(`${BASE}/sessions`, { waitUntil: "domcontentloaded" });
    await page.getByRole("button", { name: "Start session" }).click();
    let dialog = await openDialog(page, "Start a session");
    await pick(page, dialog, "PC", "PC-01");
    await dialog.getByLabel("Customer").fill("Mobile QA");
    await dialog.getByRole("button", { name: "Start session" }).click();
    await page.getByText("Mobile QA started on PC-01").waitFor();
    await page.getByRole("button", { name: "Actions for Mobile QA" }).click();
    await page.getByRole("menuitem", { name: "End session" }).click();
    dialog = await openDialog(page, "End Mobile QA");
    await dialog.getByText(/I checked the desk and equipment/).click();
    const mobileSlider = dialog.getByRole("slider", { name: "Slide to end session" });
    await mobileSlider.waitFor();
    await page.waitForTimeout(300);
    const mobileBox = await mobileSlider.boundingBox();
    if (mobileBox === null) throw new Error("End-session slider is not visible on mobile");
    await page.mouse.move(mobileBox.x + 24, mobileBox.y + mobileBox.height / 2);
    await page.mouse.down();
    await page.mouse.move(mobileBox.x + mobileBox.width - 8, mobileBox.y + mobileBox.height / 2, { steps: 25 });
    await page.waitForTimeout(150);
    await page.mouse.up();
    await page.getByText(/Mobile QA ended after/).waitFor();
  });
  await flow("theme toggles on a phone and persists", async () => {
    const before = await page.evaluate(() => document.documentElement.dataset.theme);
    await page.getByRole("button", { name: /Switch to (light|dark) theme/ }).click();
    const after = await page.evaluate(() => document.documentElement.dataset.theme);
    if (before === after) throw new Error("Theme toggle did not change theme");
  });
  if (errors.length > 0) report.errors.push(...errors.map((error) => `[mobile] ${error}`));
  await context.close();
}

const fixture = spawn(process.execPath, ["scripts/ui-fixture.mjs", "--port", String(PORT)], {
  cwd: ROOT,
  stdio: "ignore",
  windowsHide: true,
});
let browser;
try {
  await waitForFixture();
  if (SCREENSHOT_DIR !== "") mkdirSync(SCREENSHOT_DIR, { recursive: true });
  // Chrome's WebGL2 engine can lose its context under headless automation when
  // several glass surfaces mount during a hard navigation. The kit ships a
  // documented no-WebGL2 fallback; the matrix runs on that deterministic path.
  browser = await chromium.launch({
    executablePath: findBrowser(),
    headless: true,
    args: ["--disable-webgl2"],
  });
  if (!FLOWS_ONLY) await auditMatrix(browser);
  await auditFlows(browser);

  const totalViolations = [...report.routes, ...report.overlays].reduce((sum, item) => sum + item.violations.length, 0);
  const overflowFailures = report.routes.filter((item) => item.overflow > 1);
  const errorFailures = report.routes.filter((item) => (item.errors ?? []).length > 0);
  const flowFailures = report.flows.filter((item) => !item.ok);
  console.log(`Audited ${report.routes.length} route states, ${report.overlays.length} overlay states and ${report.flows.length} flows.`);
  console.log(
    `axe violations: ${totalViolations}; overflow failures: ${overflowFailures.length}; console failures: ${errorFailures.length + report.errors.length}; flow failures: ${flowFailures.length}`,
  );
  if (REPORT_PATH !== "") {
    writeFileSync(resolve(ROOT, REPORT_PATH), JSON.stringify(report, null, 2));
  } else if (SCREENSHOT_DIR !== "") {
    writeFileSync(join(SCREENSHOT_DIR, "ui-audit-results.json"), JSON.stringify(report, null, 2));
  }
  if (totalViolations > 0 || overflowFailures.length > 0 || errorFailures.length > 0 || report.errors.length > 0 || flowFailures.length > 0) {
    process.exitCode = 1;
  }
} catch (error) {
  console.error(error);
  process.exitCode = 1;
} finally {
  if (browser !== undefined) await browser.close();
  fixture.kill();
}

