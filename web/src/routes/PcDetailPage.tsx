import { useQuery } from "@tanstack/react-query";
import { ArrowLeft, Monitor, Usb } from "lucide-react";
import { Link, useParams } from "react-router";

import { PageHeader } from "../components/PageHeader";
import { Badge } from "../components/ui/badge";
import { Card, CardHeader } from "../components/ui/card";
import { EmptyState, ErrorState, LoadingState } from "../components/ui/states";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/table";
import { queryKeys } from "../app/query";
import { api } from "../lib/api/client";
import { formatDateTime, formatRelative, humanise } from "../lib/format";

/** One PC: its vitals, the peripherals it reports, and its recent events. */
export function PcDetailPage() {
  const { id = "" } = useParams();
  const detail = useQuery({
    queryKey: queryKeys.pc(id),
    queryFn: () => api.pc(id),
    enabled: id !== "",
  });

  if (detail.isPending) return <LoadingState label="Loading the PC" />;
  if (detail.error !== null && detail.error !== undefined) {
    return <ErrorState error={detail.error} onRetry={() => void detail.refetch()} />;
  }

  const { pc, devices, events } = detail.data;

  return (
    <>
      <Link
        to="/pcs"
        className="mb-4 inline-flex items-center gap-1.5 text-xs text-muted hover:text-text focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
      >
        <ArrowLeft className="size-3.5" aria-hidden="true" />
        Fleet
      </Link>

      <PageHeader
        title={pc.name}
        description={pc.location ?? "No location recorded for this PC."}
        actions={
          <Badge tone={pc.status === "online" ? "success" : "neutral"} dot>
            {pc.status}
          </Badge>
        }
      />

      <Card>
        <CardHeader title="Vitals" />
        <dl className="grid grid-cols-2 gap-x-6 gap-y-3 px-5 py-4 text-xs sm:grid-cols-3 lg:grid-cols-6">
          <div>
            <dt className="text-muted">Operating system</dt>
            <dd className="mt-0.5 text-text">{pc.os_version ?? "—"}</dd>
          </div>
          <div>
            <dt className="text-muted">Agent</dt>
            <dd className="numeric mt-0.5 text-text">{pc.agent_version ?? "—"}</dd>
          </div>
          <div>
            <dt className="text-muted">Last seen</dt>
            <dd className="mt-0.5 text-text">{formatRelative(pc.last_seen_at)}</dd>
          </div>
          <div>
            <dt className="text-muted">Enrolled</dt>
            <dd className="mt-0.5 text-text">{formatDateTime(pc.enrolled_at)}</dd>
          </div>
          <div>
            <dt className="text-muted">Revoked</dt>
            <dd className="mt-0.5 text-text">{formatDateTime(pc.revoked_at)}</dd>
          </div>
          <div>
            <dt className="text-muted">Identifier</dt>
            <dd className="numeric mt-0.5 break-all text-text">{pc.id}</dd>
          </div>
        </dl>
      </Card>

      <Card className="mt-4">
        <CardHeader
          title="Peripherals"
          description={`${devices.filter((device) => device.present).length} present of ${devices.length} known.`}
          actions={<Usb className="size-4 text-muted" aria-hidden="true" />}
        />
        <div className="p-2">
          {devices.length === 0 ? (
            <EmptyState
              title="No peripherals reported"
              description="The agent has not sent an inventory yet, or this PC has none registered."
            />
          ) : (
            <Table>
              <Thead>
                <tr>
                  <Th>Device</Th>
                  <Th className="w-28">Category</Th>
                  <Th className="w-24">Present</Th>
                  <Th className="w-32">Port</Th>
                  <Th className="w-44">Last seen</Th>
                  <Th className="w-40">Identity</Th>
                </tr>
              </Thead>
              <Tbody>
                {devices.map((device) => (
                  <Tr key={device.id}>
                    <Td>
                      <span className="block text-sm text-text">{device.name}</span>
                      <span className="numeric mt-0.5 block text-[11px] text-muted">
                        {device.stable_key}
                      </span>
                    </Td>
                    <Td>
                      <span className="text-xs text-muted">{humanise(device.category)}</span>
                    </Td>
                    <Td>
                      <Badge tone={device.present ? "success" : "neutral"} dot>
                        {device.present ? "present" : "absent"}
                      </Badge>
                    </Td>
                    <Td>
                      <span className="text-xs text-muted">{device.port ?? "—"}</span>
                    </Td>
                    <Td>
                      <span className="text-xs text-muted">{formatRelative(device.last_seen)}</span>
                    </Td>
                    <Td>
                      <span className="numeric text-[11px] text-muted">
                        {device.vendor_id ?? "—"}:{device.product_id ?? "—"}
                      </span>
                    </Td>
                  </Tr>
                ))}
              </Tbody>
            </Table>
          )}
        </div>
      </Card>

      <Card className="mt-4">
        <CardHeader
          title="Recent events"
          description="The last fifty reports from this PC."
          actions={<Monitor className="size-4 text-muted" aria-hidden="true" />}
        />
        <div className="p-2">
          {events.length === 0 ? (
            <EmptyState title="No events yet" description="This PC has not reported anything." />
          ) : (
            <ul className="divide-y divide-border/70">
              {events.map((event) => (
                <li key={event.id} className="flex items-center gap-3 px-3 py-2">
                  <span className="w-40 shrink-0 text-[11px] text-muted">
                    {formatDateTime(event.occurred_at)}
                  </span>
                  <span className="numeric text-xs text-text">{event.kind}</span>
                  <span className="ml-auto truncate text-[11px] text-muted">
                    {event.device_name ?? ""}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </div>
      </Card>
    </>
  );
}
