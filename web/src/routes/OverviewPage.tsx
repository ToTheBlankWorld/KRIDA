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
  "inline-flex h-10 items-center gap-2 rounded-lg bg-accent px-4 text-[13px] font-semibold text-accent-text transition-[background-color,transform] hover:bg-accent-strong active:scale-[0.97] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 focus-visible:ring-offset-surface";

const SECONDARY_LINK =
  "inline-flex h-10 items-center gap-2 rounded-lg border border-border bg-surface px-4 text-[13px] font-semibold text-text transition-[background-color,border-color,transform] hover:border-border-strong hover:bg-surface-2 active:scale-[0.97] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus";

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
  const statusTone =
    status.tone === "critical"
      ? "border-critical/30 bg-critical-soft text-critical"
      : status.tone === "warning"
        ? "border-warning/30 bg-warning-soft text-warning"
        : "border-success/30 bg-success-soft text-success";

  return (
    <>
      <PageHeader
        title="Overview"
        description="Live state of this venue: how many PCs are reporting, what needs an operator, and what the agents have seen in the last day."
      />

      <Card className="reveal reveal-delay-1 mb-5">
        <div className="flex flex-col gap-6 px-5 py-5 sm:px-6 sm:py-6 lg:flex-row lg:items-center lg:justify-between">
          <div className="min-w-0 max-w-2xl">
            <span
              className={cn(
                "inline-flex items-center gap-2 rounded-md border px-2 py-1 text-xs font-medium leading-none",
                statusTone,
              )}
            >
              <StatusIcon className="size-3.5" aria-hidden="true" />
              {status.tone === "critical"
                ? "Critical"
                : status.tone === "warning"
                  ? "Needs review"
                  : "All clear"}
            </span>
            <h2 className="mt-3.5 text-[24px] font-semibold leading-tight tracking-[-0.03em] text-text sm:text-[28px]">
              {status.title}
            </h2>
            <p className="mt-2 text-[13.5px] leading-relaxed text-muted">{status.copy}</p>

            <div className="mt-5 flex flex-wrap items-center gap-2.5">
              <Link to="/alerts" className={PRIMARY_LINK}>
                <ShieldAlert className="size-3.5" aria-hidden="true" />
                Open alert queue
                <ArrowRight className="size-3.5" aria-hidden="true" />
              </Link>
              <Link to="/sessions" className={SECONDARY_LINK}>
                <Timer className="size-3.5" aria-hidden="true" />
                Sessions board
              </Link>
            </div>
          </div>

          <div className="w-full shrink-0 rounded-lg border border-border bg-bg/60 px-5 py-4 lg:w-72">
            <div className="flex items-baseline justify-between gap-3">
              <p className="text-xs font-medium text-muted">Fleet availability</p>
              <p className="numeric text-[26px] font-semibold leading-none tracking-[-0.03em] text-text">
                <CountUp value={onlinePct} />
                <span className="text-base text-muted">%</span>
              </p>
            </div>
            <div
              className="mt-3.5 h-1.5 overflow-hidden rounded-full bg-surface-2"
              role="img"
              aria-label={`${onlinePct}% of enrolled PCs online`}
            >
              <span
                className="bar-fill block h-full rounded-full bg-success"
                style={{ width: `${onlinePct}%` }}
              />
            </div>
            <p className="mt-3 text-xs text-muted">
              <span className="font-semibold text-text">
                {summary.online} of {totalPcs}
              </span>{" "}
              online · {plural(summary.offline, "PC")} offline ·{" "}
              {plural(summary.devices_present, "peripheral")} present
            </p>
          </div>
        </div>
      </Card>

      <div className="stagger panel mb-5 grid grid-cols-2 divide-x divide-y divide-border sm:grid-cols-3 xl:grid-cols-6 xl:divide-y-0">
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
                  className="bar-fill h-full rounded-full bg-success"
                  style={{ width: `${onlinePct}%` }}
                />
              </div>
              <div className="mt-2 flex items-center justify-between text-xs text-muted">
                <span>
                  <span className="font-semibold text-success">{summary.online}</span> online
                </span>
                <span>
                  <span className="font-semibold text-text">{summary.offline}</span> offline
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
              <ul className="list-stagger divide-y divide-border/70">
                {fleet.slice(0, 6).map((pc) => (
                  <li key={pc.id}>
                    <Link
                      to={`/pcs/${pc.id}`}
                      className="group flex items-center gap-3 rounded-lg px-3 py-2.5 transition-colors hover:bg-surface-2/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                    >
                      <span
                        className={cn(
                          "size-2 shrink-0 rounded-full",
                          pc.status === "online"
                            ? "status-dot-online bg-success"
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
                        <Badge tone="warning">{pc.open_alerts} open</Badge>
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
