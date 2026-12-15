import { useQuery } from "@tanstack/react-query";
import { Download, FilterX, ScrollText } from "lucide-react";

import { PageHeader } from "../components/PageHeader";
import { useAuth } from "../app/auth";
import { queryKeys } from "../app/query";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Pagination } from "../components/ui/pagination";
import { FilterBar, SearchInput } from "../components/ui/toolbar";
import {
  EmptyState,
  ErrorState,
  LoadingState,
  PermissionDenied,
} from "../components/ui/states";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/table";
import { api, auditExportPath } from "../lib/api/client";
import type { AuditFilters } from "../lib/api/client";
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
  const offset = readNumberParam(params, "offset", 0);
  const filters: AuditFilters = {
    q: search === "" ? undefined : search,
    limit: PAGE_SIZE,
    offset,
  };

  const audit = useQuery({
    queryKey: [...queryKeys.audit, `${search}|${offset}`],
    queryFn: () => api.audit(filters),
    enabled: allowed,
  });

  const canExport = can("export_data");

  return (
    <>
      <PageHeader
        title="Audit"
        description="Who did what, and when. The server writes this; nothing in the dashboard can edit or delete an entry, and the trail is never purged."
        actions={
          allowed && canExport ? (
            <Button asChild variant="secondary" size="sm">
              <a href={auditExportPath(filters)} download>
                <Download className="size-3.5" aria-hidden="true" />
                Export CSV
              </a>
            </Button>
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
            {(search !== "" || offset > 0) && (
              <Button variant="ghost" size="sm" onClick={() => set({ q: null, offset: 0 })}>
                <FilterX className="size-3.5" aria-hidden="true" />
                Clear filters
              </Button>
            )}
          </FilterBar>

          {audit.isPending ? (
            <LoadingState label="Loading the audit trail" />
          ) : audit.error !== null && audit.error !== undefined ? (
            <ErrorState error={audit.error} onRetry={() => void audit.refetch()} />
          ) : audit.data.entries.length === 0 ? (
            <EmptyState
              icon={<ScrollText className="size-6" />}
              title={search === "" ? "Nothing recorded yet" : "Nothing matches this search"}
              description={
                search === ""
                  ? "Sign-ins, alert changes and administrative actions appear here."
                  : "Try a different action code or a word from the structured detail."
              }
            />
          ) : (
            <div className="overflow-hidden rounded-lg border border-border bg-surface">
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
        </>
      )}
    </>
  );
}
