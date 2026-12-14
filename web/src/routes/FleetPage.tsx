import { useQuery } from "@tanstack/react-query";
import { Monitor } from "lucide-react";
import { Link } from "react-router";

import { PageHeader } from "../components/PageHeader";
import { Badge } from "../components/ui/badge";
import { EmptyState, ErrorState, LoadingState } from "../components/ui/states";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/table";
import { queryKeys } from "../app/query";
import { api } from "../lib/api/client";
import { formatRelative, plural } from "../lib/format";

/** Every enrolled PC and its current status. */
export function FleetPage() {
  const pcs = useQuery({ queryKey: queryKeys.pcs, queryFn: api.pcs });

  return (
    <>
      <PageHeader
        title="Fleet"
        description="Each gaming PC that has enrolled an agent with this server. Status is decided by the heartbeat, not by the last event alone."
      />

      {pcs.isPending ? (
        <LoadingState label="Loading the fleet" />
      ) : pcs.error !== null && pcs.error !== undefined ? (
        <ErrorState error={pcs.error} onRetry={() => void pcs.refetch()} />
      ) : pcs.data.pcs.length === 0 ? (
        <EmptyState
          icon={<Monitor className="size-6" />}
          title="No PCs enrolled yet"
          description="Install the KRIDA agent on a gaming PC and enrol it with an enrolment token."
        />
      ) : (
        <div className="overflow-hidden rounded-lg border border-border bg-surface">
          <Table>
            <Thead>
              <tr>
                <Th>PC</Th>
                <Th className="w-28">Status</Th>
                <Th className="w-32">Devices</Th>
                <Th className="w-28">Open alerts</Th>
                <Th className="w-44">Last seen</Th>
                <Th className="w-36">Agent</Th>
              </tr>
            </Thead>
            <Tbody>
              {pcs.data.pcs.map((pc) => (
                <Tr key={pc.id}>
                  <Td className="whitespace-nowrap">
                    <Link
                      to={`/pcs/${pc.id}`}
                      className="group block focus-visible:outline-none"
                    >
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
                    <span className="text-xs text-muted">
                      {formatRelative(pc.last_seen_at)}
                    </span>
                  </Td>
                  <Td>
                    <span className="numeric text-xs text-muted">
                      {pc.agent_version ?? "—"}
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
