import { useQuery } from "@tanstack/react-query";
import { ScrollText } from "lucide-react";

import { PageHeader } from "../components/PageHeader";
import { Badge } from "../components/ui/badge";
import { useAuth } from "../app/auth";
import { queryKeys } from "../app/query";
import { api } from "../lib/api/client";
import { formatDateTime, humanise } from "../lib/format";
import {
  EmptyState,
  ErrorState,
  LoadingState,
  PermissionDenied,
} from "../components/ui/states";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/table";

/** The administrative audit trail, restricted to operators who may read it. */
export function AuditPage() {
  const { can } = useAuth();
  const allowed = can("view_audit");

  const audit = useQuery({
    queryKey: queryKeys.audit,
    queryFn: () => api.audit(100),
    enabled: allowed,
  });

  return (
    <>
      <PageHeader
        title="Audit"
        description="Who did what, and when. The server writes this; nothing in the dashboard can edit or delete an entry."
      />

      {!allowed ? (
        <PermissionDenied permission="view_audit" />
      ) : audit.isPending ? (
        <LoadingState label="Loading the audit trail" />
      ) : audit.error !== null && audit.error !== undefined ? (
        <ErrorState error={audit.error} onRetry={() => void audit.refetch()} />
      ) : audit.data.entries.length === 0 ? (
        <EmptyState
          icon={<ScrollText className="size-6" />}
          title="Nothing recorded yet"
          description="Sign-ins, alert changes and administrative actions appear here."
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
        </div>
      )}
    </>
  );
}
