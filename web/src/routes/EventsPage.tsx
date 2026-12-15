import { useQuery } from "@tanstack/react-query";
import { Activity, ArrowRight, FilterX } from "lucide-react";
import { Link, useSearchParams } from "react-router";

import { PageHeader } from "../components/PageHeader";
import { EmptyState, ErrorState, LoadingState } from "../components/ui/states";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/table";
import { Button } from "../components/ui/button";
import { queryKeys } from "../app/query";
import { api } from "../lib/api/client";
import { formatDateTime, humanise, plural } from "../lib/format";

const EVENT_KINDS = [
  "device_connected",
  "device_disconnected",
  "unknown_device",
  "agent_started",
  "agent_stopped",
  "agent_resync",
] as const;

const SELECT_CLASS =
  "h-9 rounded-md border border-border bg-surface px-2 text-xs text-text outline-none focus-visible:border-accent focus-visible:ring-2 focus-visible:ring-focus/40";

/** The event history, filtered by kind and PC. */
export function EventsPage() {
  const [params, setParams] = useSearchParams();
  const kind = params.get("kind") ?? "";
  const pcId = params.get("pc_id") ?? "";
  const cursor = params.get("cursor") ?? "";

  const pcs = useQuery({
    queryKey: queryKeys.pcs({ limit: 200 }),
    queryFn: () => api.pcs({ limit: 200 }),
  });
  const events = useQuery({
    queryKey: queryKeys.events(`${kind}|${pcId}|${cursor}`),
    queryFn: () =>
      api.events({
        kind: kind === "" ? undefined : kind,
        pcId: pcId === "" ? undefined : pcId,
        cursor: cursor === "" ? undefined : cursor,
        limit: 50,
      }),
  });

  const update = (name: string, value: string) => {
    const next = new URLSearchParams(params);
    if (value === "") next.delete(name);
    else next.set(name, value);
    // A new filter invalidates the keyset cursor; keeping it would page through
    // the previous result set and look like missing rows.
    if (name !== "cursor") next.delete("cursor");
    setParams(next, { replace: true });
  };

  const filtered = kind !== "" || pcId !== "";

  return (
    <>
      <PageHeader
        title="Events"
        description="The raw reports agents sent, kept as evidence. Filters compose; the page is keyset-paginated so a busy minute cannot skip a row."
      />

      <div className="mb-4 flex flex-wrap items-end gap-3">
        <label className="flex flex-col gap-1 text-[11px] font-semibold uppercase tracking-wider text-muted">
          Kind
          <select
            className={SELECT_CLASS}
            value={kind}
            onChange={(event) => update("kind", event.target.value)}
          >
            <option value="">Every kind</option>
            {EVENT_KINDS.map((value) => (
              <option key={value} value={value}>
                {humanise(value)}
              </option>
            ))}
          </select>
        </label>

        <label className="flex flex-col gap-1 text-[11px] font-semibold uppercase tracking-wider text-muted">
          PC
          <select
            className={SELECT_CLASS}
            value={pcId}
            onChange={(event) => update("pc_id", event.target.value)}
          >
            <option value="">Every PC</option>
            {(pcs.data?.pcs ?? []).map((pc) => (
              <option key={pc.id} value={pc.id}>
                {pc.name}
              </option>
            ))}
          </select>
        </label>

        {filtered && (
          <Button
            variant="ghost"
            size="sm"
            onClick={() => setParams({}, { replace: true })}
          >
            <FilterX className="size-3.5" aria-hidden="true" />
            Clear filters
          </Button>
        )}
      </div>

      {events.isPending ? (
        <LoadingState label="Loading events" />
      ) : events.error !== null && events.error !== undefined ? (
        <ErrorState error={events.error} onRetry={() => void events.refetch()} />
      ) : events.data.events.length === 0 ? (
        <EmptyState
          icon={<Activity className="size-6" />}
          title={filtered ? "Nothing matches these filters" : "No events recorded"}
          description={
            filtered
              ? "Try a different kind or PC; the history only contains what the agents actually reported."
              : "Once an agent reports, its events appear here and in the PC's history."
          }
        />
      ) : (
        <>
          <div className="overflow-hidden rounded-lg border border-border bg-surface">
            <Table>
              <Thead>
                <tr>
                  <Th className="w-44">Occurred</Th>
                  <Th className="w-40">Kind</Th>
                  <Th>PC</Th>
                  <Th className="w-48">Device</Th>
                  <Th className="w-24">Received</Th>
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
                    <Td>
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
                    <Td className="whitespace-nowrap">
                      <span className="text-[11px] text-muted">
                        {formatDateTime(event.received_at)}
                      </span>
                    </Td>
                  </Tr>
                ))}
              </Tbody>
            </Table>
          </div>

          <div className="mt-3 flex items-center justify-between">
            <p className="text-xs text-muted">
              Showing {plural(events.data.events.length, "event")}.
            </p>
            <div className="flex gap-2">
              {cursor !== "" && (
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => update("cursor", "")}
                >
                  First page
                </Button>
              )}
              {events.data.next_cursor !== null && (
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => update("cursor", events.data.next_cursor ?? "")}
                >
                  Next page
                  <ArrowRight className="size-3.5" aria-hidden="true" />
                </Button>
              )}
            </div>
          </div>
        </>
      )}
    </>
  );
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
