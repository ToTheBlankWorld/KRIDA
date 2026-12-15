import { useQuery } from "@tanstack/react-query";
import { Monitor, X } from "lucide-react";
import { Link } from "react-router";

import { PageHeader } from "../components/PageHeader";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Pagination } from "../components/ui/pagination";
import { EmptyState, ErrorState, LoadingState } from "../components/ui/states";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/table";
import { FilterBar, SearchInput, Select } from "../components/ui/toolbar";
import { queryKeys } from "../app/query";
import { api } from "../lib/api/client";
import type { FleetFilters, FleetSort } from "../lib/api/client";
import { formatRelative, plural } from "../lib/format";
import { readNumberParam } from "../lib/urlFilters";
import { useUrlFilters } from "../lib/useUrlFilters";

const PAGE_SIZE = 25;

const SORTS: ReadonlyArray<FleetSort> = [
  "name",
  "status",
  "last_seen",
  "devices",
  "alerts",
  "enrolled",
];

const STATUSES = [
  { value: "all", label: "Any status" },
  { value: "online", label: "Online" },
  { value: "offline", label: "Offline" },
  { value: "revoked", label: "Revoked" },
] as const;

function sortOrName(value: string): FleetSort {
  return SORTS.find((sort) => sort === value) ?? "name";
}

function statusOrAll(value: string): "online" | "offline" | "revoked" | "all" {
  return value === "online" || value === "offline" || value === "revoked" ? value : "all";
}

/**
 * Every enrolled PC, filtered and paged.
 *
 * The filters live in the URL, so a link like `/pcs?status=offline&sort=last_seen`
 * is a saved view an operator can keep in the sidebar of their browser or paste
 * into a ticket. There is no per-user settings store to go stale.
 */
export function FleetPage() {
  const { params, get, set } = useUrlFilters();

  const search = get("q");
  const status = statusOrAll(get("status"));
  const sort = sortOrName(get("sort"));
  const dir = get("dir") === "desc" ? "desc" : "asc";
  const offset = readNumberParam(params, "offset", 0);

  const filters: FleetFilters = {
    q: search === "" ? undefined : search,
    status: status === "all" ? undefined : status,
    sort,
    dir,
    limit: PAGE_SIZE,
    offset,
  };
  const pcs = useQuery({
    queryKey: queryKeys.pcs(filters),
    queryFn: () => api.pcs(filters),
  });

  const filtered = search !== "" || status !== "all";

  // Clicking the column that already sorts reverses it; clicking another sorts it
  // ascending, and a filter change returns to the first page.
  const sortBy = (column: FleetSort, defaultDir: "asc" | "desc" = "asc") => {
    const nextDir = column === sort ? (dir === "asc" ? "desc" : "asc") : defaultDir;
    set({ sort: column === "name" && nextDir === "asc" ? null : column, dir: nextDir, offset: 0 });
  };

  return (
    <>
      <PageHeader
        title="Fleet"
        description="Each gaming PC that has enrolled an agent with this server. Status is decided by the heartbeat, not by the last event alone."
      />

      <FilterBar label="Filter the fleet">
        <SearchInput
          label="Search the fleet"
          placeholder="Name or location"
          value={search}
          onChange={(value) => set({ q: value, offset: 0 })}
          className="w-64"
        />
        <Select
          label="Status"
          value={status}
          options={STATUSES}
          onChange={(value) => set({ status: value === "all" ? null : value, offset: 0 })}
        />
        {filtered && (
          <Button
            variant="ghost"
            size="sm"
            onClick={() => set({ q: null, status: null, offset: 0 })}
          >
            <X className="size-3.5" aria-hidden="true" />
            Clear filters
          </Button>
        )}
        {pcs.data !== undefined && (
          <span className="ml-auto text-xs text-muted" role="status">
            {plural(pcs.data.total, "PC")}
            {filtered ? " match" : " enrolled"}
          </span>
        )}
      </FilterBar>

      {pcs.isPending ? (
        <LoadingState label="Loading the fleet" />
      ) : pcs.error !== null && pcs.error !== undefined ? (
        <ErrorState error={pcs.error} onRetry={() => void pcs.refetch()} />
      ) : pcs.data.pcs.length === 0 ? (
        <EmptyState
          icon={<Monitor className="size-6" />}
          title={filtered ? "No PC matches these filters" : "No PCs enrolled yet"}
          description={
            filtered
              ? "Nothing in the fleet matches the current search and status. Clear the filters to see every machine."
              : "Install the KRIDA agent on a gaming PC and enrol it with an enrolment token."
          }
          action={
            filtered ? (
              <Button
                variant="secondary"
                size="sm"
                onClick={() => set({ q: null, status: null, offset: 0 })}
              >
                Clear filters
              </Button>
            ) : undefined
          }
        />
      ) : (
        <div className="overflow-hidden rounded-xl border border-border bg-surface/95 shadow-[inset_0_1px_0_0_color-mix(in_srgb,white_4%,transparent),0_18px_40px_-32px_rgba(0,0,0,0.7)]">
          <Table>
            <Thead>
              <tr>
                <Th sort={sort === "name" ? dir : undefined} onSort={() => sortBy("name")}>
                  PC
                </Th>
                <Th
                  className="w-28"
                  sort={sort === "status" ? dir : undefined}
                  onSort={() => sortBy("status")}
                >
                  Status
                </Th>
                <Th
                  className="w-32"
                  sort={sort === "devices" ? dir : undefined}
                  onSort={() => sortBy("devices", "desc")}
                >
                  Devices
                </Th>
                <Th
                  className="w-28"
                  sort={sort === "alerts" ? dir : undefined}
                  onSort={() => sortBy("alerts", "desc")}
                >
                  Open alerts
                </Th>
                <Th
                  className="w-44"
                  sort={sort === "last_seen" ? dir : undefined}
                  onSort={() => sortBy("last_seen", "desc")}
                >
                  Last seen
                </Th>
                <Th className="w-36">Agent</Th>
              </tr>
            </Thead>
            <Tbody>
              {pcs.data.pcs.map((pc) => (
                <Tr key={pc.id}>
                  <Td className="whitespace-nowrap">
                    <Link to={`/pcs/${pc.id}`} className="group block focus-visible:outline-none">
                      <span className="block text-sm font-medium text-text group-hover:text-accent group-focus-visible:underline">
                        {pc.name}
                      </span>
                      <span className="mt-0.5 block text-xs text-muted">
                        {pc.location ?? "No location set"}
                      </span>
                    </Link>
                  </Td>
                  <Td>
                    <Badge tone={pc.status === "online" ? "success" : "neutral"} dot>
                      {pc.status}
                    </Badge>
                  </Td>
                  <Td>
                    <span className="numeric text-xs text-text">
                      {plural(pc.devices_present, "device")}
                    </span>
                  </Td>
                  <Td>
                    {pc.open_alerts > 0 ? (
                      <Badge tone="warning">{pc.open_alerts}</Badge>
                    ) : (
                      <span className="text-xs text-muted">None</span>
                    )}
                  </Td>
                  <Td>
                    <span className="text-xs text-muted">{formatRelative(pc.last_seen_at)}</span>
                  </Td>
                  <Td>
                    <span className="numeric text-xs text-muted">{pc.agent_version ?? "—"}</span>
                  </Td>
                </Tr>
              ))}
            </Tbody>
          </Table>
          <Pagination
            total={pcs.data.total}
            limit={pcs.data.limit}
            offset={pcs.data.offset}
            onChange={(next) => set({ offset: next === 0 ? null : next })}
            noun="PCs"
          />
        </div>
      )}
    </>
  );
}
