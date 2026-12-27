import { useQuery } from "@tanstack/react-query";
import {
  AlertTriangle,
  ArrowRight,
  ArrowUpRight,
  Clock3,
  LayoutDashboard,
  Monitor,
  MonitorCheck,
  MonitorX,
  Package,
  Radio,
  ShieldAlert,
  ShieldCheck,
  Timer,
  Usb,
} from "lucide-react";
import { Link, useNavigate } from "react-router";

import { PageHeader } from "../components/PageHeader";
import { SeverityBadge } from "../components/alerts/badges";
import { GlassButtonGroup, GlassButtonGroupItem, GlassButtonGroupSeparator } from "../components/liquid-glass/glass-button-group";
import { GlassCard } from "../components/liquid-glass/glass-card";
import {
  GlassDropdownMenu,
  GlassDropdownMenuContent,
  GlassDropdownMenuItem,
  GlassDropdownMenuSeparator,
  GlassDropdownMenuTrigger,
} from "../components/liquid-glass/glass-dropdown-menu";
import { Badge, Stat } from "../components/ui/badge";
import { CountUp } from "../components/ui/count-up";
import { LinkButton } from "../components/ui/link-button";
import { OverviewSkeleton, RowsSkeleton } from "../components/ui/loading-skeletons";
import { Card, CardHeader } from "../components/ui/panel";
import { EmptyState, ErrorState } from "../components/ui/states";
import { queryKeys } from "../app/query";
import { api } from "../lib/api/client";
import type { PcSummary } from "../lib/api/schemas";
import { formatRelative, plural } from "../lib/format";
import { sessionTiming } from "../lib/session";
import { cn } from "../lib/cn";

const OVERVIEW_DESCRIPTION =
  "Live state of this venue: how many PCs are reporting, what needs an operator, and what the agents have seen in the last day.";

const MARQUEE = [
  "Night Broadcast",
  "Venue status live",
  "Floor map",
  "Open queue",
  "Active sessions",
  "Agent events 24h",
];

const FLOOR_LEGEND = [
  { label: "Online", swatch: "bg-success" },
  { label: "In session", swatch: "bg-highlight" },
  { label: "Alert", swatch: "bg-warning" },
  { label: "Offline", swatch: "bg-border-strong" },
];

type FloorState = "online" | "session" | "alert" | "offline";

function floorState(pc: PcSummary, inSession: boolean): FloorState {
  if (pc.open_alerts > 0) return "alert";
  if (pc.status === "online") return inSession ? "session" : "online";
  return "offline";
}

const STATE_LABEL: Record<FloorState, string> = {
  online: "Online",
  session: "In session",
  alert: "Alert",
  offline: "Offline",
};

function stationNumber(index: number): string {
  return String(index + 1).padStart(2, "0");
}

/** The venue at a glance: a broadcast status board, telemetry strip and floor map. */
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
        <PageHeader index="01 / Monitor" title="Overview" description={OVERVIEW_DESCRIPTION} />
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
  const sessions = activeSessions.data?.sessions ?? [];
  const totalPcs = summary.online + summary.offline;
  const onlinePct = totalPcs === 0 ? 0 : Math.round((summary.online / totalPcs) * 100);
  const needsReview = Math.max(0, summary.open_alerts - summary.critical_alerts);
  const sessionPcIds = new Set(sessions.map((session) => session.pc_id));
  const quietPcs = fleet.filter((pc) => pc.status === "online" && pc.open_alerts === 0).length;

  const status =
    summary.critical_alerts > 0
      ? {
          tone: "critical" as const,
          word: "Critical",
          icon: AlertTriangle,
          title: `${plural(summary.critical_alerts, "critical alert")} ${
            summary.critical_alerts === 1 ? "is" : "are"
          } unresolved`,
          copy: "Open a critical alert to review the evidence, acknowledge it or resolve it with a reason.",
        }
      : summary.open_alerts > 0
        ? {
            tone: "warning" as const,
            word: "Needs review",
            icon: ShieldAlert,
            title: `${plural(summary.open_alerts, "open alert")} waiting for review`,
            copy: "Work the queue: review the evidence, acknowledge what is handled, then resolve with a reason.",
          }
        : {
            tone: "success" as const,
            word: "All quiet",
            icon: ShieldCheck,
            title: "Floor is quiet",
            copy:
              totalPcs === 0
                ? "No PC has enrolled yet. Issue an enrolment token from Administration and install the agent."
                : "Every reporting PC is accounted for and there are no open alerts to work.",
          };
  const StatusIcon = status.icon;
  const statusTone =
    status.tone === "critical"
      ? "border-critical/45 bg-critical-soft/60 text-critical"
      : status.tone === "warning"
        ? "border-warning/45 bg-warning-soft/60 text-warning"
        : "border-success/45 bg-success-soft/60 text-success";
  const statusRail =
    status.tone === "critical"
      ? "bg-critical"
      : status.tone === "warning"
        ? "bg-warning"
        : "bg-success";

  const zones = new Map<string, Array<{ pc: PcSummary; index: number }>>();
  fleet.forEach((pc, index) => {
    const zone = pc.location ?? "Unassigned floor";
    const list = zones.get(zone) ?? [];
    list.push({ pc, index });
    zones.set(zone, list);
  });

  return (
    <>
      <PageHeader
        index="01 / Monitor"
        title="Overview"
        description={OVERVIEW_DESCRIPTION}
        actions={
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
        }
      />

      {/* Signature board -------------------------------------------------- */}
      <GlassCard
        material="clear"
        role="region"
        aria-label="Venue status board"
        className="glass-board board-shell reveal reveal-delay-1 mb-5"
      >
        <div className="board-marquee" aria-hidden="true">
          {[0, 1].map((copy) => (
            <div key={copy} className="board-marquee-track">
              {MARQUEE.map((item) => (
                <span key={`${copy}-${item}`} className="flex items-center gap-2">
                  <span className="size-1.5 bg-on-highlight" />
                  {item}
                </span>
              ))}
            </div>
          ))}
        </div>

        <div className="grid lg:grid-cols-[minmax(0,1fr)_minmax(300px,360px)]">
          <div className="flex min-w-0">
            <span className={cn("board-status-rail", statusRail)} aria-hidden="true" />
            <div className="min-w-0 flex-1 px-4 py-5 sm:px-7 sm:py-7">
              <div className="flex flex-wrap items-center gap-2.5">
                <span
                  className={cn(
                    "inline-flex items-center gap-1.5 rounded-[3px] border px-2 py-1 font-mono text-[10px] font-semibold uppercase tracking-[0.12em]",
                    statusTone,
                  )}
                >
                  <StatusIcon className="size-3.5" aria-hidden="true" />
                  Venue status
                </span>
                <span className="font-mono text-[10px] font-semibold uppercase tracking-[0.14em] text-muted">
                  Live from the venue server
                </span>
              </div>

              <p
                className={cn(
                  "type-display mt-4 text-[clamp(3.75rem,8vw,7.25rem)] leading-[0.8]",
                  status.tone === "critical"
                    ? "text-critical"
                    : status.tone === "warning"
                      ? "text-warning"
                      : "text-success",
                )}
              >
                {status.word}
              </p>
              <h2 className="mt-4 max-w-2xl text-balance text-[18px] font-semibold leading-snug text-text sm:text-[21px]">
                {status.title}
              </h2>
              <p className="mt-1.5 max-w-xl text-[13px] leading-relaxed text-muted">
                {status.copy}
              </p>

              <dl className="mt-6 grid max-w-xl grid-cols-3 border-t border-border pt-4">
                <div className="border-r border-border pr-3">
                  <dt className="font-mono text-[9.5px] font-semibold uppercase tracking-[0.12em] text-muted">
                    Critical
                  </dt>
                  <dd className="type-stat mt-1.5 text-[34px] text-critical">
                    {summary.critical_alerts}
                  </dd>
                </div>
                <div className="border-r border-border px-3">
                  <dt className="font-mono text-[9.5px] font-semibold uppercase tracking-[0.12em] text-muted">
                    Needs review
                  </dt>
                  <dd className="type-stat mt-1.5 text-[34px] text-warning">{needsReview}</dd>
                </div>
                <div className="pl-3">
                  <dt className="font-mono text-[9.5px] font-semibold uppercase tracking-[0.12em] text-muted">
                    Quiet PCs
                  </dt>
                  <dd className="type-stat mt-1.5 text-[34px] text-text">{quietPcs}</dd>
                </div>
              </dl>
            </div>
          </div>

          <div className="flex flex-col justify-between gap-5 border-t border-border bg-bg/60 px-4 py-5 sm:px-6 sm:py-7 lg:border-l lg:border-t-0">
            <div>
              <div className="flex items-start justify-between gap-3">
                <div>
                  <p className="font-mono text-[10px] font-semibold uppercase tracking-[0.14em] text-muted">
                    Fleet availability
                  </p>
                  <p className="mt-2 flex items-end gap-1.5 text-text">
                    <span className="type-stat text-[84px] leading-[0.8]">
                      <CountUp value={onlinePct} />
                    </span>
                    <span className="pb-1 font-mono text-sm font-semibold text-muted">%</span>
                  </p>
                </div>
                <span className="grid size-11 shrink-0 place-items-center rounded-[5px] border border-border bg-surface text-accent">
                  <MonitorCheck className="size-5" aria-hidden="true" />
                </span>
              </div>

              <div
                className="level-meter mt-5 text-success"
                role="img"
                aria-label={`${onlinePct}% of enrolled PCs online`}
              >
                <span className="level-meter-fill" style={{ width: `${onlinePct}%` }} />
              </div>
              <div className="mt-3 flex items-baseline justify-between gap-2 font-mono text-[10.5px] uppercase tracking-[0.06em]">
                <span className="text-muted">
                  <span className="numeric font-semibold text-text">{summary.online}</span> of{" "}
                  {totalPcs} reporting
                </span>
                <span className={cn(summary.offline > 0 ? "font-semibold text-warning" : "text-muted")}>
                  {summary.offline} offline
                </span>
              </div>
            </div>

            <dl className="grid grid-cols-2 gap-3 border-t border-border pt-4">
              <div>
                <dt className="font-mono text-[9.5px] font-semibold uppercase tracking-[0.12em] text-muted">
                  Peripherals present
                </dt>
                <dd className="type-stat mt-1.5 text-[32px] text-text">{summary.devices_present}</dd>
              </div>
              <div>
                <dt className="font-mono text-[9.5px] font-semibold uppercase tracking-[0.12em] text-muted">
                  Open alerts
                </dt>
                <dd
                  className={cn(
                    "type-stat mt-1.5 text-[32px]",
                    summary.open_alerts > 0 ? "text-warning" : "text-text",
                  )}
                >
                  {summary.open_alerts}
                </dd>
              </div>
            </dl>
          </div>
        </div>
      </GlassCard>

      {/* Telemetry strip --------------------------------------------------- */}
      <div className="krida-meta-strip stagger reveal reveal-delay-2 mb-5">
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
          hint="unresolved & critical"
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

      {/* Venue floor map --------------------------------------------------- */}
      <Card className="reveal reveal-delay-2 mb-5 overflow-visible">
        <CardHeader
          index="01.A"
          title="Venue floor"
          description="Every enrolled PC, laid out by its location on the floor. Open a station to inspect its vitals or jump straight to its alerts."
          actions={
            <div className="flex flex-wrap items-center gap-2">
              <Badge tone="success" dot>
                {summary.online} online
              </Badge>
              {summary.open_alerts > 0 && <Badge tone="warning">{summary.open_alerts} open alerts</Badge>}
              <LinkButton variant="secondary" size="sm" className="!px-3.5">
                <Link to="/pcs">
                  Fleet table
                  <ArrowUpRight className="size-3.5" aria-hidden="true" />
                </Link>
              </LinkButton>
              <GlassDropdownMenu>
                <GlassDropdownMenuTrigger className="h-8! px-3.5! text-xs!">
                  Jump to
                </GlassDropdownMenuTrigger>
                <GlassDropdownMenuContent align="end">
                  <GlassDropdownMenuItem onSelect={() => void navigate("/pcs")}>
                    <LayoutDashboard className="size-4" aria-hidden="true" />
                    Fleet board
                  </GlassDropdownMenuItem>
                  <GlassDropdownMenuItem onSelect={() => void navigate("/alerts")}>
                    <ShieldAlert className="size-4" aria-hidden="true" />
                    Alert queue
                  </GlassDropdownMenuItem>
                  <GlassDropdownMenuItem onSelect={() => void navigate("/sessions")}>
                    <Timer className="size-4" aria-hidden="true" />
                    Sessions board
                  </GlassDropdownMenuItem>
                  <GlassDropdownMenuSeparator />
                  <GlassDropdownMenuItem onSelect={() => void navigate("/inventory")}>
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
            <RowsSkeleton label="Loading the floor" rows={4} />
          ) : pcs.error !== null && pcs.error !== undefined ? (
            <ErrorState error={pcs.error} onRetry={() => void pcs.refetch()} />
          ) : fleet.length === 0 ? (
            <EmptyState
              icon={<MonitorX className="size-5" />}
              title="No PCs enrolled"
              description="Install the agent on a gaming PC and enrol it with a one-time token from Administration."
            />
          ) : (
            <>
              <div className="flex flex-col gap-5">
                {[...zones.entries()].map(([zone, stations]) => (
                  <section key={zone} aria-label={`Floor zone ${zone}`}>
                    <div className="mb-2 flex items-center gap-2.5">
                      <span className="font-mono text-[10px] font-semibold uppercase tracking-[0.14em] text-muted">
                        Zone / {zone}
                      </span>
                      <span className="h-px flex-1 bg-border" aria-hidden="true" />
                      <span className="numeric font-mono text-[10px] uppercase tracking-[0.08em] text-muted">
                        {stations.length} {stations.length === 1 ? "station" : "stations"}
                      </span>
                    </div>
                    <ul className="stagger grid grid-cols-2 gap-2 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-6">
                      {stations.map(({ pc, index }) => {
                        const state = floorState(pc, sessionPcIds.has(pc.id));
                        return (
                          <li key={pc.id}>
                            <article className="floor-cell" data-state={state}>
                              <span className="floor-cell-stripe" aria-hidden="true" />
                              <div className="flex items-start justify-between gap-2">
                                <div className="min-w-0">
                                  <p className="whitespace-nowrap font-mono text-[9px] font-semibold uppercase tracking-[0.08em] text-muted">
                                    Stn {stationNumber(index)}
                                  </p>
                                  <p className="type-display mt-1.5 truncate text-[25px] leading-none text-text" title={pc.name}>
                                    {pc.name}
                                  </p>
                                </div>
                                <span
                                  className={cn(
                                    "mt-0.5 inline-flex shrink-0 items-center gap-1 rounded-[3px] border px-1.5 py-1 font-mono text-[9px] font-semibold uppercase tracking-[0.06em]",
                                    state === "alert"
                                      ? "border-warning/45 bg-warning-soft text-warning"
                                      : state === "offline"
                                        ? "border-border bg-surface-2 text-muted"
                                        : state === "session"
                                          ? "border-accent/40 bg-accent-soft text-accent"
                                          : "border-success/40 bg-success-soft text-success",
                                  )}
                                >
                                  <span className="size-1.5 rounded-[1px] bg-current" aria-hidden="true" />
                                  {STATE_LABEL[state]}
                                </span>
                              </div>

                              <div className="mt-auto flex items-center justify-between gap-2 font-mono text-[10px] text-muted">
                                <span className="truncate">
                                  {pc.status === "online"
                                    ? `${pc.devices_present} ${pc.devices_present === 1 ? "device" : "devices"}`
                                    : "No heartbeat"}
                                </span>
                                {pc.open_alerts > 0 && (
                                  <span className="numeric shrink-0 font-semibold text-warning">
                                    {pc.open_alerts} open
                                  </span>
                                )}
                              </div>

                              <div className="grid grid-cols-2 gap-1.5">
                                <LinkButton
                                  variant="secondary"
                                  size="sm"
                                  className="!h-9 !w-full !gap-1 !px-2 !font-mono !text-[9.5px] !font-semibold !uppercase !tracking-[0.08em]"
                                >
                                  <Link to={`/pcs/${pc.id}`} aria-label={`Open ${pc.name}`}>
                                    <Monitor className="size-3" aria-hidden="true" />
                                    Open
                                  </Link>
                                </LinkButton>
                                <LinkButton
                                  variant="secondary"
                                  size="sm"
                                  className={cn(
                                    "!h-9 !w-full !gap-1 !px-2 !font-mono !text-[9.5px] !font-semibold !uppercase !tracking-[0.08em]",
                                    pc.open_alerts > 0 && "text-warning hover:border-warning/60",
                                  )}
                                >
                                  <Link
                                    to={`/alerts?pc_id=${pc.id}`}
                                    aria-label={
                                      pc.open_alerts > 0
                                        ? `Alerts for ${pc.name}, ${pc.open_alerts} open`
                                        : `Alerts for ${pc.name}`
                                    }
                                  >
                                    <ShieldAlert className="size-3 shrink-0" aria-hidden="true" />
                                    Alerts
                                  </Link>
                                </LinkButton>
                              </div>
                            </article>
                          </li>
                        );
                      })}
                    </ul>
                  </section>
                ))}
              </div>
              <div className="mt-4 flex flex-wrap items-center gap-x-5 gap-y-2 border-t border-border px-1 pt-3 font-mono text-[10px] uppercase tracking-[0.08em] text-muted">
                {FLOOR_LEGEND.map((entry) => (
                  <span key={entry.label} className="inline-flex items-center gap-1.5">
                    <span className={cn("size-2 rounded-[1px]", entry.swatch)} aria-hidden="true" />
                    {entry.label}
                  </span>
                ))}
              </div>
            </>
          )}
        </div>
      </Card>

      {/* Queues ------------------------------------------------------------ */}
      <div className="stagger grid gap-4 lg:grid-cols-5">
        <Card className="overflow-hidden lg:col-span-3">
          <CardHeader
            index="01.B"
            title="Needs attention"
            description="Open alerts, newest first."
            actions={
              <div className="flex items-center gap-2.5">
                {summary.open_alerts > 0 && (
                  <Badge tone={summary.critical_alerts > 0 ? "critical" : "warning"}>
                    {summary.open_alerts} open
                  </Badge>
                )}
                <Link
                  to="/alerts"
                  className="inline-flex items-center gap-1 text-xs font-semibold text-accent underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                >
                  All alerts
                  <ArrowRight className="size-3.5" aria-hidden="true" />
                </Link>
              </div>
            }
          />
          <div className="p-2">
            {openAlerts.isPending ? (
              <RowsSkeleton label="Loading alerts" rows={4} />
            ) : openAlerts.error !== null && openAlerts.error !== undefined ? (
              <ErrorState error={openAlerts.error} onRetry={() => void openAlerts.refetch()} />
            ) : alerts.length === 0 ? (
              <EmptyState
                icon={<ShieldCheck className="size-5 text-success" />}
                title="Nothing is open"
                description="No peripheral has gone missing and every PC is reporting."
              />
            ) : (
              <ul className="list-stagger flex flex-col gap-0.5">
                {alerts.slice(0, 6).map((alert) => (
                  <li key={alert.id}>
                    <Link
                      to={`/alerts/${alert.id}`}
                      className="group flex items-center gap-3 rounded-[4px] border-l-2 border-transparent px-3 py-3 transition-colors hover:border-l-highlight hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                    >
                      <SeverityBadge severity={alert.severity} />
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-[13px] font-semibold text-text">
                          {alert.title ?? alert.kind}
                        </span>
                        <span className="mt-0.5 block truncate text-xs text-muted">
                          {alert.pc_name} · {alert.detail}
                        </span>
                      </span>
                      <span className="hidden shrink-0 items-center gap-1 whitespace-nowrap font-mono text-[10px] text-muted sm:flex">
                        <Clock3 className="size-3" aria-hidden="true" />
                        {formatRelative(alert.created_at)}
                      </span>
                      <ArrowRight
                        className="size-4 shrink-0 text-muted transition-transform duration-150 group-hover:translate-x-0.5 group-hover:text-text"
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
            index="01.C"
            title="On the floor now"
            description="Active customer sessions at the desk."
            actions={
              <div className="flex items-center gap-2.5">
                {activeSessions.data !== undefined && activeSessions.data.active > 0 && (
                  <Badge tone="info">{activeSessions.data.active} active</Badge>
                )}
                <Link
                  to="/sessions"
                  className="inline-flex items-center gap-1 text-xs font-semibold text-accent underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                >
                  Sessions
                  <ArrowRight className="size-3.5" aria-hidden="true" />
                </Link>
              </div>
            }
          />
          <div className="p-2">
            {activeSessions.isPending ? (
              <RowsSkeleton label="Loading active sessions" rows={3} />
            ) : activeSessions.error !== null && activeSessions.error !== undefined ? (
              <ErrorState
                error={activeSessions.error}
                onRetry={() => void activeSessions.refetch()}
              />
            ) : sessions.length === 0 ? (
              <EmptyState
                icon={<Timer className="size-5" />}
                title="No one is on the floor"
                description="Start a session at the front desk and it will appear here."
              />
            ) : (
              <ul className="list-stagger flex flex-col gap-0.5">
                {sessions.map((session) => {
                  const timing = sessionTiming(session);
                  return (
                    <li key={session.id}>
                      <Link
                        to="/sessions"
                        className="group flex items-center gap-3 rounded-[4px] px-3 py-3 transition-colors hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                      >
                        <span
                          className="type-stat grid h-10 w-10 shrink-0 place-items-center rounded-[4px] border border-border bg-bg text-[17px] text-text"
                          aria-hidden="true"
                        >
                          {session.customer.trim().slice(0, 2).toUpperCase() || "—"}
                        </span>
                        <span className="min-w-0 flex-1">
                          <span className="block truncate text-[13px] font-semibold text-text">
                            {session.customer}
                          </span>
                          <span className="mt-0.5 block truncate font-mono text-[10.5px] text-muted">
                            {session.pc_name} · started {formatRelative(session.started_at)}
                          </span>
                        </span>
                        <Badge tone={timing.overdue ? "warning" : "accent"}>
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
