// Browser-driven acceptance evidence for Stage 14 (steps 7-10, 12).
//
// Drives the built dashboard in a real Chrome or Edge over the Chrome DevTools
// Protocol with no third-party dependencies: Node 22+ supplies fetch, WebSocket
// and the rest. It signs in through the login form, keeps the Alerts screen
// open, and waits for server-pushed alert rows to appear without a reload.
//
// This is a test harness. It launches the browser with --ignore-certificate-errors
// because the demo server uses a freshly generated venue CA that is not in the
// test account's trust store; every other part of the session (login cookie,
// WebSocket ticket, REST reads) is a normal browser session.
//
// Usage:
//   node browser-acceptance.mjs --browser edge --base-url https://localhost:8445 \
//     --email owner@e2e.local --work-dir <abs> --screenshots-dir <abs> \
//     --ready-file <abs> --control-port 0
//
// The password is read from KRIDA_E2E_PASSWORD so it never appears in the
// process command line.

import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { createServer } from "node:http";
import {
  existsSync,
  mkdirSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import { dirname, join, resolve } from "node:path";

function parseArgs(argv) {
  const options = {
    browser: "edge",
    baseUrl: "",
    email: "",
    workDir: "",
    screenshotsDir: "",
    readyFile: "",
    controlPort: 0,
  };
  for (let index = 0; index < argv.length; index += 2) {
    const flag = argv[index];
    const value = argv[index + 1];
    if (value === undefined) {
      throw new Error(`${flag} needs a value`);
    }
    switch (flag) {
      case "--browser":
        options.browser = value;
        break;
      case "--base-url":
        options.baseUrl = value.replace(/\/+$/, "");
        break;
      case "--email":
        options.email = value;
        break;
      case "--work-dir":
        options.workDir = resolve(value);
        break;
      case "--screenshots-dir":
        options.screenshotsDir = resolve(value);
        break;
      case "--ready-file":
        options.readyFile = resolve(value);
        break;
      case "--control-port":
        options.controlPort = Number.parseInt(value, 10);
        if (!Number.isInteger(options.controlPort) || options.controlPort < 0) {
          throw new Error("--control-port must be 0 or a port number");
        }
        break;
      default:
        throw new Error(`unknown flag ${flag}`);
    }
  }
  if (!options.baseUrl || !options.email || !options.workDir) {
    throw new Error("--base-url, --email and --work-dir are required");
  }
  if (!options.screenshotsDir) {
    options.screenshotsDir = join(options.workDir, "screenshots");
  }
  return options;
}

const options = parseArgs(process.argv.slice(2));
const password = process.env.KRIDA_E2E_PASSWORD ?? "";
if (!password) {
  console.error("KRIDA_E2E_PASSWORD is required");
  process.exit(2);
}
mkdirSync(options.workDir, { recursive: true });
mkdirSync(options.screenshotsDir, { recursive: true });

const sleep = (ms) => new Promise((resolvePromise) => setTimeout(resolvePromise, ms));
const nowIso = () => new Date().toISOString();

function hashFile(path) {
  return createHash("sha256").update(readFileSync(path)).digest("hex");
}

function findBrowser(requested) {
  const explicit = requested;
  if (existsSync(explicit)) {
    return { name: explicit.toLowerCase().includes("msedge") ? "edge" : "chrome", path: explicit };
  }
  const programFiles = process.env.ProgramFiles ?? "C:\\Program Files";
  const programFilesX86 = process.env["ProgramFiles(x86)"] ?? "C:\\Program Files (x86)";
  const localAppData = process.env.LOCALAPPDATA ?? "";
  const key = requested.toLowerCase();
  const candidates = {
    chrome: [
      join(programFiles, "Google", "Chrome", "Application", "chrome.exe"),
      join(programFilesX86, "Google", "Chrome", "Application", "chrome.exe"),
      join(localAppData, "Google", "Chrome", "Application", "chrome.exe"),
    ],
    edge: [
      join(programFilesX86, "Microsoft", "Edge", "Application", "msedge.exe"),
      join(programFiles, "Microsoft", "Edge", "Application", "msedge.exe"),
      join(localAppData, "Microsoft", "Edge", "Application", "msedge.exe"),
    ],
  };
  const list = candidates[key];
  if (!list) {
    throw new Error(`unsupported --browser ${requested}; use chrome, edge or an executable path`);
  }
  for (const candidate of list) {
    if (existsSync(candidate)) {
      return { name: key, path: candidate };
    }
  }
  throw new Error(`no ${key} executable found in the standard install locations`);
}

class Cdp {
  constructor(ws) {
    this.ws = ws;
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = new Map();
    ws.addEventListener("message", (event) => {
      let message;
      try {
        const text = typeof event.data === "string" ? event.data : Buffer.from(event.data).toString("utf8");
        message = JSON.parse(text);
      } catch {
        return;
      }
      if (message.id !== undefined) {
        const entry = this.pending.get(message.id);
        if (!entry) return;
        this.pending.delete(message.id);
        if (message.error) {
          entry.reject(new Error(`${message.error.message ?? "CDP error"} (${message.error.code ?? "?"})`));
        } else {
          entry.resolve(message.result ?? {});
        }
        return;
      }
      if (message.method) {
        for (const listener of this.listeners.get(message.method) ?? []) {
          try {
            listener(message.params ?? {});
          } catch {
            // A listener failure must not break the CDP read loop.
          }
        }
      }
    });
  }

  send(method, params = {}, timeoutMs = 30000) {
    return new Promise((resolvePromise, rejectPromise) => {
      const id = this.nextId++;
      const timer = setTimeout(() => {
        this.pending.delete(id);
        rejectPromise(new Error(`CDP timeout after ${timeoutMs} ms: ${method}`));
      }, timeoutMs);
      this.pending.set(id, {
        resolve: (value) => {
          clearTimeout(timer);
          resolvePromise(value);
        },
        reject: (error) => {
          clearTimeout(timer);
          rejectPromise(error);
        },
      });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  on(method, listener) {
    if (!this.listeners.has(method)) this.listeners.set(method, []);
    this.listeners.get(method).push(listener);
  }
}

function connectWebSocket(url, timeoutMs = 15000) {
  return new Promise((resolvePromise, rejectPromise) => {
    const ws = new WebSocket(url);
    const timer = setTimeout(() => {
      try {
        ws.close();
      } catch {
        // Ignore a close failure on a socket that never opened.
      }
      rejectPromise(new Error(`WebSocket connect timed out: ${url}`));
    }, timeoutMs);
    ws.addEventListener("open", () => {
      clearTimeout(timer);
      resolvePromise(ws);
    });
    ws.addEventListener("error", () => {
      clearTimeout(timer);
      rejectPromise(new Error(`WebSocket connection failed: ${url}`));
    });
  });
}

const state = {
  phase: "starting",
  error: null,
  browserName: null,
  executable: null,
  browserVersion: null,
  profileDir: null,
  controlPort: null,
  marker: null,
  initialNavEntries: null,
  wsConnections: [],
  wsFrames: [],
  commandLog: [],
};

let child = null;
let cdp = null;
let browserWssUrl = null;
let initPromise = null;
let controlServer = null;

async function evaluate(expression) {
  const result = await cdp.send("Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: true,
    userGesture: true,
  });
  if (result.exceptionDetails) {
    const detail =
      result.exceptionDetails.exception?.description ??
      result.exceptionDetails.text ??
      "evaluation failed";
    throw new Error(detail);
  }
  return result.result?.value;
}

async function waitFor(expression, timeoutMs = 30000, intervalMs = 150) {
  const deadline = Date.now() + timeoutMs;
  let last;
  while (Date.now() < deadline) {
    try {
      last = await evaluate(expression);
      if (last) return last;
    } catch (error) {
      last = String(error);
    }
    await sleep(intervalMs);
  }
  throw new Error(`waitFor timed out after ${timeoutMs} ms: ${expression} (last=${JSON.stringify(last)})`);
}

async function screenshot(name) {
  await evaluate("window.scrollTo(0, 0)").catch(() => {});
  const result = await cdp.send("Page.captureScreenshot", {
    format: "png",
    fromSurface: true,
    captureBeyondViewport: false,
  });
  const path = join(options.screenshotsDir, name);
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, Buffer.from(result.data, "base64"));
  return { path, bytes: readFileSync(path).length, sha256: hashFile(path), captured_at: nowIso() };
}

async function typeInto(selector, text) {
  const focused = await evaluate(`(() => {
    const element = document.querySelector(${JSON.stringify(selector)});
    if (!element) return false;
    element.focus();
    if (typeof element.select === "function") element.select();
    return true;
  })()`);
  if (!focused) throw new Error(`field not found: ${selector}`);
  await cdp.send("Input.insertText", { text });
}

const LIVE_BADGE_EXPRESSION = `(() => {
  const labels = ["Live", "Reconnecting", "Offline", "Connecting", "Idle"];
  for (const element of document.querySelectorAll("header span")) {
    const text = element.textContent.trim();
    if (labels.includes(text)) return text;
  }
  return null;
})()`;

const ALERT_STATE_EXPRESSION = `(() => {
  const states = ["open", "acknowledged", "resolved"];
  for (const element of document.querySelectorAll("span")) {
    const text = element.textContent.trim();
    if (states.includes(text)) return text;
  }
  return null;
})()`;

const HISTORY_EXPRESSION = `Array.from(document.querySelectorAll("ol li")).map((item) =>
  item.innerText.replace(/\\s+/g, " ").trim()
)`;

async function clickNav(label) {
  const clicked = await evaluate(`(() => {
    const link = Array.from(document.querySelectorAll('nav[aria-label="Main"] a'))
      .find((anchor) => anchor.textContent.trim() === ${JSON.stringify(label)});
    if (!link) return false;
    link.click();
    return true;
  })()`);
  if (!clicked) throw new Error(`navigation link not found: ${label}`);
}

async function gotoAlerts(timeoutMs = 30000) {
  const onAlerts = await evaluate("location.pathname === '/alerts'");
  if (!onAlerts) {
    await clickNav("Alerts");
    await waitFor("location.pathname === '/alerts'", timeoutMs);
  }
  await waitFor(
    `(() => {
      if (document.body.innerText.includes("Loading alerts")) return false;
      const status = Array.from(document.querySelectorAll('[role="status"]'))
        .some((element) => /\\d+ alerts?/.test(element.textContent ?? ""));
      const empty = document.body.innerText.includes("No open alerts") ||
        document.body.innerText.includes("No alerts have been raised yet");
      return status || empty;
    })()`,
    timeoutMs,
  );
  return {
    url: await evaluate("location.href"),
    marker: await evaluate("window.__e2eMarker ?? null"),
    navEntries: await evaluate("performance.getEntriesByType('navigation').length"),
    liveBadge: await evaluate(LIVE_BADGE_EXPRESSION),
  };
}

async function launchBrowser() {
  const browser = findBrowser(options.browser);
  state.browserName = browser.name;
  state.executable = browser.path;

  const profileDir = join(options.workDir, `browser-profile-${browser.name}`);
  state.profileDir = profileDir;
  mkdirSync(profileDir, { recursive: true });
  const args = [
    "--headless=new",
    "--disable-gpu",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-extensions",
    "--disable-background-networking",
    "--ignore-certificate-errors",
    "--remote-debugging-port=0",
    `--user-data-dir=${profileDir}`,
    "--window-size=1440,1000",
    "about:blank",
  ];
  const browserLog = join(options.workDir, `browser-${browser.name}.log`);
  child = spawn(browser.path, args, { stdio: ["ignore", "pipe", "pipe"], windowsHide: true });
  const appendLog = (chunk) => {
    try {
      writeFileSync(browserLog, chunk.toString(), { flag: "a" });
    } catch {
      // Diagnostics only.
    }
  };
  child.stdout.on("data", appendLog);
  child.stderr.on("data", appendLog);
  child.on("exit", (code) => {
    appendLog(`\n[browser exited with code ${code}]\n`);
  });

  const portFile = join(profileDir, "DevToolsActivePort");
  const deadline = Date.now() + 25000;
  while (!existsSync(portFile) && Date.now() < deadline) {
    if (child.exitCode !== null) throw new Error(`browser exited early with code ${child.exitCode}`);
    await sleep(150);
  }
  if (!existsSync(portFile)) throw new Error("browser did not publish DevToolsActivePort");
  const lines = readFileSync(portFile, "utf8").split(/\r?\n/).filter(Boolean);
  const port = Number.parseInt(lines[0], 10);
  if (!Number.isInteger(port) || port <= 0) throw new Error("DevToolsActivePort has no port");
  browserWssUrl = `ws://127.0.0.1:${port}${lines[1] ?? ""}`;

  let version;
  for (let attempt = 0; attempt < 50; attempt += 1) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/version`);
      if (response.ok) {
        version = await response.json();
        break;
      }
    } catch {
      // The endpoint can take a moment after the port file appears.
    }
    await sleep(200);
  }
  if (!version) throw new Error("browser DevTools endpoint did not answer");
  state.browserVersion = version.Browser ?? null;

  let targets = [];
  try {
    const response = await fetch(`http://127.0.0.1:${port}/json/list`);
    if (response.ok) targets = await response.json();
  } catch {
    targets = [];
  }
  let target = targets.find((entry) => entry.type === "page");
  if (!target) {
    const response = await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: "PUT" });
    if (!response.ok) throw new Error(`cannot create a browser page (${response.status})`);
    target = await response.json();
  }
  if (!target?.webSocketDebuggerUrl) throw new Error("page target has no WebSocket URL");

  const ws = await connectWebSocket(target.webSocketDebuggerUrl);
  cdp = new Cdp(ws);
  cdp.on("Network.webSocketCreated", (params) => {
    state.wsConnections.push({ at: nowIso(), url: params.url ?? null, id: params.requestId ?? null });
  });
  cdp.on("Network.webSocketClosed", (params) => {
    state.wsConnections.push({ at: nowIso(), url: null, id: params.requestId ?? null, closed: true });
  });
  cdp.on("Network.webSocketFrameReceived", (params) => {
    const payload = params.response?.payloadData ?? "";
    let parsed = null;
    try {
      parsed = JSON.parse(payload);
    } catch {
      parsed = null;
    }
    const frame = {
      at: nowIso(),
      opcode: params.response?.opcode ?? null,
      type: parsed?.type ?? null,
      alertId: parsed?.alert?.id ?? null,
      alertState: parsed?.alert?.state ?? null,
      alertKind: parsed?.alert?.kind ?? null,
      alertPcName: parsed?.alert?.pc_name ?? null,
      alertTitle: parsed?.alert?.title ?? null,
    };
    state.wsFrames.push(frame);
    if (state.wsFrames.length > 500) state.wsFrames.shift();
  });

  await cdp.send("Page.enable");
  await cdp.send("Runtime.enable");
  await cdp.send("Network.enable");
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width: 1440,
    height: 1000,
    deviceScaleFactor: 1,
    mobile: false,
  });
}

function alertFrames(sinceIso = null, alertId = null) {
  return state.wsFrames.filter((frame) => {
    if (frame.type === null) return false;
    if (!frame.type.startsWith("alert.") && frame.type !== "resync") return false;
    if (sinceIso !== null && frame.at < sinceIso) return false;
    if (alertId !== null && frame.alertId !== alertId) return false;
    return true;
  });
}

async function loginAndOpenAlerts() {
  await cdp.send("Page.navigate", { url: `${options.baseUrl}/login` });
  await waitFor(
    `document.readyState === "complete" && document.querySelector('input[name="email"]') !== null`,
    30000,
  );
  await typeInto('input[name="email"]', options.email);
  await typeInto('input[name="password"]', password);
  const filled = await evaluate(`(() => {
    const email = document.querySelector('input[name="email"]').value;
    const pass = document.querySelector('input[name="password"]').value;
    return email === ${JSON.stringify(options.email)} && pass.length === ${password.length};
  })()`);
  if (!filled) throw new Error("login fields were not filled as typed");
  const submitted = await evaluate(`(() => {
    const button = document.querySelector('button[type="submit"]');
    if (!button) return false;
    button.click();
    return true;
  })()`);
  if (!submitted) throw new Error("login submit button not found");
  await waitFor(
    `location.pathname !== "/login" && document.querySelector('nav[aria-label="Main"]') !== null`,
    30000,
  );
  await waitFor(`(${LIVE_BADGE_EXPRESSION}) === "Live"`, 30000);
  await clickNav("Alerts");
  await waitFor("location.pathname === '/alerts'", 30000);
  const marker = `stage14-${Date.now()}`;
  await evaluate(`window.__e2eMarker = ${JSON.stringify(marker)}; window.__e2eNavEntries = performance.getEntriesByType('navigation').length; true`);
  state.marker = marker;
  state.initialNavEntries = await evaluate("window.__e2eNavEntries");
  const alertsState = await gotoAlerts();

  state.phase = "ready";
  return {
    browser: state.browserName,
    executable: state.executable,
    browserVersion: state.browserVersion,
    login: { email: options.email, via_form: true },
    url: alertsState.url,
    liveBadge: alertsState.liveBadge,
    marker: state.marker,
    initialNavEntries: state.initialNavEntries,
    wsConnections: state.wsConnections,
    opened_at: nowIso(),
  };
}

async function initialize() {
  try {
    await launchBrowser();
    return await loginAndOpenAlerts();
  } catch (error) {
    state.phase = "error";
    state.error = error?.stack ?? String(error);
    throw error;
  }
}

function persistEvidence() {
  try {
    const path = join(options.workDir, "browser-evidence.json");
    const payload = {
      browser: state.browserName,
      executable: state.executable,
      browserVersion: state.browserVersion,
      phase: state.phase,
      error: state.error,
      marker: state.marker,
      initialNavEntries: state.initialNavEntries,
      wsConnections: state.wsConnections,
      liveMessages: state.wsFrames.filter((frame) => frame.type !== null),
      commandLog: state.commandLog,
      updated_at: nowIso(),
    };
    writeFileSync(path, JSON.stringify(payload, null, 2));
  } catch {
    // Evidence persistence must not break the driver.
  }
}

async function dispatch(pathname, body) {
  if (pathname === "/shutdown") {
    return { ok: true, action: "shutdown", at: nowIso() };
  }
  await initPromise;
  await sleep(0);

  switch (pathname) {
    case "/status": {
      const badge = await evaluate(LIVE_BADGE_EXPRESSION).catch(() => null);
      const url = await evaluate("location.href").catch(() => null);
      const path = await evaluate("location.pathname").catch(() => null);
      return {
        ok: true,
        phase: state.phase,
        error: state.error,
        browser: state.browserName,
        executable: state.executable,
        browserVersion: state.browserVersion,
        url,
        path,
        liveBadge: badge,
        marker: await evaluate("window.__e2eMarker ?? null").catch(() => null),
        navEntries: await evaluate("performance.getEntriesByType('navigation').length").catch(() => null),
        wsConnections: state.wsConnections,
        recentLiveMessages: state.wsFrames.filter((frame) => frame.type !== null).slice(-20),
        at: nowIso(),
      };
    }

    case "/arm": {
      const pc = body.pc ?? "";
      const title = body.title ?? "";
      const timeoutMs = Number(body.timeoutMs ?? 60000);
      const screenshotName = body.screenshot ?? null;
      const pageState = await gotoAlerts();
      const armed = await evaluate(`(() => {
        if (window.__e2eWatchTimer) clearInterval(window.__e2eWatchTimer);
        const matches = () => Array.from(document.querySelectorAll("table tbody tr"))
          .filter((row) => row.innerText.includes(${JSON.stringify(pc)}) && row.innerText.includes(${JSON.stringify(title)}));
        const baselineLinks = matches().map((row) => row.querySelector('a[href^="/alerts/"]')?.getAttribute("href") ?? "").filter(Boolean);
        const watch = window.__e2eWatch = {
          pc: ${JSON.stringify(pc)},
          title: ${JSON.stringify(title)},
          timeoutMs: ${Number.isFinite(timeoutMs) ? timeoutMs : 60000},
          armedAt: new Date().toISOString(),
          armedAtPerf: performance.now(),
          marker: window.__e2eMarker ?? null,
          baselineLinks,
          found: null,
        };
        const check = () => {
          if (watch.found) return;
          for (const row of matches()) {
            const link = row.querySelector('a[href^="/alerts/"]');
            const href = link ? link.getAttribute("href") : null;
            if (href && watch.baselineLinks.includes(href)) continue;
            watch.found = {
              text: row.innerText.replace(/\\s+/g, " ").trim(),
              href,
              wallAt: new Date().toISOString(),
              perfMs: performance.now() - watch.armedAtPerf,
              markerAlive: (window.__e2eMarker ?? null) === watch.marker,
              navEntries: performance.getEntriesByType("navigation").length,
              pagePath: location.pathname,
            };
            window.__e2eWatchTimer && clearInterval(window.__e2eWatchTimer);
            return;
          }
        };
        window.__e2eWatchTimer = setInterval(check, 100);
        check();
        return { armedAt: watch.armedAt, marker: watch.marker, baselineLinks, navEntries: performance.getEntriesByType("navigation").length };
      })()`);
      persistEvidence();
      return { ok: true, pc, title, page: pageState, armed, screenshot: screenshotName, at: nowIso() };
    }

    case "/wait-alert": {
      const timeoutMs = Number(body.timeoutMs ?? 70000);
      const screenshotName = body.screenshot ?? "alert-live.png";
      const sinceIso = body.since ?? null;
      let found = null;
      const deadline = Date.now() + timeoutMs;
      while (Date.now() < deadline) {
        found = await evaluate(
          "window.__e2eWatch && window.__e2eWatch.found ? window.__e2eWatch.found : null",
        ).catch(() => null);
        if (found) break;
        await sleep(150);
      }
      if (!found) {
        return {
          ok: false,
          error: "alert did not appear in the dashboard within the timeout",
          watch: await evaluate("window.__e2eWatch ? { armedAt: window.__e2eWatch.armedAt, baselineLinks: window.__e2eWatch.baselineLinks, found: window.__e2eWatch.found } : null"),
          bodyExcerpt: await evaluate("document.body.innerText.slice(0, 1500)"),
          at: nowIso(),
        };
      }
      const shot = await screenshot(screenshotName);
      persistEvidence();
      return {
        ok: true,
        found,
        screenshot: shot,
        liveMessages: alertFrames(sinceIso ?? null),
        alertFramesSinceArm: alertFrames(null).slice(-20),
        at: nowIso(),
      };
    }

    case "/acknowledge": {
      const reason = body.reason ?? "Acknowledged during Stage 14 acceptance run";
      const screenshotName = body.screenshot ?? "step08-acknowledged.png";
      const watch = await evaluate("window.__e2eWatch && window.__e2eWatch.found ? window.__e2eWatch.found : null");
      if (!watch?.href) throw new Error("no armed alert to acknowledge; call /arm and /wait-alert first");
      const href = watch.href;
      const before = {
        url: await evaluate("location.href"),
        path: await evaluate("location.pathname"),
        state: await evaluate(ALERT_STATE_EXPRESSION),
        history: await evaluate(HISTORY_EXPRESSION),
      };
      const clicked = await evaluate(`(() => {
        const link = document.querySelector('a[href=${JSON.stringify(href)}]');
        if (!link) return false;
        link.click();
        return true;
      })()`);
      if (!clicked) {
        const detailUrl = `${options.baseUrl}${href}`;
        await evaluate(`location.assign(${JSON.stringify(detailUrl)}); true`);
      }
      await waitFor(`location.pathname === ${JSON.stringify(href)}`, 20000);
      await waitFor(
        `document.body.innerText.includes("What happened") && document.body.innerText.includes("History") && !document.body.innerText.includes("Loading the alert")`,
        20000,
      );
      const detailBefore = {
        url: await evaluate("location.href"),
        state: await evaluate(ALERT_STATE_EXPRESSION),
        history: await evaluate(HISTORY_EXPRESSION),
        headerText: await evaluate("document.querySelector('main')?.innerText.slice(0, 900) ?? ''"),
      };
      const openedDialog = await evaluate(`(() => {
        const button = Array.from(document.querySelectorAll("button"))
          .find((candidate) => candidate.textContent.trim() === "Acknowledge" && !candidate.disabled);
        if (!button) return false;
        button.click();
        return true;
      })()`);
      if (!openedDialog) throw new Error("Acknowledge button not found on the alert detail page");
      await waitFor(`document.querySelector("#alert-reason") !== null`, 10000);
      await typeInto("#alert-reason", reason);
      const typed = await evaluate(`document.querySelector("#alert-reason").value`);
      if (typed.trim().length < 3) throw new Error("reason was not typed into the dialog");
      const submitted = await evaluate(`(() => {
        const dialog = document.querySelector('[role="dialog"]');
        if (!dialog) return false;
        const button = Array.from(dialog.querySelectorAll("button"))
          .find((candidate) => candidate.textContent.trim() === "Acknowledge" && !candidate.disabled);
        if (!button) return false;
        button.click();
        return true;
      })()`);
      if (!submitted) throw new Error("Acknowledge submit button in the dialog not found");
      await waitFor(
        `document.querySelector('[role="dialog"]') === null && (${ALERT_STATE_EXPRESSION}) === "acknowledged"`,
        20000,
      );
      await waitFor(
        `(${HISTORY_EXPRESSION}).some((entry) => entry.includes("open") && entry.includes("acknowledged"))`,
        10000,
      );
      const after = {
        url: await evaluate("location.href"),
        state: await evaluate(ALERT_STATE_EXPRESSION),
        history: await evaluate(HISTORY_EXPRESSION),
        headerText: await evaluate("document.querySelector('main')?.innerText.slice(0, 900) ?? ''"),
      };
      const shot = await screenshot(screenshotName);
      persistEvidence();
      return {
        ok: true,
        href,
        alertId: href.split("/").pop(),
        reason,
        before,
        detailBefore,
        after,
        screenshot: shot,
        alertFrames: alertFrames(null).slice(-20),
        at: nowIso(),
      };
    }

    case "/wait-resolved": {
      const timeoutMs = Number(body.timeoutMs ?? 70000);
      const screenshotName = body.screenshot ?? "step10-recovered.png";
      const alertId = body.alertId ?? null;
      await waitFor(
        `(${ALERT_STATE_EXPRESSION}) === "resolved"`,
        timeoutMs,
      );
      await waitFor(
        `(${HISTORY_EXPRESSION}).some((entry) => entry.includes("acknowledged") && entry.includes("resolved"))`,
        10000,
      );
      const resolved = {
        url: await evaluate("location.href"),
        state: await evaluate(ALERT_STATE_EXPRESSION),
        history: await evaluate(HISTORY_EXPRESSION),
        headerText: await evaluate("document.querySelector('main')?.innerText.slice(0, 900) ?? ''"),
      };
      const shot = await screenshot(screenshotName);
      persistEvidence();
      return {
        ok: true,
        resolved,
        screenshot: shot,
        alertFrames: alertId ? alertFrames(null, alertId) : alertFrames(null).slice(-20),
        at: nowIso(),
      };
    }

    case "/verify-pc": {
      const pc = body.pc ?? "";
      const pcId = body.pcId ?? "";
      const deviceName = body.deviceName ?? "";
      const screenshotName = body.screenshot ?? "step10-pc-recovered.png";
      if (!pcId) throw new Error("--pcId is required for /verify-pc");
      await cdp.send("Page.navigate", { url: `${options.baseUrl}/pcs/${pcId}` });
      await waitFor(
        `location.pathname === ${JSON.stringify(`/pcs/${pcId}`)} && document.querySelector('nav[aria-label="Main"]') !== null`,
        30000,
      );
      await waitFor(
        `document.body.innerText.includes("Peripherals") && !document.body.innerText.includes("Loading the PC") && document.body.innerText.includes(${JSON.stringify(pc)})`,
        30000,
      );
      await waitFor(
        `Array.from(document.querySelectorAll("table tbody tr")).some((row) => row.innerText.includes(${JSON.stringify(deviceName)}))`,
        20000,
      );
      const rows = await evaluate(`Array.from(document.querySelectorAll("table tbody tr"))
        .map((row) => row.innerText.replace(/\\s+/g, " ").trim())
        .filter((text) => text.includes(${JSON.stringify(deviceName)}) || text.includes("In place") || text.includes("Missing"))`);
      const deviceRow = await evaluate(`(() => {
        const row = Array.from(document.querySelectorAll("table tbody tr"))
          .find((candidate) => candidate.innerText.includes(${JSON.stringify(deviceName)}));
        if (!row) return null;
        const text = row.innerText.replace(/\\s+/g, " ").trim();
        return { text, present: /\\bpresent\\b/i.test(text) && !/\\babsent\\b/i.test(text) };
      })()`);
      await evaluate(`(() => {
        const row = Array.from(document.querySelectorAll("table tbody tr"))
          .find((candidate) => candidate.innerText.includes(${JSON.stringify(deviceName)}));
        row?.scrollIntoView({ block: "center" });
        return true;
      })()`);
      const shot = await screenshot(screenshotName);
      persistEvidence();
      const pcPath = await evaluate("location.pathname");
      return {
        ok: Boolean(deviceRow?.present),
        pc,
        deviceName,
        path: pcPath,
        url: await evaluate("location.href"),
        deviceRow,
        rows,
        registeredText: await evaluate(`(() => {
          const match = document.body.innerText.match(/Registered to this PC[\\s\\S]{0,600}/);
          return match ? match[0].replace(/\\s+/g, " ").trim() : null;
        })()`),
        screenshot: shot,
        at: nowIso(),
      };
    }

    case "/capture": {
      const screenshotName = body.filename ?? "capture.png";
      const scrollText = body.scrollText ?? null;
      if (scrollText) {
        await evaluate(`(() => {
          const match = Array.from(document.querySelectorAll("*")).find(
            (element) => element.children.length === 0 && element.textContent.trim() === ${JSON.stringify(scrollText)},
          );
          if (!match) return false;
          let target = match;
          for (let depth = 0; depth < 4 && target.parentElement; depth += 1) {
            target = target.parentElement;
            if (target.tagName === "SECTION" || target.tagName === "ARTICLE" || target.className?.toString().includes("rounded")) break;
          }
          match.scrollIntoView({ block: "start" });
          return true;
        })()`);
        await sleep(250);
      }
      const shot = await screenshot(screenshotName);
      persistEvidence();
      return { ok: true, screenshot: shot, at: nowIso() };
    }

    case "/verify-session": {
      const session = await evaluate(`fetch("/api/v1/auth/me", { credentials: "include" })
        .then(async (response) => ({ status: response.status, body: await response.json().catch(() => null) }))
        .catch((error) => ({ status: 0, error: String(error) }))`);
      persistEvidence();
      return { ok: session.status === 200, session, at: nowIso() };
    }

    case "/wait-live": {
      const timeoutMs = Number(body.timeoutMs ?? 90000);
      const sinceIso = body.since ?? null;
      const deadline = Date.now() + timeoutMs;
      let badge = null;
      let fresh = false;
      while (Date.now() < deadline) {
        badge = await evaluate(LIVE_BADGE_EXPRESSION).catch(() => null);
        fresh = sinceIso === null
          ? state.wsConnections.some((entry) => entry.closed !== true)
          : state.wsConnections.some((entry) => entry.closed !== true && entry.at >= sinceIso);
        if (badge === "Live" && fresh) break;
        await sleep(250);
      }
      const shot = body.screenshot ? await screenshot(body.screenshot) : null;
      persistEvidence();
      return {
        ok: badge === "Live" && fresh,
        badge,
        fresh,
        since: sinceIso,
        wsConnections: state.wsConnections,
        alertFrames: alertFrames(sinceIso),
        screenshot: shot,
        at: nowIso(),
      };
    }

    default:
      return { ok: false, error: `unknown command ${pathname}` };
  }
}

function sendJson(response, status, payload) {
  const text = JSON.stringify(payload);
  response.writeHead(status, {
    "Content-Type": "application/json; charset=utf-8",
    "Content-Length": Buffer.byteLength(text),
  });
  response.end(text);
}

function readBody(request) {
  return new Promise((resolvePromise, rejectPromise) => {
    const chunks = [];
    request.on("data", (chunk) => chunks.push(chunk));
    request.on("end", () => {
      if (chunks.length === 0) return resolvePromise({});
      try {
        resolvePromise(JSON.parse(Buffer.concat(chunks).toString("utf8")));
      } catch (error) {
        rejectPromise(new Error(`invalid JSON body: ${error.message}`));
      }
    });
    request.on("error", rejectPromise);
  });
}

function startControlServer() {
  return new Promise((resolvePromise, rejectPromise) => {
    controlServer = createServer(async (request, response) => {
      const url = new URL(request.url ?? "/", "http://127.0.0.1");
      const command = url.pathname;
      try {
        let body = {};
        if (request.method === "POST") {
          body = await readBody(request);
        } else if (request.method !== "GET") {
          sendJson(response, 405, { ok: false, error: "method not allowed" });
          return;
        }
        const result = await dispatch(command, body);
        state.commandLog.push({
          at: nowIso(),
          command,
          ok: result?.ok !== false,
          summary: command === "/status" ? { phase: result.phase, liveBadge: result.liveBadge } : {
            ok: result?.ok,
            found: result?.found ? { href: result.found.href, wallAt: result.found.wallAt } : undefined,
            state: result?.after?.state ?? result?.resolved?.state ?? result?.deviceRow?.present,
            screenshot: result?.screenshot?.path ?? undefined,
          },
        });
        persistEvidence();
        sendJson(response, 200, result);
        if (command === "/shutdown") {
          setTimeout(() => {
            try {
              controlServer.close();
            } catch {
              // Ignore close errors while exiting.
            }
            try {
              cdp?.ws?.close();
            } catch {
              // Ignore close errors while exiting.
            }
            if (child && child.pid) {
              if (process.platform === "win32") {
                spawnSync("taskkill", ["/PID", String(child.pid), "/T", "/F"], { stdio: "ignore" });
              } else {
                child.kill("SIGTERM");
              }
            }
            process.exit(0);
          }, 150);
        }
      } catch (error) {
        const message = error?.stack ?? String(error);
        state.commandLog.push({ at: nowIso(), command, ok: false, error: error?.message ?? String(error) });
        persistEvidence();
        sendJson(response, 500, { ok: false, error: error?.message ?? String(error), detail: message });
      }
    });
    controlServer.on("error", rejectPromise);
    controlServer.listen(options.controlPort, "127.0.0.1", () => {
      const address = controlServer.address();
      state.controlPort = address.port;
      resolvePromise(address.port);
    });
  });
}

async function main() {
  const port = await startControlServer();
  if (options.readyFile) {
    mkdirSync(dirname(options.readyFile), { recursive: true });
    writeFileSync(
      options.readyFile,
      JSON.stringify(
        {
          pid: process.pid,
          controlPort: port,
          controlUrl: `http://127.0.0.1:${port}`,
          browserRequested: options.browser,
          startedAt: nowIso(),
        },
        null,
        2,
      ),
    );
  }
  initPromise = initialize();
  initPromise.catch((error) => {
    console.error(error?.stack ?? String(error));
  });
  // Stay alive until the shutdown command exits the process.
  await new Promise(() => {});
}

main().catch((error) => {
  console.error(error?.stack ?? String(error));
  persistEvidence();
  process.exit(1);
});
