import { useQuery } from "@tanstack/react-query";
import {
  AlertTriangle,
  ArrowRight,
  Clock,
  LayoutDashboard,
  MonitorCheck,
  MonitorX,
  Package,
  Radio,
  ShieldAlert,
  ShieldCheck,
  Timer,
  Usb,
  Users,
} from "lucide-react";
import { Link, useNavigate } from "react-router";
import { ContextMenu } from "glisse";

import {
  GlassButtonGroup,
  GlassButtonGroupItem,
  GlassButtonGroupSeparator,
} from "../components/liquid-glass/glass-button-group";
import { GlassBadge } from "../components/liquid-glass/glass-badge";
import { GlassCard } from "../components/liquid-glass/glass-card";
import {
  GlassDropdownMenu,
  GlassDropdownMenuContent,
  GlassDropdownMenuItem,
  GlassDropdownMenuSeparator,
  GlassDropdownMenuTrigger,
} from "../components/liquid-glass/glass-dropdown-menu";
import { PageHeader } from "../components/PageHeader";
import { SeverityBadge } from "../components/alerts/badges";
import { Badge, Stat } from "../components/ui/badge";
import { Card, CardHeader } from "../components/ui/panel";
import { CountUp } from "../components/ui/count-up";
import {
  OverviewSkeleton,
  RowsSkeleton,
  StationGridSkeleton,
} from "../components/ui/loading-skeletons";
import { EmptyState, ErrorState } from "../components/ui/states";
import { queryKeys } from "../app/query";
import { api } from "../lib/api/client";
import { formatRelative, plural } from "../lib/format";
import { sessionTiming } from "../lib/session";
import { cn } from "../lib/cn";

const CARD_LINK =
  "inline-flex items-center gap-1 text-xs font-semibold text-accent transition-colors hover:text-accent-strong focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus";

const FLOOR_LEGEND = [
  { label: "Online", dot: "bg-success" },
  { label: "Offline", dot: "bg-border-strong" },
  { label: "Open alert", dot: "bg-warning" },
];

const OVERVIEW_DESCRIPTION =
  "Live state of this venue: how many PCs are reporting, what needs an operator, and what the agents have seen in the last day.";

/** The venue at a glance: what is online, what is open, what just happened. */
export function OverviewPage() {
  const navigate = useNavigate();
  const overview = useQuery({ queryKey: queryKeys.overview, queryFn: api.overview });
  const openAlerts = useQuery({
    queryKey: queryKeys.alerts({ state: "open", limit: 50 }),
    queryFn: () => api.alerts({ state: "open", limit: 50 }),
  });
  const pcs = useQuery({
    queryKey: queryKeys.pcs({ limit: 200 }),
    queryFn: () => api.pcs({ limit: 200 }),
  });
  const activeSessions = useQuery({
    queryKey: queryKeys.sessions({ state: "active", limit: 6 }),
    queryFn: () => api.sessions({ state: "active", limit: 6 }),
  });

  if (overview.isPending) {
    return (
      <>
        <PageHeader title="Overview" description={OVERVIEW_DESCRIPTION} />
        <OverviewSkeleton label="Reading the venue" />
      </>
    );
  }
  if (overview.error !== null && overview.error !== undefined) {
    return <ErrorState error={overview.error} onRetry={() => void overview.refetch()} />;
  }

  const summary = overview.data;
  const alerts = openAlerts.data?.alerts ?? [];
  const fleet = pcs.data?.pcs ?? [];
  const totalPcs = summary.online + summary.offline;
  const onlinePct = totalPcs === 0 ? 0 : Math.round((summary.online / totalPcs) * 100);

  const status = summary.critical_alerts > 0
    ? {
        tone: "critical" as const,
        icon: AlertTriangle,
        title: `${plural(summary.critical_alerts, "critical alert")} ${
          summary.critical_alerts === 1 ? "is" : "are"
        } unresolved`,
        copy: "Open a critical alert to review the evidence, acknowledge it or resolve it with a reason.",
      }
    : summary.open_alerts > 0
      ? {
          tone: "warning" as const,
          icon: ShieldAlert,
          title: `${plural(summary.open_alerts, "open alert")} waiting for review`,
          copy: "Work the queue: review the evidence, acknowledge what is handled, then resolve with a reason.",
        }
      : {
          tone: "success" as const,
          icon: ShieldCheck,
          title: "Floor is quiet",
          copy:
            totalPcs === 0
              ? "No PC has enrolled yet. Issue an enrolment token from Settings and install the agent."
              : "Every reporting PC is accounted for and there are no open alerts to work.",
        };
  const StatusIcon = status.icon;
  const statusTone =
    status.tone === "critical"
      ? "border-critical/30 bg-critical-soft text-critical"
      : status.tone === "warning"
        ? "border-warning/30 bg-warning-soft text-warning"
        : "border-success/30 bg-success-soft text-success";
  const statusRail =
    status.tone === "critical"
      ? "bg-critical"
      : status.tone === "warning"
        ? "bg-warning"
        : "bg-success";
  const sessions = activeSessions.data?.sessions ?? [];

  return (
    <>
      <PageHeader title="Overview" description={OVERVIEW_DESCRIPTION} />

      <GlassCard className="reveal reveal-delay-1 relative mb-5 overflow-hidden rounded-3xl">
        <span className={cn("absolute inset-y-0 left-0 w-1", statusRail)} aria-hidden="true" />
        <div className="grid gap-6 px-5 py-5 pl-6 sm:px-7 sm:py-6 lg:grid-cols-[minmax(0,1fr)_300px] lg:items-center lg:gap-8">
          <div className="flex min-w-0 items-start gap-4">
            <span
              className={cn(
                "mt-0.5 hidden size-12 shrink-0 place-items-center rounded-xl border sm:grid",
                statusTone,
              )}
              aria-hidden="true"
            >
              <StatusIcon className="size-5" />
            </span>
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-2">
                <span
                  className={cn(
                    "inline-flex items-center gap-2 rounded-full border px-2.5 py-1 text-[11px] font-semibold leading-none",
                    statusTone,
                  )}
                >
                  <StatusIcon className="size-3.5 sm:hidden" aria-hidden="true" />
                  {status.tone === "critical"
                    ? "Critical"
                    : status.tone === "warning"
                      ? "Needs review"
                      : "All clear"}
                </span>
                <GlassBadge
                  className="bg-accent text-accent-text"
                  dotColor="currentColor"
                  speed={0.25}
                >
                  Live
                </GlassBadge>
              </div>
              <h2 className="type-display mt-3 text-balance text-[28px] text-text sm:text-[34px]">
                {status.title}
              </h2>
              <p className="mt-2 max-w-xl text-[13.5px] leading-relaxed text-muted">
                {status.copy}
              </p>

              <div className="mt-5 flex flex-wrap items-center gap-3">
                <GlassButtonGroup
                  aria-label="Overview actions"
                  size="md"
                  className="max-sm:!flex-col max-sm:!items-stretch max-sm:!rounded-[20px]"
                >
                  <GlassButtonGroupItem asChild className="font-semibold text-accent">
                    <Link to="/alerts">
                      <ShieldAlert className="size-4" aria-hidden="true" />
                      Open alert queue
                      <ArrowRight className="size-4" aria-hidden="true" />
                    </Link>
                  </GlassButtonGroupItem>
                  <GlassButtonGroupSeparator className="max-sm:!hidden" />
                  <GlassButtonGroupItem asChild>
                    <Link to="/sessions">
                      <Timer className="size-4" aria-hidden="true" />
                      Sessions board
                    </Link>
                  </GlassButtonGroupItem>
                </GlassButtonGroup>
              </div>
            </div>
          </div>

          <div className="panel-inset w-full px-5 py-4">
            <div className="flex items-baseline justify-between gap-3">
              <p className="text-xs font-semibold text-muted">Fleet availability</p>
              <p className="type-stat text-[38px] text-text">
                <CountUp value={onlinePct} />
                <span className="ml-0.5 text-base font-medium text-muted">%</span>
              </p>
            </div>
            <div
              className="level-meter mt-3 text-success"
              role="img"
              aria-label={`${onlinePct}% of enrolled PCs online`}
            >
              <span className="level-meter-fill" style={{ width: `${onlinePct}%` }} />
            </div>
            <div className="mt-3 flex items-baseline justify-between gap-2 text-xs">
              <span className="text-muted">
                <span className="numeric font-semibold text-text">{summary.online}</span> of{" "}
                {totalPcs} online
              </span>
              <span className={cn(summary.offline > 0 ? "font-medium text-warning" : "text-muted")}>
                {plural(summary.offline, "PC")} offline
              </span>
            </div>
            <p className="mt-3 border-t border-border/70 pt-2.5 text-[11.5px] leading-relaxed text-muted">
              {plural(summary.devices_present, "peripheral")} present across the floor
            </p>
          </div>
        </div>
      </GlassCard>

      <div className="stagger panel mb-5 grid grid-cols-2 divide-x divide-y divide-border overflow-hidden sm:grid-cols-3 xl:grid-cols-6 xl:divide-y-0">
        <Stat
          label="Online"
          value={summary.online}
          hint={`of ${totalPcs} enrolled`}
          tone="success"
          icon={<MonitorCheck className="size-4 text-success" aria-hidden="true" />}
        />
        <Stat
          label="Offline"
          value={summary.offline}
          hint={plural(summary.offline, "PC")}
          tone={summary.offline > 0 ? "warning" : "neutral"}
          icon={
            <MonitorX
              className={cn("size-4", summary.offline > 0 ? "text-warning" : "text-muted")}
              aria-hidden="true"
            />
          }
        />
        <Stat
          label="Peripherals"
          value={summary.devices_present}
          hint="present now"
          icon={<Usb className="size-4 text-muted" aria-hidden="true" />}
        />
        <Stat
          label="Open alerts"
          value={summary.open_alerts}
          hint="awaiting action"
          tone={summary.open_alerts > 0 ? "warning" : "success"}
          icon={
            <ShieldAlert
              className={cn("size-4", summary.open_alerts > 0 ? "text-warning" : "text-success")}
              aria-hidden="true"
            />
          }
        />
        <Stat
          label="Critical"
          value={summary.critical_alerts}
          hint="unresolved and critical"
          tone={summary.critical_alerts > 0 ? "critical" : "success"}
          icon={
            <AlertTriangle
              className={cn(
                "size-4",
                summary.critical_alerts > 0 ? "text-critical" : "text-success",
              )}
              aria-hidden="true"
            />
          }
        />
        <Stat
          label="Events 24 h"
          value={summary.events_24h}
          hint="reported by agents"
          icon={<Radio className="size-4 text-muted" aria-hidden="true" />}
        />
      </div>

      <Card className="reveal reveal-delay-2 mb-5 overflow-visible">
        <CardHeader
          title="Venue floor"
          description="Every enrolled PC and what its agent is reporting right now."
          actions={
            <div className="flex flex-wrap items-center gap-2.5">
              <Badge tone="success" dot>
                {summary.online} online
              </Badge>
              {summary.open_alerts > 0 && (
                <Badge tone="warning">{summary.open_alerts} open alerts</Badge>
              )}
              <Link to="/pcs" className={CARD_LINK}>
                Fleet
                <ArrowRight className="size-3" aria-hidden="true" />
              </Link>
              <GlassDropdownMenu>
                <GlassDropdownMenuTrigger className="h-8! px-3.5! text-xs!">
                  Jump to
                </GlassDropdownMenuTrigger>
                <GlassDropdownMenuContent align="end">
                  <GlassDropdownMenuItem
                    onSelect={() => {
                      void navigate("/pcs");
                    }}
                  >
                    <LayoutDashboard className="size-4" aria-hidden="true" />
                    Fleet board
                  </GlassDropdownMenuItem>
                  <GlassDropdownMenuItem
                    onSelect={() => {
                      void navigate("/alerts");
                    }}
                  >
                    <ShieldAlert className="size-4" aria-hidden="true" />
                    Alert queue
                  </GlassDropdownMenuItem>
                  <GlassDropdownMenuItem
                    onSelect={() => {
                      void navigate("/sessions");
                    }}
                  >
                    <Users className="size-4" aria-hidden="true" />
                    Sessions board
                  </GlassDropdownMenuItem>
                  <GlassDropdownMenuSeparator />
                  <GlassDropdownMenuItem
                    onSelect={() => {
                      void navigate("/inventory");
                    }}
                  >
                    <Package className="size-4" aria-hidden="true" />
                    Asset register
                  </GlassDropdownMenuItem>
                </GlassDropdownMenuContent>
              </GlassDropdownMenu>
            </div>
          }
        />
        <div className="p-3 sm:p-4">
          {pcs.isPending ? (
            <StationGridSkeleton label="Loading the floor" />
          ) : pcs.error !== null && pcs.error !== undefined ? (
            <ErrorState error={pcs.error} />
          ) : fleet.length === 0 ? (
            <EmptyState
              icon={<MonitorX className="size-5" />}
              title="No PCs enrolled"
              description="Install the agent on a gaming PC and enrol it with a token from Settings."
            />
          ) : (
            <>
              <ul className="stagger grid grid-cols-2 gap-2 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-6">
                {fleet.map((pc) => (
                  <li key={pc.id}>
                    <ContextMenu
                      className="h-full"
                      aria-label={`Actions for ${pc.name}`}
                      items={[
                        {
                          label: "Open PC",
                          onSelect: () => {
                            void navigate(`/pcs/${pc.id}`);
                          },
                        },
                        {
                          label: "View alerts",
                          onSelect: () => {
                            void navigate(`/alerts?pc=${pc.id}`);
                          },
                        },
                      ]}
                    >
                      <Link
                        to={`/pcs/${pc.id}`}
                        className={cn(
                          "group relative flex h-full flex-col justify-between gap-2 overflow-hidden rounded-[10px] border px-3 py-2.5 transition-[border-color,background-color,box-shadow] duration-200 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus",
                          pc.open_alerts > 0
                            ? "border-border bg-surface hover:border-warning/60 hover:bg-warning-soft/15"
                            : pc.status === "online"
                              ? "border-border bg-surface hover:border-accent/50 hover:bg-surface-2/40"
                              : "border-border/70 bg-bg/45 hover:border-border-strong hover:bg-surface-2/30",
                        )}
                      >
                      {pc.open_alerts > 0 && (
                        <span
                          className="absolute inset-y-0 left-0 w-[3px] bg-warning"
                          aria-hidden="true"
                        />
                      )}
                      <span className="flex items-center gap-2">
                        <span
                          className={cn(
                            "size-2 shrink-0 rounded-full",
                            pc.status === "online"
                              ? "status-dot-online bg-success"
                              : "bg-muted/40 ring-1 ring-border-strong/60",
                          )}
                          aria-hidden="true"
                        />
                        <span className="min-w-0 flex-1 truncate text-xs font-semibold text-text transition-colors group-hover:text-accent">
                          {pc.name}
                        </span>
                        {pc.open_alerts > 0 && (
                          <span className="numeric shrink-0 rounded-full bg-warning-soft px-1.5 py-0.5 text-[10px] font-semibold leading-none text-warning ring-1 ring-inset ring-warning/25">
                            {pc.open_alerts} open
                          </span>
                        )}
                      </span>
                      <span className="flex items-center justify-between gap-2 pl-4 text-[11px] text-muted">
                        <span className="truncate">
                          {pc.status === "online"
                            ? plural(pc.devices_present, "device")
                            : "Offline"}
                        </span>
                        {pc.location !== null && pc.location !== undefined && (
                          <span className="max-w-[48%] truncate text-[10.5px] text-muted">
                            {pc.location}
                          </span>
                        )}
                      </span>
                      </Link>
                    </ContextMenu>
                  </li>
                ))}
              </ul>
              <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1.5 border-t border-border/70 px-1 pt-3 text-[11px] text-muted">
                {FLOOR_LEGEND.map((entry) => (
                  <span key={entry.label} className="inline-flex items-center gap-1.5">
                    <span className={cn("size-1.5 rounded-full", entry.dot)} aria-hidden="true" />
                    {entry.label}
                  </span>
                ))}
              </div>
            </>
          )}
        </div>
      </Card>

      <div className="stagger grid gap-4 lg:grid-cols-5">
        <Card className="overflow-hidden lg:col-span-3">
          <CardHeader
            title="Needs attention"
            description="Open alerts, newest first."
            actions={
              <div className="flex items-center gap-3">
                {summary.open_alerts > 0 && (
                  <Badge tone={summary.critical_alerts > 0 ? "critical" : "warning"}>
                    {summary.open_alerts} open
                  </Badge>
                )}
                <Link to="/alerts" className={CARD_LINK}>
                  All alerts
                  <ArrowRight className="size-3" aria-hidden="true" />
                </Link>
              </div>
            }
          />
          <div className="p-2">
            {openAlerts.isPending ? (
              <RowsSkeleton label="Loading alerts" rows={4} />
            ) : openAlerts.error !== null && openAlerts.error !== undefined ? (
              <ErrorState error={openAlerts.error} />
            ) : alerts.length === 0 ? (
              <EmptyState
                icon={<ShieldCheck className="size-5 text-success" />}
                title="Nothing is open"
                description="No peripheral has gone missing and every PC is reporting."
              />
            ) : (
              <ul className="list-stagger divide-y divide-border/70">
                {alerts.slice(0, 6).map((alert) => (
                  <li key={alert.id}>
                    <Link
                      to={`/alerts/${alert.id}`}
                      className="group flex items-start gap-3 rounded-lg px-3 py-3 transition-colors hover:bg-surface-2/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                    >
                      <SeverityBadge severity={alert.severity} />
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-[13px] font-semibold text-text transition-colors group-hover:text-accent">
                          {alert.title ?? alert.kind}
                        </span>
                        <span className="mt-0.5 block truncate text-xs text-muted">
                          {alert.pc_name} · {alert.detail}
                        </span>
                      </span>
                      <span className="flex shrink-0 items-center gap-1 whitespace-nowrap pt-0.5 text-[11px] text-muted">
                        <Clock className="size-3" aria-hidden="true" />
                        {formatRelative(alert.created_at)}
                      </span>
                      <ArrowRight
                        className="mt-1 hidden size-3.5 shrink-0 text-muted opacity-0 transition-all duration-200 group-hover:translate-x-0.5 group-hover:opacity-100 group-focus-visible:opacity-100 sm:block"
                        aria-hidden="true"
                      />
                    </Link>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </Card>

        <Card className="overflow-hidden lg:col-span-2">
          <CardHeader
            title="On the floor now"
            description="Active customer sessions at the desk."
            actions={
              <div className="flex items-center gap-3">
                {activeSessions.data !== undefined && activeSessions.data.active > 0 && (
                  <Badge tone="info">{activeSessions.data.active} active</Badge>
                )}
                <Link to="/sessions" className={CARD_LINK}>
                  Sessions
                  <ArrowRight className="size-3" aria-hidden="true" />
                </Link>
              </div>
            }
          />
          <div className="p-2">
            {activeSessions.isPending ? (
              <RowsSkeleton label="Loading active sessions" rows={3} />
            ) : activeSessions.error !== null && activeSessions.error !== undefined ? (
              <ErrorState error={activeSessions.error} />
            ) : sessions.length === 0 ? (
              <EmptyState
                icon={<Timer className="size-5" />}
                title="No one is on the floor"
                description="Start a session at the front desk and it will appear here."
              />
            ) : (
              <ul className="list-stagger divide-y divide-border/70">
                {sessions.map((session) => {
                  const timing = sessionTiming(session);
                  return (
                    <li key={session.id}>
                      <Link
                        to="/sessions"
                        className="group flex items-center gap-3 rounded-lg px-3 py-3 transition-colors hover:bg-surface-2/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                      >
                        <span className="min-w-0 flex-1">
                          <span className="block truncate text-[13px] font-semibold text-text transition-colors group-hover:text-accent">
                            {session.customer}
                          </span>
                          <span className="mt-0.5 block truncate text-[11.5px] text-muted">
                            {session.pc_name} · started {formatRelative(session.started_at)}
                          </span>
                        </span>
                        <Badge tone={timing.overdue ? "warning" : "neutral"}>
                          {timing.remaining ?? timing.elapsed}
                        </Badge>
                      </Link>
                    </li>
                  );
                })}
              </ul>
            )}
          </div>
        </Card>
      </div>
    </>
  );
}
