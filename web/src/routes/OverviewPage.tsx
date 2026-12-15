import { useQuery } from "@tanstack/react-query";
import {
  AlertTriangle,
  ArrowRight,
  Clock,
  MonitorCheck,
  MonitorX,
  Radio,
  ShieldAlert,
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

  return (
    <>
      <PageHeader
        title="Overview"
        description="Live state of this venue: how many PCs are reporting, what needs an operator, and what the agents have seen in the last day."
      />

      <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 xl:grid-cols-6">
        <Stat
          label="Online"
          value={summary.online}
          hint={plural(summary.online, "PC")}
          tone="success"
          icon={<MonitorCheck className="size-4 text-success" aria-hidden="true" />}
        />
        <Stat
          label="Offline"
          value={summary.offline}
          hint={plural(summary.offline, "PC")}
          tone={summary.offline > 0 ? "warning" : "neutral"}
          icon={<MonitorX className="size-4 text-muted" aria-hidden="true" />}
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
          hint={plural(summary.open_alerts, "awaiting action")}
          tone={summary.open_alerts > 0 ? "warning" : "success"}
          icon={<ShieldAlert className="size-4 text-warning" aria-hidden="true" />}
        />
        <Stat
          label="Critical"
          value={summary.critical_alerts}
          hint="open and critical"
          tone={summary.critical_alerts > 0 ? "critical" : "success"}
          icon={<AlertTriangle className="size-4 text-critical" aria-hidden="true" />}
        />
        <Stat
          label="Events 24 h"
          value={summary.events_24h}
          hint="reported by agents"
          icon={<Radio className="size-4 text-muted" aria-hidden="true" />}
        />
      </div>

      <div className="mt-6 grid gap-4 lg:grid-cols-2">
        <Card>
          <CardHeader
            title="Needs attention"
            description="Open alerts, newest first."
            actions={
              <Link
                to="/alerts"
                className="inline-flex items-center gap-1 text-xs font-medium text-accent hover:text-accent-strong focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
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
                title="Nothing is open"
                description="No peripheral has gone missing and every PC is reporting."
              />
            ) : (
              <ul className="divide-y divide-border/70">
                {alerts.slice(0, 6).map((alert) => (
                  <li key={alert.id}>
                    <Link
                      to={`/alerts/${alert.id}`}
                      className="flex items-start gap-3 rounded-md px-3 py-2.5 transition-colors hover:bg-surface-2/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                    >
                      <SeverityBadge severity={alert.severity} />
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-sm text-text">
                          {alert.title ?? alert.kind}
                        </span>
                        <span className="mt-0.5 block truncate text-xs text-muted">
                          {alert.pc_name} · {alert.detail}
                        </span>
                      </span>
                      <span className="flex items-center gap-1 whitespace-nowrap text-[11px] text-muted">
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

        <Card>
          <CardHeader
            title="Fleet"
            description="PCs this server has enrolled."
            actions={
              <Link
                to="/pcs"
                className="inline-flex items-center gap-1 text-xs font-medium text-accent hover:text-accent-strong focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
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
                title="No PCs enrolled"
                description="Install the agent on a gaming PC and enrol it with a token from Settings."
              />
            ) : (
              <ul className="divide-y divide-border/70">
                {fleet.slice(0, 6).map((pc) => (
                  <li key={pc.id}>
                    <Link
                      to={`/pcs/${pc.id}`}
                      className="flex items-center gap-3 rounded-md px-3 py-2.5 transition-colors hover:bg-surface-2/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                    >
                      <Badge tone={pc.status === "online" ? "success" : "neutral"} dot>
                        {pc.status}
                      </Badge>
                      <span className="min-w-0 flex-1 truncate text-sm text-text">{pc.name}</span>
                      <span className="text-[11px] text-muted">
                        {plural(pc.devices_present, "device")}
                      </span>
                      {pc.open_alerts > 0 && (
                        <Badge tone="warning">{plural(pc.open_alerts, "open")}</Badge>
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
