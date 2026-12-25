import { useQuery } from "@tanstack/react-query";
import { Monitor, ShieldCheck, X } from "lucide-react";
import { Link } from "react-router";
import { Combobox, SegmentedControl } from "glisse";

import { PageHeader } from "../components/PageHeader";
import { SeverityBadge, AlertStateBadge } from "../components/alerts/badges";
import { Button } from "../components/ui/button";
import { Pagination } from "../components/ui/pagination";
import { TableSkeleton } from "../components/ui/loading-skeletons";
import { EmptyState, ErrorState } from "../components/ui/states";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/data-table";
import { FilterBar, Select } from "../components/ui/toolbar";
import { queryKeys } from "../app/query";
import { api } from "../lib/api/client";
import type { AlertFilters } from "../lib/api/client";
import type { AlertState, Severity } from "../lib/api/schemas";
import { formatRelative, humanise } from "../lib/format";
import { readNumberParam } from "../lib/urlFilters";
import { useUrlFilters } from "../lib/useUrlFilters";

const PAGE_SIZE = 25;

const STATES = [
  { value: "open", label: "Open" },
  { value: "acknowledged", label: "Acknowledged" },
  { value: "resolved", label: "Resolved" },
  { value: "all", label: "Any" },
] as const;

const SEVERITIES = [
  { value: "all", label: "Any severity" },
  { value: "critical", label: "Critical" },
  { value: "warning", label: "Warning" },
  { value: "info", label: "Info" },
] as const;

/**
 * The alert kinds the engine can raise.
 *
 * A fixed list rather than free text: the server rejects an unknown kind with
 * `invalid_query`, so a typo in a filter would be an error page rather than an
 * empty list.
 */
const KINDS = [
  "peripheral_removed",
  "repeated_removals",
  "unknown_device",
  "pc_offline",
  "peripheral_moved",
  "tamper_suspected",
] as const;

function stateOrOpen(value: string): AlertState | "all" {
  return value === "acknowledged" || value === "resolved" || value === "all" ? value : "open";
}

function severityOrAll(value: string): Severity | "all" {
  return value === "critical" || value === "warning" || value === "info" ? value : "all";
}

/** The alert centre: one filtered page of alerts at a time. */
export function AlertsPage() {
  const { params, get, set } = useUrlFilters();

  const state = stateOrOpen(get("state"));
  const severity = severityOrAll(get("severity"));
  const kind = get("kind");
  const pcId = get("pc_id");
  const offset = readNumberParam(params, "offset", 0);

  // The PC filter needs names, not ids: an operator looking for a machine does
  // not want to paste a UUID. The same cached list the fleet screen uses.
  const pcs = useQuery({
    queryKey: queryKeys.pcs({ limit: 200 }),
    queryFn: () => api.pcs({ limit: 200 }),
  });

  const filters: AlertFilters = {
    state,
    severity: severity === "all" ? undefined : severity,
    kind: kind === "" ? undefined : kind,
    pcId: pcId === "" ? undefined : pcId,
    limit: PAGE_SIZE,
    offset,
  };
  const alerts = useQuery({
    queryKey: queryKeys.alerts(filters),
    queryFn: () => api.alerts(filters),
  });

  const narrowed = severity !== "all" || kind !== "" || pcId !== "";
  const filtered = narrowed || state !== "open";

  return (
    <>
      <PageHeader
        title="Alerts"
        description="Every alert raised by the rule engine, with the state an operator left it in. New alerts appear here live."
      />

      <FilterBar label="Filter alerts">
        <SegmentedControl
          aria-label="State"
          size="sm"
          items={STATES.map((option) => ({ value: option.value, label: option.label }))}
          value={state}
          onValueChange={(value) => set({ state: value === "open" ? null : value, offset: 0 })}
        />
        <Select
          label="Severity"
          value={severity}
          options={SEVERITIES}
          onChange={(value) => set({ severity: value === "all" ? null : value, offset: 0 })}
        />
        <Select
          label="Kind"
          value={kind}
          options={[
            { value: "", label: "Any kind" },
            ...KINDS.map((code) => ({ value: code, label: humanise(code) })),
          ]}
          onChange={(value) => set({ kind: value === "" ? null : value, offset: 0 })}
        />
        <div className="w-44">
          <Combobox
            aria-label="PC"
            size="sm"
            icon={<Monitor className="size-3.5" aria-hidden="true" />}
            empty="No PC matches"
            placeholder="Any PC"
            value={pcId}
            onValueChange={(value) =>
              set({ pc_id: value === null || value === "" ? null : value, offset: 0 })
            }
            items={[
              { value: "", label: "Any PC" },
              ...(pcs.data?.pcs ?? []).map((pc) => ({ value: pc.id, label: pc.name })),
            ]}
            className="w-full"
          />
        </div>
        {filtered && (
          <Button
            variant="ghost"
            size="sm"
            onClick={() => set({ severity: null, kind: null, pc_id: null, state: null, offset: 0 })}
          >
            <X className="size-3.5" aria-hidden="true" />
            Clear filters
          </Button>
        )}
        {alerts.data !== undefined && (
          <span className="ml-auto text-xs text-muted" role="status">
            {alerts.data.total} {alerts.data.total === 1 ? "alert" : "alerts"}
          </span>
        )}
      </FilterBar>

      {alerts.isPending ? (
        <TableSkeleton label="Loading alerts" rows={8} />
      ) : alerts.error !== null && alerts.error !== undefined ? (
        <ErrorState error={alerts.error} onRetry={() => void alerts.refetch()} />
      ) : alerts.data.alerts.length === 0 ? (
        <EmptyState
          icon={<ShieldCheck className="size-6" />}
          title={
            narrowed
              ? "No alert matches these filters"
              : state === "open"
                ? "No open alerts"
                : state === "all"
                  ? "No alerts have been raised yet"
                  : `No ${state} alerts`
          }
          description={
            narrowed
              ? "Nothing matches the current severity, kind and PC. Clear the filters to see the whole queue."
              : "Everything the rule engine knows about has been dealt with. Alerts stay here for the retention period, including ones that were resolved."
          }
          action={
            filtered ? (
              <Button
                variant="secondary"
                size="sm"
                onClick={() =>
                  set({ severity: null, kind: null, pc_id: null, state: null, offset: 0 })
                }
              >
                Clear filters
              </Button>
            ) : undefined
          }
        />
      ) : (
        <div className="panel overflow-hidden">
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
          <Pagination
            total={alerts.data.total}
            limit={alerts.data.limit}
            offset={alerts.data.offset}
            onChange={(next) => set({ offset: next === 0 ? null : next })}
            noun="alerts"
          />
        </div>
      )}
    </>
  );
}
