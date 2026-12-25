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
import { useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import { useLocation, useNavigate } from "react-router";
import { Link } from "react-router";
import { useIsFetching, useQuery } from "@tanstack/react-query";
import {
  Glass,
  Menu,
  Progress,
  ScrollArea,
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarInset,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarProvider,
  TabBar,
} from "glisse";

import { api } from "../../lib/api/client";
import type { Permission } from "../../lib/api/schemas";
import { cn } from "../../lib/cn";
import { formatRelative, shortId } from "../../lib/format";
import { useAuth } from "../../app/auth";
import { queryKeys } from "../../app/query";
import { useTheme } from "../../app/theme";
import { useLive } from "../../app/live";
import { BrandMark } from "../Brand";
import { GlassBackdrop } from "../GlassBackdrop";
import { ChangePasswordDialog } from "../administration/ChangePasswordDialog";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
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

function entryIsActive(pathname: string, entry: NavEntry): boolean {
  if (entry.end === true) return pathname === entry.to;
  return pathname === entry.to || pathname.startsWith(`${entry.to}/`);
}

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
      className="numeric hidden items-center gap-1.5 rounded-full border border-border/60 bg-surface/50 px-3 py-1.5 text-[11px] font-medium text-text backdrop-blur-xl xl:inline-flex"
    >
      <Clock3 className="size-3.5 text-accent" aria-hidden="true" />
      {time}
    </time>
  );
}

/** The glass sidebar panel shared by the desktop layout and the mobile drawer. */
function SidebarPanel({
  groups,
  pathname,
  onNavigate,
  serverHealthy,
  version,
  protocol,
  desktop = false,
}: {
  groups: NavGroup[];
  pathname: string;
  onNavigate?: () => void;
  serverHealthy: boolean;
  version: string | undefined;
  protocol: number | undefined;
  desktop?: boolean;
}) {
  return (
    <Sidebar
      collapsible="none"
      className={cn("h-full", desktop && "krida-desktop-sidebar")}
    >
      <SidebarHeader>
        <div className="flex items-center gap-3 px-2 pb-1 pt-1">
          <BrandMark className="size-10" />
          <div className="min-w-0 flex-1">
            <span className="type-title block text-[19px] leading-none text-text">KRIDA</span>
            <span className="mt-1.5 block text-[11px] font-medium leading-none text-muted">
              Venue operations
            </span>
          </div>
        </div>
      </SidebarHeader>

      <SidebarContent>
        <ScrollArea className="min-h-0 flex-1">
          <nav aria-label="Main">
            {groups.map((group) => (
              <SidebarGroup key={group.label}>
                <SidebarGroupLabel>{group.label}</SidebarGroupLabel>
                <SidebarGroupContent>
                  <SidebarMenu>
                    {group.entries.map((entry) => {
                      const Icon = entry.icon;
                      return (
                        <SidebarMenuItem key={entry.to}>
                          <SidebarMenuButton
                            isActive={entryIsActive(pathname, entry)}
                            render={
                              <Link
                                to={entry.to}
                                onClick={onNavigate}
                                aria-current={
                                  entryIsActive(pathname, entry) ? "page" : undefined
                                }
                              />
                            }
                          >
                            <Icon className="size-4 shrink-0" aria-hidden="true" />
                            <span>{entry.label}</span>
                          </SidebarMenuButton>
                        </SidebarMenuItem>
                      );
                    })}
                  </SidebarMenu>
                </SidebarGroupContent>
              </SidebarGroup>
            ))}
          </nav>
        </ScrollArea>
      </SidebarContent>

      <SidebarFooter>
        <div className="mx-2 mb-2 rounded-xl border border-border/60 bg-surface/45 px-3 py-3 backdrop-blur-xl">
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
            <span className="numeric rounded-full border border-border/60 bg-surface/60 px-2 py-0.5 text-[10.5px] font-medium text-text">
              {version !== undefined ? `v${version}` : "Offline"}
            </span>
          </div>
          <dl className="mt-2.5 grid grid-cols-2 gap-2 border-t border-border/60 pt-2.5 text-[11px]">
            <div>
              <dt className="text-muted">Protocol</dt>
              <dd className="numeric mt-0.5 font-medium text-text">
                {protocol !== undefined ? protocol : "-"}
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
      </SidebarFooter>
    </Sidebar>
  );
}

/** The application frame: glass sidebar, top bar and the routed screen. */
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

  return (
    <div className="relative isolate min-h-screen text-text">
      <GlassBackdrop />
      <div className="top-progress" data-active={fetching > 0} aria-hidden="true">
        {fetching > 0 && <Progress aria-label="Refreshing data" aria-hidden="true" />}
      </div>
      <a
        href="#main"
        className="sr-only rounded-lg bg-accent px-3 py-2 text-sm font-semibold text-accent-text focus:not-sr-only focus:fixed focus:left-3 focus:top-3 focus:z-[60]"
      >
        Skip to content
      </a>

      <SidebarProvider
        breakpoint={0}
        shortcut={false}
        defaultOpen
        className="krida-shell relative z-10 min-h-screen"
      >
        <SidebarPanel
          desktop
          groups={groups}
          pathname={location.pathname}
          serverHealthy={serverHealthy}
          version={version}
          protocol={protocol}
        />

        {/* Mobile drawer: the same sidebar, presented as a modal dialog so
            focus is trapped and Escape closes it. */}
        {menuOpen && (
          <div className="fixed inset-0 z-40 md:hidden">
            <button
              type="button"
              tabIndex={-1}
              className="drawer-overlay absolute inset-0 bg-black/65 backdrop-blur-[2px]"
              aria-label="Close navigation"
              onClick={dismissDrawer}
            />
            <Glass
              ref={drawer}
              id="mobile-navigation"
              role="dialog"
              aria-modal="true"
              aria-label="Navigation"
              className="krida-mobile-drawer drawer-panel overflow-hidden rounded-r-2xl border-r border-border/60"
            >
              <div className="absolute right-2 top-3 z-20">
                <Button
                  ref={drawerClose}
                  variant="ghost"
                  size="icon-sm"
                  onClick={dismissDrawer}
                  aria-label="Close navigation"
                >
                  <X className="size-4" aria-hidden="true" />
                </Button>
              </div>
              <SidebarProvider
                breakpoint={0}
                shortcut={false}
                defaultOpen
                className="h-full min-h-0"
              >
                <SidebarPanel
                  groups={groups}
                  pathname={location.pathname}
                  onNavigate={closeOnNavigate}
                  serverHealthy={serverHealthy}
                  version={version}
                  protocol={protocol}
                />
              </SidebarProvider>
            </Glass>
          </div>
        )}

        {/* Glisse renders SidebarInset as <main>; the routed screen below is a
            plain div carrying the skip-link target so there is one main landmark. */}
        <SidebarInset className="krida-inset min-w-0">
          <header className="shell-topbar sticky top-0 z-20 border-b border-border/50 bg-bg/55 backdrop-blur-2xl">
            <div className="flex h-14 items-center gap-3 px-4 lg:px-10">
              {/* The hidden wrapper is plain DOM: Tailwind's `md:hidden` utility
                  loses to Glisse's unlayered `.lg-button { display: flex }`. */}
              <div className="md:hidden">
                <Button
                  ref={menuButton}
                  variant="ghost"
                  size="icon-sm"
                  onClick={() => setMenuOpen(true)}
                  aria-label="Open navigation"
                  aria-expanded={menuOpen}
                  aria-controls="mobile-navigation"
                >
                  <MenuIcon className="size-4" aria-hidden="true" />
                </Button>
              </div>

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

              <div className="ml-auto flex items-center gap-2 sm:gap-2.5">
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

                <Tooltip label={themeLabel}>
                  <Button
                    variant="secondary"
                    size="icon-sm"
                    onClick={toggleTheme}
                    aria-label={themeLabel}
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
                    aria-label="Account menu"
                    icon={
                      <span className="brand-tile grid size-6 place-items-center rounded-full text-[11px] font-bold">
                        {session.user.display_name.slice(0, 1)}
                      </span>
                    }
                    items={[
                      {
                        label: `${session.user.display_name} - ${session.user.role}`,
                        disabled: true,
                      },
                      "separator",
                      {
                        label: "Change password",
                        icon: <KeyRound className="size-3.5" aria-hidden="true" />,
                        onSelect: () => setPasswordOpen(true),
                      },
                      {
                        label: "Sign out",
                        icon: <LogOut className="size-3.5" aria-hidden="true" />,
                        destructive: true,
                        onSelect: () => {
                          void logout().then(() => navigate("/login", { replace: true }));
                        },
                      },
                    ]}
                  />
                )}
              </div>
            </div>
          </header>

          <div
            id="main"
            tabIndex={-1}
            className="relative mx-auto w-full max-w-[1440px] flex-1 px-4 py-6 outline-none lg:px-10 lg:py-8"
          >
            <div key={location.pathname} className="page-enter">
              {children}
            </div>
          </div>

          {/* Phone-first primary navigation: a floating glass tab bar. */}
          <div className="krida-mobile-tabbar">
            <TabBar
              aria-label="Primary"
              value={activeTab}
              onValueChange={(next) => navigate(next)}
              items={primaryEntries.map((entry) => {
                const Icon = entry.icon;
                return {
                  value: entry.to,
                  label: entry.label,
                  icon: <Icon className="size-4" aria-hidden="true" />,
                };
              })}
            />
          </div>
        </SidebarInset>
      </SidebarProvider>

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
