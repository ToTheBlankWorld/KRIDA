import {
  Activity,
  Clock3,
  KeyRound,
  LayoutDashboard,
  LogOut,
  Menu as MenuIcon,
  Monitor,
  Moon,
  Package,
  ScrollText,
  ShieldAlert,
  SlidersHorizontal,
  Sun,
  Timer,
  Users,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { NavLink, useLocation, useNavigate } from "react-router";
import { useIsFetching, useQuery } from "@tanstack/react-query";

import { api } from "../../lib/api/client";
import type { Permission } from "../../lib/api/schemas";
import { cn } from "../../lib/cn";
import { formatRelative, shortId } from "../../lib/format";
import { useAuth } from "../../app/auth";
import { queryKeys } from "../../app/query";
import { useTheme } from "../../app/theme";
import { useLive } from "../../app/live";
import { BrandMark } from "../Brand";
import { ChangePasswordDialog } from "../administration/ChangePasswordDialog";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { Menu, MenuItem, MenuLabel, MenuSeparator } from "../ui/menu";
import { Tooltip } from "../ui/app-tooltip";

interface NavEntry {
  to: string;
  label: string;
  icon: typeof LayoutDashboard;
  /** The entry is shown when the operator holds at least one of these. */
  permissions: readonly Permission[];
  end?: boolean;
}

interface NavGroup {
  label: string;
  entries: NavEntry[];
}

const NAV_GROUPS: NavGroup[] = [
  {
    label: "Monitor",
    entries: [
      {
        to: "/",
        label: "Overview",
        icon: LayoutDashboard,
        permissions: ["view_fleet"],
        end: true,
      },
      { to: "/alerts", label: "Alerts", icon: ShieldAlert, permissions: ["view_fleet"] },
      { to: "/sessions", label: "Sessions", icon: Timer, permissions: ["view_fleet"] },
      { to: "/pcs", label: "Fleet", icon: Monitor, permissions: ["view_fleet"] },
    ],
  },
  {
    label: "Records",
    entries: [
      { to: "/inventory", label: "Inventory", icon: Package, permissions: ["view_fleet"] },
      { to: "/events", label: "Events", icon: Activity, permissions: ["view_fleet"] },
      { to: "/audit", label: "Audit", icon: ScrollText, permissions: ["view_audit"] },
    ],
  },
  {
    label: "Configure",
    entries: [
      {
        to: "/settings",
        label: "Settings",
        icon: SlidersHorizontal,
        permissions: ["view_fleet"],
      },
      {
        to: "/administration",
        label: "Administration",
        icon: Users,
        permissions: ["manage_users", "manage_devices"],
      },
    ],
  },
];

const CRUMB_LABELS: Record<string, string> = {
  alerts: "Alerts",
  sessions: "Sessions",
  pcs: "Fleet",
  inventory: "Inventory",
  events: "Events",
  settings: "Settings",
  administration: "Administration",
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

/**
 * The desk clock, isolated so its once-per-second tick re-renders one small
 * element instead of the whole shell. It shows the browser's local venue time;
 * the server remains the authority for every stored timestamp.
 */
function VenueClock() {
  const [now, setNow] = useState(() => new Date());

  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), 1000);
    return () => window.clearInterval(timer);
  }, []);

  const time = now.toLocaleTimeString("en-GB", {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hourCycle: "h23",
  });

  return (
    <time
      dateTime={now.toISOString()}
      aria-label={`Venue time ${time}`}
      className="numeric hidden items-center gap-1.5 rounded-lg border border-border bg-surface px-2.5 py-1.5 text-[11px] font-medium text-text xl:inline-flex"
    >
      <Clock3 className="size-3.5 text-accent" aria-hidden="true" />
      {time}
    </time>
  );
}

/** The application frame: sidebar, top bar and the routed screen. */
export function AppShell({ children }: { children: ReactNode }) {
  const { session, can, logout } = useAuth();
  const { theme, toggleTheme } = useTheme();
  const { state: liveState, lastMessageAt, reconnects } = useLive();
  const fetching = useIsFetching();
  const location = useLocation();
  const navigate = useNavigate();
  const [menuOpen, setMenuOpen] = useState(false);
  const [passwordOpen, setPasswordOpen] = useState(false);
  const menuButton = useRef<HTMLButtonElement>(null);
  const drawer = useRef<HTMLDivElement>(null);
  const drawerClose = useRef<HTMLButtonElement>(null);

  const health = useQuery({
    queryKey: queryKeys.health,
    queryFn: api.health,
    staleTime: 5 * 60_000,
    retry: false,
  });

  // A navigation on a phone should leave the drawer closed behind it.
  const closeOnNavigate = () => setMenuOpen(false);

  const dismissDrawer = () => {
    setMenuOpen(false);
    menuButton.current?.focus();
  };

  useEffect(() => {
    if (!menuOpen) return;
    // Move focus into the modal drawer and keep Tab inside it; the page behind
    // the overlay is inert to pointer input and should be inert to Tab too.
    drawerClose.current?.focus();
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        setMenuOpen(false);
        menuButton.current?.focus();
        return;
      }
      if (event.key !== "Tab") return;
      const container = drawer.current;
      if (container === null) return;
      const focusable = Array.from(
        container.querySelectorAll<HTMLElement>(
          'a[href], button:not([disabled]), [tabindex]:not([tabindex="-1"])',
        ),
      );
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      if (first === undefined || last === undefined) return;
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [menuOpen]);

  const crumbs = breadcrumbs(location.pathname);
  const live = LIVE_COPY[liveState];
  const groups = NAV_GROUPS.map((group) => ({
    ...group,
    entries: group.entries.filter((entry) =>
      entry.permissions.some((permission) => can(permission)),
    ),
  })).filter((group) => group.entries.length > 0);
  const serverHealthy = health.data?.status === "ok";

  const sidebar = (
    <div className="flex h-full flex-col px-3.5 py-5">
      <div className="flex items-center gap-3 px-2.5 pb-6">
        <BrandMark className="size-10" />
        <div className="min-w-0 flex-1">
          <span className="type-title block text-[19px] leading-none text-text">KRIDA</span>
          <span className="mt-1.5 block text-[11px] font-medium leading-none text-muted">
            Venue operations
          </span>
        </div>
      </div>

      <nav aria-label="Main" className="flex flex-1 flex-col gap-5 overflow-y-auto">
        {groups.map((group) => (
          <div key={group.label}>
            <p className="mb-1.5 px-3 text-[10.5px] font-semibold text-muted">{group.label}</p>
            <div className="flex flex-col gap-0.5">
              {group.entries.map((entry) => {
                const Icon = entry.icon;
                return (
                  <NavLink
                    key={entry.to}
                    to={entry.to}
                    end={entry.end}
                    onClick={closeOnNavigate}
                    className={({ isActive }) =>
                      cn(
                        "group relative flex items-center gap-2.5 rounded-lg px-3 py-2 text-[13px] transition-[background-color,color,box-shadow] duration-150",
                        "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus",
                        isActive
                          ? "bg-accent-soft font-semibold text-accent ring-1 ring-inset ring-accent/20"
                          : "font-medium text-muted hover:bg-surface-2/70 hover:text-text",
                      )
                    }
                  >
                    {({ isActive }) => (
                      <>
                        {isActive && <span className="nav-indicator" aria-hidden="true" />}
                        <Icon
                          className={cn(
                            "size-4 shrink-0 transition-colors",
                            isActive ? "text-accent" : "text-muted/75 group-hover:text-text",
                          )}
                          aria-hidden="true"
                        />
                        {entry.label}
                      </>
                    )}
                  </NavLink>
                );
              })}
            </div>
          </div>
        ))}
      </nav>

      <div className="panel-inset mt-5 px-3 py-3">
        <div className="flex items-center justify-between gap-2">
          <span className="flex items-center gap-2 text-xs font-semibold text-text">
            <span
              className={cn(
                "size-2 rounded-full",
                serverHealthy ? "status-dot-online bg-success" : "bg-muted/50",
              )}
              aria-hidden="true"
            />
            Venue server
          </span>
          <span className="numeric rounded-md border border-border bg-surface px-1.5 py-0.5 text-[10.5px] font-medium text-text">
            {health.data !== undefined ? `v${health.data.version}` : "Offline"}
          </span>
        </div>
        <dl className="mt-2.5 grid grid-cols-2 gap-2 border-t border-border/70 pt-2.5 text-[11px]">
          <div>
            <dt className="text-muted">Protocol</dt>
            <dd className="numeric mt-0.5 font-medium text-text">
              {health.data !== undefined ? health.data.protocol_version : "-"}
            </dd>
          </div>
          <div className="text-right">
            <dt className="text-muted">Scope</dt>
            <dd className="mt-0.5 inline-flex items-center gap-1.5 font-semibold text-success">
              <span className="size-1.5 rounded-full bg-current" aria-hidden="true" />
              LAN only
            </dd>
          </div>
        </dl>
      </div>
    </div>
  );

  return (
    <div className="min-h-screen bg-bg text-text">
      <div className="top-progress" data-active={fetching > 0} aria-hidden="true">
        {fetching > 0 && <span />}
      </div>
      <a
        href="#main"
        className="sr-only rounded-lg bg-accent px-3 py-2 text-sm font-semibold text-accent-text focus:not-sr-only focus:fixed focus:left-3 focus:top-3 focus:z-[60]"
      >
        Skip to content
      </a>

      {/* Desktop sidebar: a solid control rail with a hairline edge. */}
      <aside className="shell-sidebar fixed inset-y-0 left-0 z-30 hidden w-[236px] border-r border-border bg-surface md:block">
        {sidebar}
      </aside>

      {/* Mobile drawer */}
      {menuOpen && (
        <div className="fixed inset-0 z-40 md:hidden">
          <button
            type="button"
            tabIndex={-1}
            className="drawer-overlay absolute inset-0 bg-black/65 backdrop-blur-[2px]"
            aria-label="Close navigation"
            onClick={dismissDrawer}
          />
          <div
            ref={drawer}
            id="mobile-navigation"
            role="dialog"
            aria-modal="true"
            aria-label="Navigation"
            className="drawer-panel absolute inset-y-0 left-0 w-72 overflow-hidden border-r border-border bg-surface shadow-2xl"
          >
            <div className="absolute right-2 top-3 z-10">
              <Button
                ref={drawerClose}
                variant="ghost"
                size="sm"
                onClick={dismissDrawer}
                aria-label="Close navigation"
              >
                <X className="size-4" aria-hidden="true" />
              </Button>
            </div>
            {sidebar}
          </div>
        </div>
      )}

      <div className="relative md:pl-[236px]">
        <header className="shell-topbar sticky top-0 z-20 border-b border-border bg-bg/90 backdrop-blur-md">
          <div className="flex h-14 items-center gap-3 px-4 lg:px-10">
            <Button
              ref={menuButton}
              variant="ghost"
              size="sm"
              className="md:hidden"
              onClick={() => setMenuOpen(true)}
              aria-label="Open navigation"
              aria-expanded={menuOpen}
              aria-controls="mobile-navigation"
            >
              <MenuIcon className="size-4" aria-hidden="true" />
            </Button>

            <nav aria-label="Breadcrumb" className="min-w-0">
              <ol className="flex items-center gap-2 text-[12.5px] text-muted">
                {crumbs.map((crumb, index) => (
                  <li key={`${crumb}-${index}`} className="flex items-center gap-2">
                    {index > 0 && (
                      <span aria-hidden="true" className="text-border-strong">
                        /
                      </span>
                    )}
                    <span
                      className={cn(
                        "truncate",
                        index === crumbs.length - 1 && "font-semibold text-text",
                      )}
                      aria-current={index === crumbs.length - 1 ? "page" : undefined}
                    >
                      {crumb}
                    </span>
                  </li>
                ))}
              </ol>
            </nav>

            <div className="ml-auto flex items-center gap-1.5 sm:gap-2">
              <VenueClock />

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
                  variant="secondary"
                  size="sm"
                  className="w-8 px-0"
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
                  trigger={
                    <Button variant="secondary" size="sm" className="gap-2 pl-1 pr-2.5">
                      <span className="brand-tile grid size-6 place-items-center rounded-md text-[11px] font-bold">
                        {session.user.display_name.slice(0, 1)}
                      </span>
                      <span className="hidden max-w-32 truncate font-medium sm:inline">
                        {session.user.display_name}
                      </span>
                      <span className="sr-only">Account menu</span>
                    </Button>
                  }
                >
                  <div className="px-2.5 pb-1.5 pt-1">
                    <p className="truncate text-xs font-semibold text-text">
                      {session.user.display_name}
                    </p>
                    <p className="mt-0.5 truncate text-[11px] text-muted">{session.user.email}</p>
                  </div>
                  <MenuLabel>{session.user.role}</MenuLabel>
                  <MenuSeparator />
                  <MenuItem onSelect={() => setPasswordOpen(true)}>
                    <KeyRound className="size-3.5" aria-hidden="true" />
                    Change password
                  </MenuItem>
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

        <main
          id="main"
          className="relative mx-auto w-full max-w-[1440px] px-4 py-6 lg:px-10 lg:py-8"
        >
          <div key={location.pathname} className="page-enter">
            {children}
          </div>
        </main>
      </div>

      {passwordOpen && (
        <ChangePasswordDialog
          onOpenChange={(open) => {
            if (!open) setPasswordOpen(false);
          }}
        />
      )}
    </div>
  );
}
