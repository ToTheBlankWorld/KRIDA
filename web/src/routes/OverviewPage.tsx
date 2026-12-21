import { useQuery } from "@tanstack/react-query";
import {
  AlertTriangle,
  ArrowRight,
  Clock,
  MonitorCheck,
  MonitorX,
  Radio,
  ShieldAlert,
  ShieldCheck,
  Timer,
  Usb,
} from "lucide-react";
import { Link } from "react-router";

import { PageHeader } from "../components/PageHeader";
import { SeverityBadge } from "../components/alerts/badges";
import { Badge, Stat } from "../components/ui/badge";
import { Card, CardHeader } from "../components/ui/card";
import { CountUp } from "../components/ui/count-up";
import { EmptyState, ErrorState, LoadingState } from "../components/ui/states";
import { queryKeys } from "../app/query";
import { api } from "../lib/api/client";
import { formatRelative, plural } from "../lib/format";
import { cn } from "../lib/cn";

const PRIMARY_LINK =
  "group inline-flex h-10 items-center gap-2 rounded-[10px] bg-accent px-4 text-[13px] font-semibold text-accent-text shadow-[0_12px_26px_-14px_color-mix(in_srgb,var(--krida-accent)_70%,transparent)] transition-[background-color,transform] hover:bg-accent-strong active:translate-y-px focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 focus-visible:ring-offset-surface";

const GHOST_LINK =
  "inline-flex h-10 items-center gap-2 rounded-[10px] border border-border bg-surface-2/60 px-4 text-[13px] font-semibold text-text transition-colors hover:border-accent/45 hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus";

const CARD_LINK =
  "inline-flex items-center gap-1 text-xs font-semibold text-accent transition-colors hover:text-accent-strong focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus";

/** The venue at a glance: what is online, what is open, what just happened. */
export function OverviewPage() {
  const overview = useQuery({ queryKey: queryKeys.overview, queryFn: api.overview });
  const openAlerts = useQuery({
    queryKey: queryKeys.alerts({ state: "open", limit: 50 }),
    queryFn: () => api.alerts({ state: "open", limit: 50 }),
  });
  const pcs = useQuery({
    queryKey: queryKeys.pcs({ limit: 200 }),
    queryFn: () => api.pcs({ limit: 200 }),
  });

  if (overview.isPending) return <LoadingState label="Reading the venue" />;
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
  const chipTone =
    status.tone === "critical"
      ? "border-critical/35 bg-critical-soft text-critical"
      : status.tone === "warning"
        ? "border-warning/35 bg-warning-soft text-warning"
        : "border-success/35 bg-success-soft text-success";
  const dotTone =
    status.tone === "critical"
      ? "bg-critical"
      : status.tone === "warning"
        ? "bg-warning"
        : "bg-success";

  return (
    <>
      <PageHeader
        eyebrow="Command center"
        title="Overview"
        description="Live state of this venue: how many PCs are reporting, what needs an operator, and what the agents have seen in the last day."
      />

      <Card className="hero-card rise relative mb-5 overflow-hidden rounded-[1.15rem]">
        <div
          className="hero-grid pointer-events-none absolute inset-0 opacity-70"
          aria-hidden="true"
        />
        <div
          className="pointer-events-none absolute -right-24 -top-28 size-80 rounded-full bg-accent/10 blur-[90px]"
          aria-hidden="true"
        />
        <div className="relative grid gap-7 px-5 py-6 sm:px-7 sm:py-7 lg:grid-cols-[minmax(0,1fr)_auto] lg:items-center">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-3">
              <span
                className={cn(
                  "inline-flex items-center gap-2 rounded-full border px-2.5 py-1 font-mono text-[10px] font-semibold uppercase leading-none tracking-[0.14em]",
                  chipTone,
                )}
              >
                <span className="relative flex size-1.5" aria-hidden="true">
                  <span
                    className={cn(
                      "absolute inline-flex size-full rounded-full opacity-60 motion-safe:animate-ping",
                      dotTone,
                    )}
                  />
                  <span className={cn("relative inline-flex size-1.5 rounded-full", dotTone)} />
                </span>
                Venue status · live
              </span>
              <span className="inline-flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-[0.14em] text-muted">
                <StatusIcon className="size-3.5" aria-hidden="true" />
                {summary.critical_alerts > 0
                  ? "Critical path"
                  : summary.open_alerts > 0
                    ? "Action queue"
                    : "All clear"}
              </span>
              <span className="signal-bars hidden sm:inline-flex" aria-hidden="true">
                {Array.from({ length: 10 }, (_, index) => (
                  <span key={index} />
                ))}
              </span>
            </div>

            <h2 className="mt-4 max-w-2xl text-[28px] font-semibold leading-[1.04] tracking-[-0.045em] text-text sm:text-[36px] lg:text-[40px]">
              {status.title}
            </h2>
            <p className="mt-3 max-w-xl text-[13px] leading-relaxed text-muted">{status.copy}</p>

            <div className="mt-6 flex flex-wrap items-center gap-2.5">
              <Link to="/alerts" className={PRIMARY_LINK}>
                <ShieldAlert className="size-3.5" aria-hidden="true" />
                Open alert queue
                <ArrowRight
                  className="size-3.5 transition-transform duration-200 group-hover:translate-x-0.5"
                  aria-hidden="true"
                />
              </Link>
              <Link to="/sessions" className={GHOST_LINK}>
                <Timer className="size-3.5 text-accent" aria-hidden="true" />
                Sessions board
              </Link>
            </div>
          </div>

          <div className="flex flex-col items-center gap-5 rounded-xl border border-border/75 bg-bg/45 p-5 backdrop-blur-sm sm:flex-row lg:flex-col lg:px-8">
            <div
              className="relative grid size-40 shrink-0 place-items-center"
              role="img"
              aria-label={`${onlinePct}% of enrolled PCs online`}
            >
              <span
                aria-hidden="true"
                className="spin-slow absolute inset-[-10px] rounded-full border border-dashed border-border-strong/60"
              />
              <span
                aria-hidden="true"
                className="absolute inset-0 rounded-full"
                style={{
                  background: `conic-gradient(var(--krida-accent) ${onlinePct * 3.6}deg, color-mix(in srgb, var(--krida-surface-2) 90%, var(--krida-border)) 0)`,
                }}
              />
              {onlinePct > 0 && (
                <span aria-hidden="true" className="ring-sweep absolute inset-0 rounded-full" />
              )}
              <span
                aria-hidden="true"
                className="absolute inset-[8px] rounded-full bg-surface shadow-[inset_0_1px_0_0_color-mix(in_srgb,white_6%,transparent)]"
              />
              <span className="relative flex flex-col items-center" aria-hidden="true">
                <span className="numeric text-[34px] font-semibold leading-none text-text">
                  <CountUp value={onlinePct} />
                  <span className="text-[18px] text-muted">%</span>
                </span>
                <span className="micro-label mt-2">online</span>
              </span>
              {onlinePct > 0 && (
                <span
                  aria-hidden="true"
                  className="absolute left-1/2 top-0 size-2 -translate-x-1/2 -translate-y-[2px] rounded-full bg-accent shadow-[0_0_12px_2px_color-mix(in_srgb,var(--krida-accent)_70%,transparent)] motion-safe:animate-pulse-soft"
                />
              )}
            </div>
            <div className="text-center sm:text-left lg:text-center">
              <p className="micro-label">Fleet pulse</p>
              <p className="mt-1.5 text-sm font-semibold text-text">
                {summary.online} of {totalPcs} online
              </p>
              <p className="mt-0.5 text-[11px] text-muted">
                {summary.offline} offline · {plural(summary.devices_present, "peripheral")} present
              </p>
            </div>
          </div>
        </div>
      </Card>

      <div className="stagger grid grid-cols-2 gap-3 sm:grid-cols-3 xl:grid-cols-6">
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

      <div className="stagger mt-5 grid gap-4 lg:grid-cols-5">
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
              <LoadingState label="Loading alerts" />
            ) : openAlerts.error !== null && openAlerts.error !== undefined ? (
              <ErrorState error={openAlerts.error} />
            ) : alerts.length === 0 ? (
              <EmptyState
                icon={<ShieldCheck className="size-5 text-success" />}
                title="Nothing is open"
                description="No peripheral has gone missing and every PC is reporting."
              />
            ) : (
              <ul className="divide-y divide-border/50">
                {alerts.slice(0, 6).map((alert) => (
                  <li key={alert.id}>
                    <Link
                      to={`/alerts/${alert.id}`}
                      className="group flex items-start gap-3 rounded-lg px-3 py-3 transition-colors hover:bg-surface-2/65 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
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
            title="Fleet"
            description="PCs this server has enrolled."
            actions={
              <Link to="/pcs" className={CARD_LINK}>
                Full fleet
                <ArrowRight className="size-3" aria-hidden="true" />
              </Link>
            }
          />
          {!pcs.isPending && !(pcs.error !== null && pcs.error !== undefined) && fleet.length > 0 && (
            <div className="px-5 pt-4">
              <div className="flex h-1.5 overflow-hidden rounded-full bg-surface-2">
                <span
                  className="h-full rounded-full bg-success transition-[width] duration-700"
                  style={{ width: `${onlinePct}%` }}
                />
              </div>
              <div className="mt-2 flex items-center justify-between font-mono text-[10px] uppercase tracking-[0.1em] text-muted">
                <span>
                  <span className="text-success">{summary.online}</span> online
                </span>
                <span>
                  <span className="text-text">{summary.offline}</span> offline
                </span>
              </div>
            </div>
          )}
          <div className="p-2">
            {pcs.isPending ? (
              <LoadingState label="Loading the fleet" />
            ) : pcs.error !== null && pcs.error !== undefined ? (
              <ErrorState error={pcs.error} />
            ) : fleet.length === 0 ? (
              <EmptyState
                icon={<MonitorX className="size-5" />}
                title="No PCs enrolled"
                description="Install the agent on a gaming PC and enrol it with a token from Settings."
              />
            ) : (
              <ul className="divide-y divide-border/50">
                {fleet.slice(0, 6).map((pc) => (
                  <li key={pc.id}>
                    <Link
                      to={`/pcs/${pc.id}`}
                      className="group flex items-center gap-3 rounded-lg px-3 py-2.5 transition-colors hover:bg-surface-2/65 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                    >
                      <span
                        className={cn(
                          "size-2 shrink-0 rounded-full",
                          pc.status === "online"
                            ? "bg-success motion-safe:live-ring"
                            : "bg-muted/35 ring-1 ring-border-strong/70",
                        )}
                        aria-hidden="true"
                      />
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-[13px] font-semibold text-text transition-colors group-hover:text-accent">
                          {pc.name}
                        </span>
                        <span className="mt-0.5 block truncate text-[11px] text-muted">
                          {pc.location ?? pc.os_version ?? "Agent enrolled"} ·{" "}
                          {plural(pc.devices_present, "device")}
                        </span>
                      </span>
                      {pc.open_alerts > 0 ? (
                        <Badge tone="warning">{plural(pc.open_alerts, "open")}</Badge>
                      ) : (
                        <Badge tone={pc.status === "online" ? "success" : "neutral"}>
                          {pc.status}
                        </Badge>
                      )}
                    </Link>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </Card>
      </div>
    </>
  );
}
