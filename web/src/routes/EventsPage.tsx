import { useQuery } from "@tanstack/react-query";
import { Activity, ArrowRight, Download, FilterX } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router";
import { Sheet } from "glisse";
import type { SheetSnapPoint } from "glisse";

import { PageHeader } from "../components/PageHeader";
import { useAuth } from "../app/auth";
import { queryKeys } from "../app/query";
import { Button } from "../components/ui/button";
import { GlassLinkButton } from "../components/ui/glass-link-button";
import { TableSkeleton } from "../components/ui/loading-skeletons";
import { EmptyState, ErrorState } from "../components/ui/states";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/data-table";
import { FilterBar, SearchInput, Select } from "../components/ui/toolbar";
import { api, eventsExportPath } from "../lib/api/client";
import type { EventFilters } from "../lib/api/client";
import type { EventRecord } from "../lib/api/schemas";
import { formatDateTime, humanise, plural } from "../lib/format";
import { useUrlFilters } from "../lib/useUrlFilters";

const EVENT_KINDS = [
  "device_connected",
  "device_disconnected",
  "unknown_device",
  "agent_started",
  "agent_stopped",
  "agent_resync",
] as const;

const KIND_OPTIONS = [
  { value: "all", label: "Every kind" },
  ...EVENT_KINDS.map((kind) => ({ value: kind, label: humanise(kind) })),
] as const;

/** The event history, searched, filtered by kind and paged by cursor. */
export function EventsPage() {
  const { get, set } = useUrlFilters();
  const { can } = useAuth();
  const [selected, setSelected] = useState<EventRecord | null>(null);

  const kind = get("kind");
  const pcId = get("pc_id");
  const search = get("q");
  const cursor = get("cursor");

  const pcs = useQuery({
    queryKey: queryKeys.pcs({ limit: 200 }),
    queryFn: () => api.pcs({ limit: 200 }),
  });

  const filters: EventFilters = {
    kind: kind === "" ? undefined : kind,
    pcId: pcId === "" ? undefined : pcId,
    q: search === "" ? undefined : search,
    cursor: cursor === "" ? undefined : cursor,
    limit: 50,
  };
  const events = useQuery({
    queryKey: queryKeys.events(`${kind}|${pcId}|${search}|${cursor}`),
    queryFn: () => api.events(filters),
  });

  /** A new filter invalidates the cursor, which belongs to the previous page. */
  const update = (patch: Record<string, string | null>) => {
    set({ ...patch, cursor: null });
  };

  const filtered = kind !== "" || pcId !== "" || search !== "";
  const canExport = can("export_data");

  return (
    <>
      <PageHeader
        title="Events"
        description="The raw reports agents sent, kept as evidence. Filters compose; the page is keyset-paginated so a busy minute cannot skip a row."
        actions={
          canExport ? (
            <GlassLinkButton variant="secondary" size="sm">
              <a href={eventsExportPath(filters)} download>
                <Download className="size-3.5" aria-hidden="true" />
                Export CSV
              </a>
            </GlassLinkButton>
          ) : undefined
        }
      />

      <FilterBar label="Filter the event history">
        <SearchInput
          label="Search the event history"
          placeholder="PC, kind or device"
          value={search}
          onChange={(value) => update({ q: value === "" ? null : value })}
          className="w-64"
        />
        <Select
          label="Kind"
          value={kind === "" ? "all" : (kind as (typeof EVENT_KINDS)[number])}
          options={KIND_OPTIONS}
          onChange={(value) => update({ kind: value === "all" ? null : value })}
        />
        <Select
          label="PC"
          value={pcId === "" ? "all" : pcId}
          options={[
            { value: "all", label: "Every PC" },
            ...(pcs.data?.pcs ?? []).map((pc) => ({ value: pc.id, label: pc.name })),
          ]}
          onChange={(value) => update({ pc_id: value === "all" ? null : value })}
        />
        {filtered && (
          <Button
            variant="ghost"
            size="sm"
            onClick={() => set({ kind: null, pc_id: null, q: null, cursor: null })}
          >
            <FilterX className="size-3.5" aria-hidden="true" />
            Clear filters
          </Button>
        )}
      </FilterBar>

      {events.isPending ? (
        <TableSkeleton label="Loading events" rows={8} />
      ) : events.error !== null && events.error !== undefined ? (
        <ErrorState error={events.error} onRetry={() => void events.refetch()} />
      ) : events.data.events.length === 0 ? (
        <EmptyState
          icon={<Activity className="size-6" />}
          title={filtered ? "Nothing matches these filters" : "No events recorded"}
          description={
            filtered
              ? "Try a different kind, PC or search term; the history only contains what the agents actually reported."
              : retentionNote(events.data.retention)
          }
        />
      ) : (
        <>
          <div className="panel overflow-hidden">
            <Table>
              <Thead>
                <tr>
                  <Th className="w-40">Occurred</Th>
                  <Th>Kind</Th>
                  <Th className="min-w-32">PC</Th>
                  <Th className="min-w-32">Device</Th>
                  <Th className="w-24">
                    <span className="sr-only">Inspect</span>
                  </Th>
                </tr>
              </Thead>
              <Tbody>
                {events.data.events.map((event) => (
                  <Tr key={event.id}>
                    <Td className="whitespace-nowrap">
                      <span className="numeric text-xs text-text">
                        {formatDateTime(event.occurred_at)}
                      </span>
                    </Td>
                    <Td className="whitespace-nowrap">
                      <span className="numeric text-xs text-text">{event.kind}</span>
                    </Td>
                    <Td className="whitespace-nowrap">
                      <Link
                        to={`/pcs/${event.pc_id}`}
                        className="text-xs text-muted hover:text-text focus-visible:outline-none focus-visible:underline"
                      >
                        {event.pc_name}
                      </Link>
                    </Td>
                    <Td>
                      <span className="text-xs text-muted">{deviceLabel(event.payload)}</span>
                    </Td>
                    <Td>
                      <Button variant="ghost" size="sm" onClick={() => setSelected(event)}>
                        Inspect
                      </Button>
                    </Td>
                  </Tr>
                ))}
              </Tbody>
            </Table>
          </div>

          <div className="mt-3 flex flex-wrap items-center justify-between gap-2">
            <p className="text-xs text-muted">
              Showing {plural(events.data.events.length, "event")}. {retentionNote(events.data.retention)}
              {canExport
                ? ` Exports stop at ${events.data.export_limit.toLocaleString()} rows and a shortened file ends with a TRUNCATED row, so narrow the filters for a file that holds everything.`
                : ""}
            </p>
            <div className="flex gap-2">
              {cursor !== "" && (
                <Button variant="ghost" size="sm" onClick={() => set({ cursor: null })}>
                  First page
                </Button>
              )}
              {events.data.next_cursor !== null && (
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => set({ cursor: events.data.next_cursor ?? null })}
                >
                  Next page
                  <ArrowRight className="size-3.5" aria-hidden="true" />
                </Button>
              )}
            </div>
          </div>
        </>
      )}

      {selected !== null && <EventDialog event={selected} onClose={() => setSelected(null)} />}
    </>
  );
}

/** One event's full report, as the agent sent it: a sheet that drags up over the table. */
function EventDialog({ event, onClose }: { event: EventRecord; onClose: () => void }) {
  const [snap, setSnap] = useState<SheetSnapPoint | null>(0.62);
  return (
    <Sheet
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title="Event report"
      closeButton
      handle
      fullWidth
      snapPoints={[0.62, 0.94]}
      activeSnapPoint={snap}
      setActiveSnapPoint={setSnap}
      aria-label={`Event report: ${event.kind} on ${event.pc_name}`}
    >
      <div className="mx-auto w-full max-w-3xl px-5 pb-8 pt-1 sm:px-7">
        <p className="mb-4 text-xs leading-relaxed text-muted">
          <span className="numeric text-text">{event.kind}</span> on {event.pc_name} at{" "}
          {formatDateTime(event.occurred_at)}. Drag the handle or swipe down to dismiss.
        </p>
        <dl className="mb-4 grid grid-cols-1 gap-x-6 gap-y-3 text-xs sm:grid-cols-2">
          <div>
            <dt className="text-muted">Event</dt>
            <dd className="numeric mt-0.5 break-all text-text">{event.id}</dd>
          </div>
          <div>
            <dt className="text-muted">Received</dt>
            <dd className="mt-0.5 text-text">{formatDateTime(event.received_at)}</dd>
          </div>
          <div>
            <dt className="text-muted">Device</dt>
            <dd className="numeric mt-0.5 break-all text-text">{event.device_id ?? "-"}</dd>
          </div>
          <div>
            <dt className="text-muted">PC</dt>
            <dd className="mt-0.5 text-text">
              <Link
                to={`/pcs/${event.pc_id}`}
                className="text-muted hover:text-text focus-visible:underline"
              >
                {event.pc_name}
              </Link>
            </dd>
          </div>
        </dl>
        <p className="mb-1 text-xs font-medium text-muted">Payload</p>
        <pre className="max-h-80 overflow-auto rounded-xl border border-border bg-surface-2 p-3 text-[11px] leading-relaxed text-text">
          {JSON.stringify(event.payload, null, 2)}
        </pre>
      </div>
    </Sheet>
  );
}

/** States how much history still exists, so an empty page is not misread. */
function retentionNote(retention: {
  days: number;
  oldest_occurred_at: string | null;
}): string {
  if (retention.oldest_occurred_at === null) {
    return "This server has recorded no events yet.";
  }
  return `History is retained for ${String(retention.days)} days; the oldest stored event is from ${formatDateTime(
    retention.oldest_occurred_at,
  )}.`;
}

/**
 * Pulls a device name out of an event payload.
 *
 * The payload is the agent's own report and is `unknown` at the schema level,
 * so this reads it defensively and shows nothing rather than "[object Object]".
 */
function deviceLabel(payload: unknown): string {
  if (typeof payload !== "object" || payload === null) return "—";
  const device = (payload as { device?: unknown }).device;
  if (typeof device !== "object" || device === null) return "—";
  const name = (device as { name?: unknown }).name;
  return typeof name === "string" ? name : "—";
}
