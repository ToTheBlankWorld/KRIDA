import { useQuery } from "@tanstack/react-query";
import { ArrowLeft, Monitor, PackagePlus, Usb } from "lucide-react";
import { useState } from "react";
import { Link, useParams } from "react-router";

import { PageHeader } from "../components/PageHeader";
import { HealthCard } from "../components/health/HealthCard";
import { AssetStateBadge, ObservationBadge } from "../components/inventory/badges";
import { AssetDialog } from "../components/inventory/AssetDialog";
import type { RegisterPrefill } from "../components/inventory/AssetDialog";
import { PcSessionCard } from "../components/sessions/PcSessionCard";
import { useAuth } from "../app/auth";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Card, CardHeader } from "../components/ui/panel";
import { DetailSkeleton } from "../components/ui/loading-skeletons";
import { EmptyState, ErrorState } from "../components/ui/states";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/data-table";
import { queryKeys } from "../app/query";
import { api } from "../lib/api/client";
import { formatDateTime, formatRelative, humanise } from "../lib/format";

/** The serial a device reports, or an empty string when its identity is weaker. */
function deviceSerial(stableKey: string): string {
  const [tier, ...rest] = stableKey.split(":");
  return tier === "serial" ? rest.join(":") : "";
}

/** One PC: its vitals, the peripherals it reports, the register, and its recent events. */
export function PcDetailPage() {
  const { id = "" } = useParams();
  const { can } = useAuth();
  const [prefill, setPrefill] = useState<RegisterPrefill | null>(null);
  const detail = useQuery({
    queryKey: queryKeys.pc(id),
    queryFn: () => api.pc(id),
    enabled: id !== "",
  });

  if (detail.isPending) return <DetailSkeleton label="Loading the PC" />;
  if (detail.error !== null && detail.error !== undefined) {
    return <ErrorState error={detail.error} onRetry={() => void detail.refetch()} />;
  }

  const { pc, devices, assets, events } = detail.data;
  const canManage = can("manage_devices");
  const registeredSerials = new Set(
    assets.map((asset) => (asset.serial ?? "").toLowerCase()).filter((serial) => serial !== ""),
  );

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
        index="01 / Monitor / Fleet"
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

      <PcSessionCard pcId={pc.id} pcName={pc.name} />

      <HealthCard pcId={pc.id} />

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
                  {canManage && <Th className="w-28">Register</Th>}
                </tr>
              </Thead>
              <Tbody>
                {devices.map((device) => {
                  const serial = deviceSerial(device.stable_key);
                  const registered = serial !== "" && registeredSerials.has(serial.toLowerCase());
                  return (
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
                      {canManage && (
                        <Td>
                          {registered ? (
                            <Badge tone="neutral">In register</Badge>
                          ) : serial === "" ? (
                            // Nothing to match on: a port-only device cannot be
                            // tracked across machines, so registering it would
                            // create a row the register could never verify.
                            <span className="text-[11px] text-muted" title="No serial reported">
                              No serial
                            </span>
                          ) : (
                            <Button
                              variant="secondary"
                              size="sm"
                              onClick={() =>
                                setPrefill({
                                  deviceId: device.id,
                                  label: device.name,
                                  category: device.category,
                                  serial,
                                  pcId: pc.id,
                                  pcName: pc.name,
                                })
                              }
                            >
                              <PackagePlus className="size-3.5" aria-hidden="true" />
                              Register
                            </Button>
                          )}
                        </Td>
                      )}
                    </Tr>
                  );
                })}
              </Tbody>
            </Table>
          )}
        </div>
      </Card>

      <Card className="mt-4">
        <CardHeader
          title="Registered to this PC"
          description="The units the register assigns here, with what the fleet says about each."
          actions={
            <Link
              to={`/inventory?pc_id=${pc.id}`}
              className="text-xs text-muted hover:text-text focus-visible:outline-none focus-visible:underline"
            >
              Open inventory
            </Link>
          }
        />
        <div className="p-2">
          {assets.length === 0 ? (
            <EmptyState
              title="Nothing is assigned here"
              description="Register a peripheral the fleet reports, or assign one from the inventory."
            />
          ) : (
            <Table>
              <Thead>
                <tr>
                  <Th>Peripheral</Th>
                  <Th className="w-32">Category</Th>
                  <Th className="w-28">State</Th>
                  <Th className="w-44">Observation</Th>
                  <Th className="w-40">Assigned</Th>
                </tr>
              </Thead>
              <Tbody>
                {assets.map((asset) => (
                  <Tr key={asset.id}>
                    <Td className="whitespace-nowrap">
                      <span className="block text-sm text-text">{asset.label}</span>
                      <span className="numeric mt-0.5 block text-[11px] text-muted">
                        {asset.serial ?? "No serial"}
                      </span>
                    </Td>
                    <Td>
                      <span className="text-xs text-muted">{humanise(asset.category)}</span>
                    </Td>
                    <Td>
                      <AssetStateBadge state={asset.state} />
                    </Td>
                    <Td>
                      <ObservationBadge observation={asset.observation} />
                    </Td>
                    <Td>
                      <span className="text-xs text-muted">{formatDateTime(asset.assigned_at)}</span>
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

      {prefill !== null && (
        <AssetDialog
          prefill={prefill}
          onOpenChange={(open) => {
            if (!open) setPrefill(null);
          }}
        />
      )}
    </>
  );
}
