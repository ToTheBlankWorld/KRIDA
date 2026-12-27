import { useQuery } from "@tanstack/react-query";
import { Download, FilterX, ScrollText } from "lucide-react";

import { PageHeader } from "../components/PageHeader";
import { useAuth } from "../app/auth";
import { queryKeys } from "../app/query";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { DateReelFilter } from "../components/ui/date-reel-filter";
import { LinkButton } from "../components/ui/link-button";
import { Pagination } from "../components/ui/pagination";
import { FilterBar, SearchInput } from "../components/ui/toolbar";
import { TableSkeleton } from "../components/ui/loading-skeletons";
import {
  EmptyState,
  ErrorState,
  PermissionDenied,
} from "../components/ui/states";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/data-table";
import { api, auditExportPath } from "../lib/api/client";
import type { AuditFilters } from "../lib/api/client";
import { dayBounds } from "../lib/dateRange";
import { formatDateTime, humanise } from "../lib/format";
import { useUrlFilters } from "../lib/useUrlFilters";
import { readNumberParam } from "../lib/urlFilters";

const PAGE_SIZE = 50;

/**
 * The administrative audit trail.
 *
 * Restricted to operators who may read it, and the export to those who may take
 * a copy: reading a screen and removing evidence from the building are separate
 * decisions. The trail is not paged by a cursor because it is ordered by an
 * immutable `created_at`, so an offset page cannot skip an entry while an
 * operator reads the previous one.
 */
export function AuditPage() {
  const { can } = useAuth();
  const allowed = can("view_audit");
  const { params, get, set } = useUrlFilters();

  const search = get("q");
  const fromDay = get("since");
  const toDay = get("until");
  const offset = readNumberParam(params, "offset", 0);
  // A date input yields a calendar day; the endpoint compares instants. An
  // unparseable day is treated as no bound rather than as a silent 1970 filter.
  const bounds = {
    since: fromDay === "" ? undefined : (dayBounds(fromDay)?.since ?? undefined),
    until: toDay === "" ? undefined : (dayBounds(toDay)?.until ?? undefined),
  };
  const filters: AuditFilters = {
    q: search === "" ? undefined : search,
    since: bounds.since,
    until: bounds.until,
    limit: PAGE_SIZE,
    offset,
  };

  const audit = useQuery({
    queryKey: [...queryKeys.audit, `${search}|${fromDay}|${toDay}|${offset}`],
    queryFn: () => api.audit(filters),
    enabled: allowed,
  });

  const canExport = can("export_data");
  const filtered = search !== "" || fromDay !== "" || toDay !== "";
  const truncated =
    audit.data !== undefined && audit.data.total > audit.data.export_limit;

  return (
    <>
      <PageHeader
        title="Audit"
        index="02 / Records"
        description="Who did what, and when. The server writes this; nothing in the dashboard can edit or delete an entry, and the trail is never purged."
        actions={
          allowed && canExport ? (
            <LinkButton variant="secondary" size="sm">
              <a href={auditExportPath(filters)} download>
                <Download className="size-3.5" aria-hidden="true" />
                Export CSV
              </a>
            </LinkButton>
          ) : undefined
        }
      />

      {!allowed ? (
        <PermissionDenied permission="view_audit" />
      ) : (
        <>
          <FilterBar label="Filter the audit trail">
            <SearchInput
              label="Search the audit trail"
              placeholder="Action or detail"
              value={search}
              onChange={(value) => set({ q: value === "" ? null : value, offset: 0 })}
              className="w-64"
            />
            <DateReelFilter
              label="From"
              value={fromDay}
              onChange={(value) => set({ since: value === "" ? null : value, offset: 0 })}
            />
            <DateReelFilter
              label="To"
              value={toDay}
              onChange={(value) => set({ until: value === "" ? null : value, offset: 0 })}
            />
            {filtered || offset > 0 ? (
              <Button
                variant="ghost"
                size="sm"
                onClick={() => set({ q: null, since: null, until: null, offset: 0 })}
              >
                <FilterX className="size-3.5" aria-hidden="true" />
                Clear filters
              </Button>
            ) : null}
          </FilterBar>

          {audit.isPending ? (
            <TableSkeleton label="Loading the audit trail" rows={10} />
          ) : audit.error !== null && audit.error !== undefined ? (
            <ErrorState error={audit.error} onRetry={() => void audit.refetch()} />
          ) : audit.data.entries.length === 0 ? (
            <EmptyState
              icon={<ScrollText className="size-6" />}
              title={filtered ? "Nothing matches these filters" : "Nothing recorded yet"}
              description={
                filtered
                  ? "Try a different action code, a word from the structured detail, or a wider date range."
                  : "Sign-ins, alert changes and administrative actions appear here."
              }
            />
          ) : (
            <div className="panel overflow-hidden">
              <Table>
                <Thead>
                  <tr>
                    <Th className="w-44">When</Th>
                    <Th className="w-36">Actor</Th>
                    <Th>Action</Th>
                    <Th className="w-56">Target</Th>
                  </tr>
                </Thead>
                <Tbody>
                  {audit.data.entries.map((entry) => (
                    <Tr key={entry.id}>
                      <Td className="whitespace-nowrap">
                        <span className="numeric text-xs text-text">
                          {formatDateTime(entry.created_at)}
                        </span>
                      </Td>
                      <Td className="whitespace-nowrap">
                        <Badge tone={entry.actor_kind === "user" ? "accent" : "neutral"}>
                          {entry.actor_kind}
                        </Badge>
                        <span className="mt-1 block max-w-40 truncate text-[11px] text-muted">
                          {entry.actor_email ?? "—"}
                        </span>
                      </Td>
                      <Td className="whitespace-nowrap">
                        <span className="numeric text-xs text-text">{entry.action}</span>
                      </Td>
                      <Td>
                        <span className="text-xs text-muted">
                          {entry.target_type === null
                            ? humanise(entry.action.split(".")[0] ?? "")
                            : `${humanise(entry.target_type)} ${entry.target_id ?? ""}`.trim()}
                        </span>
                      </Td>
                    </Tr>
                  ))}
                </Tbody>
              </Table>
              <Pagination
                total={audit.data.total}
                limit={audit.data.limit}
                offset={audit.data.offset}
                onChange={(next) => set({ offset: next === 0 ? null : next })}
                noun="entries"
              />
            </div>
          )}

          <p className="mt-3 text-xs text-muted">
            {audit.data?.retention.oldest_created_at === null ||
            audit.data === undefined
              ? "The trail is kept as evidence and is never purged."
              : `The trail is kept as evidence and is never purged; the oldest entry is from ${formatDateTime(
                  audit.data.retention.oldest_created_at,
                )}.`}
          </p>

          {truncated && canExport && (
            <p className="mt-1 text-xs text-warning" role="status">
              This filter matches {audit.data.total.toLocaleString()} entries. The CSV
              stops at {audit.data.export_limit.toLocaleString()} rows and marks a
              shortened file with a TRUNCATED row, so narrow the date range or the
              search before exporting.
            </p>
          )}
        </>
      )}
    </>
  );
}
