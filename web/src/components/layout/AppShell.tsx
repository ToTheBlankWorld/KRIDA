import {
  Activity,
  LayoutDashboard,
  LogOut,
  Menu as MenuIcon,
  Monitor,
  Moon,
  Package,
  ScrollText,
  ShieldAlert,
  ShieldCheck,
  SlidersHorizontal,
  Sun,
  Timer,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { NavLink, useLocation, useNavigate } from "react-router";
import { useQuery } from "@tanstack/react-query";

import { api } from "../../lib/api/client";
import type { Permission } from "../../lib/api/schemas";
import { cn } from "../../lib/cn";
import { formatRelative, shortId } from "../../lib/format";
import { useAuth } from "../../app/auth";
import { queryKeys } from "../../app/query";
import { useTheme } from "../../app/theme";
import { useLive } from "../../app/live";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { Menu, MenuItem, MenuLabel, MenuSeparator } from "../ui/menu";
import { Tooltip } from "../ui/tooltip";

interface NavEntry {
  to: string;
  label: string;
  icon: typeof LayoutDashboard;
  permission: Permission;
  end?: boolean;
}

const NAV: NavEntry[] = [
  { to: "/", label: "Overview", icon: LayoutDashboard, permission: "view_fleet", end: true },
  { to: "/alerts", label: "Alerts", icon: ShieldAlert, permission: "view_fleet" },
  { to: "/sessions", label: "Sessions", icon: Timer, permission: "view_fleet" },
  { to: "/pcs", label: "Fleet", icon: Monitor, permission: "view_fleet" },
  { to: "/inventory", label: "Inventory", icon: Package, permission: "view_fleet" },
  { to: "/events", label: "Events", icon: Activity, permission: "view_fleet" },
  { to: "/audit", label: "Audit", icon: ScrollText, permission: "view_audit" },
  { to: "/settings", label: "Settings", icon: SlidersHorizontal, permission: "view_fleet" },
];

const CRUMB_LABELS: Record<string, string> = {
  alerts: "Alerts",
  sessions: "Sessions",
  pcs: "Fleet",
  inventory: "Inventory",
  events: "Events",
  settings: "Settings",
  audit: "Audit",
};

/** Splits a path into breadcrumb labels, shortening identifiers. */
export function breadcrumbs(pathname: string): string[] {
  const parts = pathname.split("/").filter(Boolean);
  if (parts.length === 0) return ["Overview"];
  return parts.map((part) => {
    const known = CRUMB_LABELS[part];
    if (known !== undefined) return known;
    // A UUID is shown by its first block; a full identifier pushes the crumb
    // past the width of the bar and identifies nothing more usefully.
    return /^[0-9a-f-]{20,}$/i.test(part) ? `#${shortId(part)}` : part;
  });
}

const LIVE_COPY = {
  idle: { tone: "neutral", label: "Idle" },
  connecting: { tone: "info", label: "Connecting" },
  open: { tone: "success", label: "Live" },
  reconnecting: { tone: "warning", label: "Reconnecting" },
  closed: { tone: "neutral", label: "Offline" },
} as const;

/** The application frame: sidebar, top bar and the routed screen. */
export function AppShell({ children }: { children: ReactNode }) {
  const { session, can, logout } = useAuth();
  const { theme, toggleTheme } = useTheme();
  const { state: liveState, lastMessageAt, reconnects } = useLive();
  const location = useLocation();
  const navigate = useNavigate();
  const [menuOpen, setMenuOpen] = useState(false);
  const menuButton = useRef<HTMLButtonElement>(null);

  const health = useQuery({
    queryKey: queryKeys.health,
    queryFn: api.health,
    staleTime: 5 * 60_000,
    retry: false,
  });

  // A navigation on a phone should leave the drawer closed behind it.
  const closeOnNavigate = () => setMenuOpen(false);

  useEffect(() => {
    if (!menuOpen) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setMenuOpen(false);
        menuButton.current?.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [menuOpen]);

  const crumbs = breadcrumbs(location.pathname);
  const live = LIVE_COPY[liveState];
  const nav = NAV.filter((entry) => can(entry.permission));

  const sidebar = (
    <div className="flex h-full flex-col gap-6 px-3 py-4">
      <div className="flex items-center gap-2.5 px-2">
        <span className="grid size-9 place-items-center rounded-lg border border-accent/40 bg-accent-soft text-accent">
          <ShieldCheck className="size-5" aria-hidden="true" />
        </span>
        <span>
          <span className="block text-sm font-bold tracking-[0.18em] text-text">KRIDA</span>
          <span className="block text-[10px] uppercase tracking-widest text-muted">
            Venue console
          </span>
        </span>
      </div>

      <nav aria-label="Main" className="flex flex-1 flex-col gap-1">
        {nav.map((entry) => {
          const Icon = entry.icon;
          return (
            <NavLink
              key={entry.to}
              to={entry.to}
              end={entry.end}
              onClick={closeOnNavigate}
              className={({ isActive }) =>
                cn(
                  "group flex items-center gap-2.5 rounded-md px-2.5 py-2 text-sm transition-colors",
                  "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus",
                  isActive
                    ? "bg-surface-2 font-medium text-text shadow-[inset_2px_0_0_0_var(--krida-accent)]"
                    : "text-muted hover:bg-surface-2/60 hover:text-text",
                )
              }
            >
              {({ isActive }) => (
                <>
                  <Icon
                    className={cn("size-4", isActive ? "text-accent" : "text-muted group-hover:text-text")}
                    aria-hidden="true"
                  />
                  {entry.label}
                </>
              )}
            </NavLink>
          );
        })}
      </nav>

      <div className="rounded-md border border-border bg-surface-2/40 px-2.5 py-2 text-[11px] text-muted">
        <p className="flex items-center justify-between gap-2">
          <span>Server</span>
          <span className="numeric text-text">
            {health.data !== undefined ? `v${health.data.version}` : "—"}
          </span>
        </p>
        <p className="mt-1 flex items-center justify-between gap-2">
          <span>Protocol</span>
          <span className="numeric text-text">
            {health.data !== undefined ? health.data.protocol_version : "—"}
          </span>
        </p>
      </div>
    </div>
  );

  return (
    <div className="min-h-screen bg-bg text-text">
      <a
        href="#main"
        className="sr-only rounded-md bg-accent px-3 py-2 text-sm font-semibold text-accent-text focus:not-sr-only focus:fixed focus:left-3 focus:top-3 focus:z-[60]"
      >
        Skip to content
      </a>

      <div className="grid-backdrop pointer-events-none fixed inset-x-0 top-0 h-56 opacity-60" aria-hidden="true" />

      {/* Desktop sidebar */}
      <aside className="fixed inset-y-0 left-0 z-30 hidden w-60 border-r border-border bg-surface/80 backdrop-blur md:block">
        {sidebar}
      </aside>

      {/* Mobile drawer */}
      {menuOpen && (
        <div className="fixed inset-0 z-40 md:hidden">
          <button
            type="button"
            className="absolute inset-0 bg-black/70"
            aria-label="Close navigation"
            onClick={() => setMenuOpen(false)}
          />
          <aside className="absolute inset-y-0 left-0 w-64 border-r border-border bg-surface shadow-2xl">
            <div className="flex justify-end p-2">
              <Button variant="ghost" size="sm" onClick={() => setMenuOpen(false)} aria-label="Close navigation">
                <X className="size-4" aria-hidden="true" />
              </Button>
            </div>
            {sidebar}
          </aside>
        </div>
      )}

      <div className="md:pl-60">
        <header className="sticky top-0 z-20 border-b border-border bg-bg/85 backdrop-blur">
          <div className="flex h-14 items-center gap-3 px-4 lg:px-6">
            <Button
              ref={menuButton}
              variant="ghost"
              size="sm"
              className="md:hidden"
              onClick={() => setMenuOpen(true)}
              aria-label="Open navigation"
              aria-expanded={menuOpen}
            >
              <MenuIcon className="size-4" aria-hidden="true" />
            </Button>

            <nav aria-label="Breadcrumb" className="min-w-0">
              <ol className="flex items-center gap-1.5 text-xs text-muted">
                {crumbs.map((crumb, index) => (
                  <li key={`${crumb}-${index}`} className="flex items-center gap-1.5">
                    {index > 0 && (
                      <span aria-hidden="true" className="text-border-strong">
                        /
                      </span>
                    )}
                    <span
                      className={cn(index === crumbs.length - 1 && "font-medium text-text")}
                      aria-current={index === crumbs.length - 1 ? "page" : undefined}
                    >
                      {crumb}
                    </span>
                  </li>
                ))}
              </ol>
            </nav>

            <div className="ml-auto flex items-center gap-2">
              <Tooltip
                label={
                  lastMessageAt === null
                    ? `Live channel: ${live.label.toLowerCase()}`
                    : `${live.label}. Last update ${formatRelative(lastMessageAt.toISOString())}${
                        reconnects > 0 ? `, ${reconnects} reconnects` : ""
                      }`
                }
              >
                <span tabIndex={0} className="inline-flex rounded-full">
                  <Badge tone={live.tone} dot>
                    {live.label}
                  </Badge>
                </span>
              </Tooltip>

              <Tooltip label={theme === "dark" ? "Switch to light theme" : "Switch to dark theme"}>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={toggleTheme}
                  aria-label={theme === "dark" ? "Switch to light theme" : "Switch to dark theme"}
                >
                  {theme === "dark" ? (
                    <Sun className="size-4" aria-hidden="true" />
                  ) : (
                    <Moon className="size-4" aria-hidden="true" />
                  )}
                </Button>
              </Tooltip>

              {session !== null && (
                <Menu
                  label="Account menu"
                  trigger={
                    <Button variant="secondary" size="sm" className="gap-2">
                      <span className="grid size-5 place-items-center rounded-full bg-accent-soft text-[10px] font-bold uppercase text-accent">
                        {session.user.display_name.slice(0, 1)}
                      </span>
                      <span className="hidden max-w-32 truncate sm:inline">
                        {session.user.display_name}
                      </span>
                    </Button>
                  }
                >
                  <MenuLabel>{session.user.email}</MenuLabel>
                  <MenuLabel>{session.user.role}</MenuLabel>
                  <MenuSeparator />
                  <MenuItem
                    danger
                    onSelect={() => {
                      void logout().then(() => navigate("/login", { replace: true }));
                    }}
                  >
                    <LogOut className="size-3.5" aria-hidden="true" />
                    Sign out
                  </MenuItem>
                </Menu>
              )}
            </div>
          </div>
        </header>

        <main id="main" className="relative mx-auto w-full max-w-7xl px-4 py-6 lg:px-6">
          {children}
        </main>
      </div>
    </div>
  );
}
