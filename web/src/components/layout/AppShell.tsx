import {
  Activity,
  Clock3,
  KeyRound,
  LayoutDashboard,
  LogOut,
  Menu as MenuIcon,
  Monitor,
  Moon,
  MoreHorizontal,
  Package,
  ScrollText,
  ShieldAlert,
  SlidersHorizontal,
  Sun,
  Timer,
  Users,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode, RefObject } from "react";
import { Link, useLocation, useNavigate } from "react-router";
import { useIsFetching, useQuery } from "@tanstack/react-query";

import { api } from "../../lib/api/client";
import type { Permission } from "../../lib/api/schemas";
import { formatRelative } from "../../lib/format";
import { useAuth } from "../../app/auth";
import { queryKeys } from "../../app/query";
import { useTheme } from "../../app/theme";
import { useLive } from "../../app/live";
import { BrandLockup } from "../Brand";
import { GlassBadge } from "../liquid-glass/glass-badge";
import {
  GlassDropdownMenu,
  GlassDropdownMenuContent,
  GlassDropdownMenuItem,
  GlassDropdownMenuSeparator,
  GlassDropdownMenuTrigger,
} from "../liquid-glass/glass-dropdown-menu";
import { GlassLayer } from "../liquid-glass/glass-layer";
import { GlassLens } from "../liquid-glass/glass-lens";
import { ChangePasswordDialog } from "../administration/ChangePasswordDialog";
import { Button } from "../ui/button";
import { Tooltip } from "../ui/app-tooltip";
import { GlobalSearch } from "../search/GlobalSearch";
import { VenueServerCard } from "./VenueServerCard";

interface NavEntry {
  to: string;
  label: string;
  icon: typeof LayoutDashboard;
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
      { to: "/", label: "Overview", icon: LayoutDashboard, permissions: ["view_fleet"], end: true },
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
      { to: "/settings", label: "Settings", icon: SlidersHorizontal, permissions: ["view_fleet"] },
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
    return /^[0-9a-f-]{20,}$/i.test(part) ? `#${part.slice(0, 8)}` : part;
  });
}

const LIVE_COPY = {
  idle: { tone: "neutral", label: "Idle" },
  connecting: { tone: "info", label: "Connecting" },
  open: { tone: "success", label: "Live" },
  reconnecting: { tone: "warning", label: "Reconnecting" },
  closed: { tone: "neutral", label: "Offline" },
} as const;

function entryIsActive(pathname: string, entry: NavEntry): boolean {
  if (entry.end === true) return pathname === entry.to;
  return pathname === entry.to || pathname.startsWith(`${entry.to}/`);
}

/** The desk clock, isolated so its once-per-second tick re-renders one element. */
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
      className="numeric hidden items-center gap-1.5 border-l border-border pl-3 font-mono text-[11px] font-medium tracking-[0.04em] text-muted xl:inline-flex"
    >
      <Clock3 className="size-3.5 text-accent" aria-hidden="true" />
      {time}
    </time>
  );
}

/** Solid navigation rail shared by the desktop sidebar and the mobile drawer. */
function SidebarPanel({
  groups,
  pathname,
  onNavigate,
  serverHealthy,
  version,
  protocol,
  onClose,
  closeRef,
}: {
  groups: NavGroup[];
  pathname: string;
  onNavigate?: () => void;
  serverHealthy: boolean;
  version: string | undefined;
  protocol: number | undefined;
  onClose?: () => void;
  closeRef?: RefObject<HTMLButtonElement | null>;
}) {
  const activeTo =
    groups.flatMap((group) => group.entries).find((entry) => entryIsActive(pathname, entry))
      ?.to ?? null;

  return (
    <>
      <div className="flex h-16 shrink-0 items-center justify-between gap-3 border-b border-border px-4">
        <Link
          to="/"
          onClick={onNavigate}
          className="rounded-full focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
        >
          <BrandLockup />
          <span className="sr-only">— Overview</span>
        </Link>
        {onClose !== undefined && (
          <Button ref={closeRef} variant="ghost" size="icon-sm" onClick={onClose} aria-label="Close navigation">
            <X className="size-4" aria-hidden="true" />
          </Button>
        )}
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-3 py-4">
        <nav
          aria-label="Main"
          data-glass-host=""
          className="shell-nav flex flex-col gap-3"
        >
          {/* The rail is a vertical glass tab bar: the track is glass and the
              selection travels as a liquid lens between entries. */}
          <GlassLayer surface="hybrid" tint={0.3} swell={false} pull={false} />
          <GlassLens value={activeTo} orientation="vertical" surface="hybrid" />
          {groups.map((group, groupIndex) => (
            <div key={group.label}>
              <p className="mb-1.5 flex items-center gap-2 px-2.5 font-mono text-[10px] font-semibold uppercase tracking-[0.16em] text-muted">
                <span className="text-muted">0{groupIndex + 1}</span>
                {group.label}
                <span className="ml-1 h-px flex-1 bg-border" aria-hidden="true" />
              </p>
              <div className="flex flex-col gap-0.5">
                {group.entries.map((entry, entryIndex) => {
                  const Icon = entry.icon;
                  const active = entryIsActive(pathname, entry);
                  return (
                    <Link
                      key={entry.to}
                      to={entry.to}
                      onClick={onNavigate}
                      aria-current={active ? "page" : undefined}
                      data-glass-option=""
                      className="shell-nav-link focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                    >
                      {active && (
                        <span
                          data-glass-highlight=""
                          aria-hidden="true"
                          className="shell-nav-highlight"
                        />
                      )}
                      <Icon className="relative z-10 size-4 shrink-0" aria-hidden="true" />
                      <span className="relative z-10">{entry.label}</span>
                      <span className="shell-nav-index relative z-10" aria-hidden="true">
                        0{groupIndex + 1}.{entryIndex + 1}
                      </span>
                    </Link>
                  );
                })}
              </div>
            </div>
          ))}
        </nav>
      </div>

      <div className="shrink-0 border-t border-border p-3">
        <VenueServerCard
          serverHealthy={serverHealthy}
          version={version}
          protocol={protocol}
        />
      </div>
    </>
  );
}

/** The application frame: solid control rail, utility band and routed screen. */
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

  const dismissDrawer = () => {
    setMenuOpen(false);
    menuButton.current?.focus();
  };

  useEffect(() => {
    if (!menuOpen) return;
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
  const parentGroup = NAV_GROUPS.find((group) =>
    group.entries.some((entry) => entryIsActive(location.pathname, entry)),
  )?.label;
  const trail =
    crumbs.length === 1 && crumbs[0] === "Overview"
      ? ["Monitor", "Overview"]
      : [parentGroup ?? "Venue", ...crumbs];
  const live = LIVE_COPY[liveState];
  const groups = useMemo(
    () =>
      NAV_GROUPS.map((group) => ({
        ...group,
        entries: group.entries.filter((entry) =>
          entry.permissions.some((permission) => can(permission)),
        ),
      })).filter((group) => group.entries.length > 0),
    [can],
  );
  const serverHealthy = health.data?.status === "ok";
  const version = health.data?.version;
  const protocol = health.data?.protocol_version;

  const primaryEntries = groups
    .flatMap((group) => group.entries)
    .filter((entry) => ["/", "/alerts", "/sessions", "/pcs"].includes(entry.to));
  const activeTab =
    primaryEntries.find((entry) => entryIsActive(location.pathname, entry))?.to ?? null;

  const themeLabel = theme === "dark" ? "Switch to light theme" : "Switch to dark theme";
  const liveBadgeClass =
    live.tone === "success"
      ? "border border-success/40 bg-success-soft text-success"
      : live.tone === "warning"
        ? "border border-warning/40 bg-warning-soft text-warning"
        : live.tone === "info"
          ? "border border-info/40 bg-info-soft text-info"
          : "border border-border-strong bg-surface-2 text-muted";
  const liveLabel =
    lastMessageAt === null
      ? `Live channel: ${live.label.toLowerCase()}`
      : `${live.label}. Last update ${formatRelative(lastMessageAt.toISOString())}${
          reconnects > 0 ? `, ${reconnects} reconnects` : ""
        }`;

  return (
    <div className="relative min-h-screen bg-bg text-text">
      <div className="top-progress" data-active={fetching > 0} aria-hidden="true">
        {fetching > 0 && <span />}
      </div>
      <a
        href="#main"
        className="sr-only rounded-[4px] bg-accent px-3 py-2 text-sm font-semibold text-accent-text focus:not-sr-only focus:fixed focus:left-3 focus:top-3 focus:z-[100]"
      >
        Skip to content
      </a>

      {/* Desktop rail */}
      <aside className="shell-sidebar fixed inset-y-0 left-0 z-30 hidden w-[248px] flex-col lg:flex">
        <SidebarPanel
          groups={groups}
          pathname={location.pathname}
          serverHealthy={serverHealthy}
          version={version}
          protocol={protocol}
        />
      </aside>

      {/* Mobile navigation drawer */}
      {menuOpen && (
        <div className="fixed inset-0 z-50 lg:hidden">
          <button
            type="button"
            tabIndex={-1}
            className="drawer-overlay absolute inset-0"
            aria-label="Close navigation"
            onClick={dismissDrawer}
          />
          <div
            ref={drawer}
            id="mobile-navigation"
            role="dialog"
            aria-modal="true"
            aria-label="Navigation"
            className="drawer-panel absolute inset-y-0 left-0 flex w-[min(86vw,324px)] flex-col"
          >
            <SidebarPanel
              groups={groups}
              pathname={location.pathname}
              onNavigate={() => setMenuOpen(false)}
              onClose={dismissDrawer}
              closeRef={drawerClose}
              serverHealthy={serverHealthy}
              version={version}
              protocol={protocol}
            />
          </div>
        </div>
      )}

      <div className="flex min-h-screen min-w-0 flex-col lg:pl-[248px]">
        <header className="shell-topbar sticky top-0 z-20">
          <div className="flex h-16 items-center gap-2 px-3 sm:gap-3 sm:px-5 lg:px-8">
            <Button
              ref={menuButton}
              variant="ghost"
              size="icon"
              className="lg:hidden"
              onClick={() => setMenuOpen(true)}
              aria-label="Open navigation"
              aria-expanded={menuOpen}
              aria-controls="mobile-navigation"
            >
              <MenuIcon className="size-5" aria-hidden="true" />
            </Button>

            <div className="hidden min-w-0 flex-1 items-center sm:flex">
              <nav aria-label="Breadcrumb" className="min-w-0">
                <ol className="flex min-w-0 items-center gap-2 font-mono text-[11px] font-semibold uppercase tracking-[0.12em] text-muted">
                  {trail.map((crumb, index) => (
                    <li key={`${crumb}-${index}`} className="flex min-w-0 items-center gap-2">
                      {index > 0 && (
                        <span aria-hidden="true" className="text-border-strong">
                          /
                        </span>
                      )}
                      <span
                        className={
                          index === trail.length - 1
                            ? "whitespace-nowrap text-text"
                            : "whitespace-nowrap"
                        }
                        aria-current={index === trail.length - 1 ? "page" : undefined}
                      >
                        {crumb}
                      </span>
                    </li>
                  ))}
                </ol>
              </nav>
            </div>
            <div className="min-w-0 flex-1 sm:hidden">
              <span className="type-display block truncate text-[21px] leading-none text-text">
                {crumbs[crumbs.length - 1]}
              </span>
            </div>

            <div className="flex shrink-0 items-center gap-1.5 sm:gap-2">
              <GlobalSearch />

              <VenueClock />

              <Tooltip label={liveLabel}>
                <span tabIndex={0} className="inline-flex rounded-full">
                  <GlassBadge
                    dotColor="currentColor"
                    speed={0}
                    className={`krida-live-badge inline-flex h-8 w-[42px] items-center justify-center rounded-full font-mono text-[10px] font-semibold uppercase tracking-[0.07em] ${liveBadgeClass}`}
                  >
                    {live.label}
                  </GlassBadge>
                </span>
              </Tooltip>

              <Tooltip label={themeLabel}>
                <Button
                  variant="secondary"
                  size="icon"
                  onClick={(event) => {
                    const box = event.currentTarget.getBoundingClientRect();
                    toggleTheme({
                      x: box.left + box.width / 2,
                      y: box.top + box.height / 2,
                    });
                  }}
                  aria-label={themeLabel}
                  className="size-9 lg:size-10"
                >
                  {theme === "dark" ? (
                    <Sun className="theme-toggle-icon size-4" aria-hidden="true" />
                  ) : (
                    <Moon className="theme-toggle-icon size-4" aria-hidden="true" />
                  )}
                </Button>
              </Tooltip>

              {session !== null && (
                <GlassDropdownMenu>
                  <GlassDropdownMenuTrigger
                    aria-label={`Account menu — ${session.user.display_name}`}
                    className="!size-9 !px-0 !text-[17px] !font-bold !leading-none lg:!size-10"
                  >
                    {session.user.display_name.slice(0, 1).toUpperCase()}
                  </GlassDropdownMenuTrigger>
                  <GlassDropdownMenuContent align="end" className="w-64">
                    <div
                      data-glass-item=""
                      className="truncate px-3.5 pb-1.5 pt-2"
                    >
                      <span className="block truncate text-[13px] font-semibold">
                        {session.user.display_name}
                      </span>
                      <span className="mt-0.5 block truncate font-mono text-[10px] uppercase tracking-[0.1em] opacity-60">
                        {session.user.role} · {session.user.email}
                      </span>
                    </div>
                    <GlassDropdownMenuSeparator />
                    <GlassDropdownMenuItem onSelect={() => setPasswordOpen(true)}>
                      <KeyRound className="size-4" aria-hidden="true" />
                      Change password
                    </GlassDropdownMenuItem>
                    <GlassDropdownMenuItem
                      destructive
                      onSelect={() => {
                        void logout().then(() => navigate("/login", { replace: true }));
                      }}
                    >
                      <LogOut className="size-4" aria-hidden="true" />
                      Sign out
                    </GlassDropdownMenuItem>
                  </GlassDropdownMenuContent>
                </GlassDropdownMenu>
              )}
            </div>
          </div>
        </header>

        <main id="main" tabIndex={-1} className="shell-main min-w-0 flex-1 outline-none">
          <div className="mx-auto w-full max-w-[1480px] px-4 py-5 sm:px-6 sm:py-6 lg:px-8 lg:py-8">
            <div key={location.pathname} className="page-enter">
              {children}
            </div>
          </div>
        </main>
      </div>

      {/* Mobile / tablet primary dock: a floating Liquid Glass tab bar. The
          same DOM also carries the role=tablist contract on desktop so keyboard
          and test semantics never depend on CSS. */}
      <nav className="mobile-dock" aria-label="Primary mobile">
        <div
          role="tablist"
          aria-label="Primary"
          data-glass-host=""
          className="mobile-dock-track"
        >
          <GlassLayer surface="hybrid" tint={0.3} swell={false} pull={false} />
          <GlassLens
            value={menuOpen ? "more" : activeTab}
            orientation="horizontal"
            surface="hybrid"
          />
          {primaryEntries.map((entry) => {
            const Icon = entry.icon;
            const selected = activeTab === entry.to;
            return (
              <button
                key={entry.to}
                type="button"
                role="tab"
                aria-selected={selected}
                tabIndex={selected ? 0 : -1}
                onClick={() => navigate(entry.to)}
                className="mobile-dock-tab focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-focus"
              >
                {selected && (
                  <span
                    data-glass-highlight=""
                    aria-hidden="true"
                    className="mobile-dock-highlight"
                  />
                )}
                <Icon className="relative z-10 size-[18px]" aria-hidden="true" />
                <span className="relative z-10">{entry.label}</span>
              </button>
            );
          })}
          <button
            type="button"
            role="tab"
            aria-selected={menuOpen}
            tabIndex={menuOpen ? 0 : -1}
            onClick={() => setMenuOpen(true)}
            className="mobile-dock-tab focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-focus"
          >
            {menuOpen && (
              <span
                data-glass-highlight=""
                aria-hidden="true"
                className="mobile-dock-highlight"
              />
            )}
            <MoreHorizontal className="relative z-10 size-[18px]" aria-hidden="true" />
            <span className="relative z-10">More</span>
          </button>
        </div>
      </nav>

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
