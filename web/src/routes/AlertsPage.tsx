import { useQuery } from "@tanstack/react-query";
import { ShieldCheck } from "lucide-react";
import { Link, useSearchParams } from "react-router";

import { PageHeader } from "../components/PageHeader";
import { SeverityBadge, AlertStateBadge } from "../components/alerts/badges";
import { EmptyState, ErrorState, LoadingState } from "../components/ui/states";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/table";
import { queryKeys } from "../app/query";
import { api } from "../lib/api/client";
import type { AlertState } from "../lib/api/schemas";
import { cn } from "../lib/cn";
import { formatRelative } from "../lib/format";

const FILTERS: Array<{ value: AlertState | "all"; label: string }> = [
  { value: "open", label: "Open" },
  { value: "acknowledged", label: "Acknowledged" },
  { value: "resolved", label: "Resolved" },
  { value: "all", label: "All" },
];

function currentFilter(value: string | null): AlertState | "all" {
  return value === "acknowledged" || value === "resolved" || value === "all"
    ? value
    : "open";
}

/** The alert centre: one filtered page of alerts at a time. */
export function AlertsPage() {
  const [params, setParams] = useSearchParams();
  const filter = currentFilter(params.get("state"));

  const alerts = useQuery({
    queryKey: queryKeys.alerts(filter),
    queryFn: () => api.alerts(filter === "all" ? undefined : filter),
  });

  return (
    <>
      <PageHeader
        title="Alerts"
        description="Every alert raised by the rule engine, with the state an operator left it in. New alerts appear here live."
      />

      <div
        role="group"
        aria-label="Filter alerts by state"
        className="mb-4 inline-flex flex-wrap gap-1 rounded-lg border border-border bg-surface p-1"
      >
        {FILTERS.map((entry) => {
          const active = entry.value === filter;
          return (
            <button
              key={entry.value}
              type="button"
              aria-pressed={active}
              onClick={() => {
                setParams(entry.value === "open" ? {} : { state: entry.value }, {
                  replace: true,
                });
              }}
              className={cn(
                "rounded-md px-3 py-1.5 text-xs font-medium transition-colors",
                "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus",
                active
                  ? "bg-surface-2 text-text shadow-sm"
                  : "text-muted hover:text-text",
              )}
            >
              {entry.label}
            </button>
          );
        })}
      </div>

      {alerts.isPending ? (
        <LoadingState label="Loading alerts" />
      ) : alerts.error !== null && alerts.error !== undefined ? (
        <ErrorState error={alerts.error} onRetry={() => void alerts.refetch()} />
      ) : alerts.data.alerts.length === 0 ? (
        <EmptyState
          icon={<ShieldCheck className="size-6" />}
          title={
            filter === "open"
              ? "No open alerts"
              : filter === "all"
                ? "No alerts have been raised yet"
                : `No ${filter} alerts`
          }
          description={
            filter === "open"
              ? "Everything the rule engine knows about has been dealt with."
              : "Alerts stay here for the retention period, including ones that were resolved."
          }
        />
      ) : (
        <div className="overflow-hidden rounded-lg border border-border bg-surface">
          <Table>
            <Thead>
              <tr>
                <Th className="w-24">Severity</Th>
                <Th>Alert</Th>
                <Th className="w-36">PC</Th>
                <Th className="w-28">State</Th>
                <Th className="w-28">Raised</Th>
              </tr>
            </Thead>
            <Tbody>
              {alerts.data.alerts.map((alert) => (
                <Tr key={alert.id}>
                  <Td>
                    <SeverityBadge severity={alert.severity} />
                  </Td>
                  <Td>
                    <Link
                      to={`/alerts/${alert.id}`}
                      className="group block focus-visible:outline-none"
                    >
                      <span className="block text-sm font-medium text-text group-hover:text-accent group-focus-visible:underline">
                        {alert.title ?? alert.kind}
                      </span>
                      <span className="mt-0.5 block max-w-xl truncate text-xs text-muted">
                        {alert.detail}
                      </span>
                    </Link>
                  </Td>
                  <Td className="whitespace-nowrap">
                    <Link
                      to={`/pcs/${alert.pc_id}`}
                      className="text-xs text-muted hover:text-text focus-visible:outline-none focus-visible:underline"
                    >
                      {alert.pc_name}
                    </Link>
                  </Td>
                  <Td>
                    <AlertStateBadge state={alert.state} />
                  </Td>
                  <Td className="whitespace-nowrap">
                    <span className="text-xs text-muted">{formatRelative(alert.created_at)}</span>
                  </Td>
                </Tr>
              ))}
            </Tbody>
          </Table>
        </div>
      )}
    </>
  );
}
