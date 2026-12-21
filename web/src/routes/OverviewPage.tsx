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
import { EmptyState, ErrorState, LoadingState } from "../components/ui/states";
import { queryKeys } from "../app/query";
import { api } from "../lib/api/client";
import { formatRelative, plural } from "../lib/format";
import { cn } from "../lib/cn";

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

  return (
    <>
      <PageHeader
        title="Overview"
        description="Live state of this venue: how many PCs are reporting, what needs an operator, and what the agents have seen in the last day."
      />

      <Card className="relative mb-5 overflow-hidden rounded-[1.6rem] border-border-strong/40 bg-gradient-to-br from-surface via-surface to-surface-2/70">
        <div
          className="pointer-events-none absolute -right-16 -top-28 size-72 rounded-full bg-accent/20 blur-3xl"
          aria-hidden="true"
        />
        <div
          className="pointer-events-none absolute -bottom-32 left-1/3 size-64 rounded-full bg-info/10 blur-3xl"
          aria-hidden="true"
        />
        <div className="relative grid gap-6 px-5 py-6 lg:grid-cols-[1fr_auto] lg:items-center lg:px-7 lg:py-7">
          <div className="flex min-w-0 items-start gap-4">
            <span
              className={cn(
                "grid size-12 shrink-0 place-items-center rounded-2xl border shadow-[0_18px_40px_-20px_currentColor]",
                status.tone === "critical" && "border-critical/35 bg-critical-soft text-critical",
                status.tone === "warning" && "border-warning/35 bg-warning-soft text-warning",
                status.tone === "success" && "border-success/35 bg-success-soft text-success",
              )}
            >
              <StatusIcon className="size-5" aria-hidden="true" />
            </span>
            <div className="min-w-0">
              <p className="micro-label flex items-center gap-2">
                <span
                  className={cn(
                    "size-1.5 rounded-full motion-safe:animate-pulse-soft",
                    status.tone === "critical" && "bg-critical",
                    status.tone === "warning" && "bg-warning",
                    status.tone === "success" && "bg-success",
                  )}
                  aria-hidden="true"
                />
                Venue status · live
              </p>
              <h2 className="mt-2 text-2xl font-bold leading-tight tracking-[-0.035em] text-text">
                {status.title}
              </h2>
              <p className="mt-2 max-w-2xl text-xs leading-relaxed text-muted">{status.copy}</p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-4 lg:gap-5">
            <div className="flex items-center gap-3 rounded-2xl border border-border/70 bg-bg/35 px-3.5 py-3">
              <div className="relative grid size-[72px] shrink-0 place-items-center rounded-full" role="img" aria-label={`${onlinePct}% of enrolled PCs online`} style={{ background: `conic-gradient(var(--krida-accent) ${onlinePct * 3.6}deg, var(--krida-surface-2) 0)` }}>
                <div className="grid size-[54px] place-items-center rounded-full bg-surface" aria-hidden="true">
                  <span className="numeric text-base font-semibold text-text">{onlinePct}%</span>
                </div>
              </div>
              <div>
                <p className="micro-label">Fleet pulse</p>
                <p className="mt-1 text-xs font-semibold text-text">
                  {summary.online} of {totalPcs} online
                </p>
                <p className="mt-0.5 text-[11px] text-muted">{summary.offline} offline</p>
              </div>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <Link
                to="/alerts"
                className="inline-flex h-9 items-center gap-2 rounded-xl bg-accent px-3.5 text-xs font-bold text-accent-text shadow-[0_12px_26px_-14px_color-mix(in_srgb,var(--krida-accent)_85%,transparent)] transition-colors hover:bg-accent-strong focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 focus-visible:ring-offset-surface"
              >
                <ShieldAlert className="size-3.5" aria-hidden="true" />
                Open alert queue
              </Link>
              <Link
                to="/sessions"
                className="inline-flex h-9 items-center gap-2 rounded-xl border border-border bg-surface-2/70 px-3.5 text-xs font-bold text-text transition-colors hover:border-accent/45 hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
              >
                <Timer className="size-3.5 text-accent" aria-hidden="true" />
                Sessions board
              </Link>
            </div>
          </div>
        </div>
      </Card>

      <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 xl:grid-cols-6">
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
              className={cn(
                "size-4",
                summary.offline > 0 ? "text-warning" : "text-muted",
              )}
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
              className={cn(
                "size-4",
                summary.open_alerts > 0 ? "text-warning" : "text-success",
              )}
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


      <div className="mt-5 grid gap-4 lg:grid-cols-5">
        <Card className="lg:col-span-3">
          <CardHeader
            title="Needs attention"
            description="Open alerts, newest first."
            actions={
              <Link
                to="/alerts"
                className="inline-flex items-center gap-1 text-xs font-bold text-accent hover:text-accent-strong focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
              >
                All alerts
                <ArrowRight className="size-3" aria-hidden="true" />
              </Link>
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
                      className="group flex items-start gap-3 rounded-xl px-3 py-3 transition-colors hover:bg-surface-2/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                    >
                      <SeverityBadge severity={alert.severity} />
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-[13px] font-semibold text-text group-hover:text-accent">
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
                    </Link>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </Card>

        <Card className="lg:col-span-2">
          <CardHeader
            title="Fleet"
            description="PCs this server has enrolled."
            actions={
              <Link
                to="/pcs"
                className="inline-flex items-center gap-1 text-xs font-bold text-accent hover:text-accent-strong focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
              >
                Full fleet
                <ArrowRight className="size-3" aria-hidden="true" />
              </Link>
            }
          />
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
                      className="group flex items-center gap-3 rounded-xl px-3 py-2.5 transition-colors hover:bg-surface-2/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                    >
                      <span
                        className={cn(
                          "size-2 shrink-0 rounded-full",
                          pc.status === "online"
                            ? "bg-success shadow-[0_0_0_3px_color-mix(in_srgb,var(--krida-success)_20%,transparent)]"
                            : "bg-muted/50",
                        )}
                        aria-hidden="true"
                      />
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-[13px] font-semibold text-text group-hover:text-accent">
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
