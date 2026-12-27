import { useQuery } from "@tanstack/react-query";
import { MoreHorizontal, Play, Timer, X } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router";

import { useAuth } from "../app/auth";
import { queryKeys } from "../app/query";
import { PageHeader } from "../components/PageHeader";
import { EndSessionDialog } from "../components/sessions/EndSessionDialog";
import { ExtendSessionDialog } from "../components/sessions/ExtendSessionDialog";
import { SessionDetailDialog } from "../components/sessions/SessionDetailDialog";
import { StartSessionDialog } from "../components/sessions/StartSessionDialog";
import { GlassButton } from "../components/liquid-glass/glass-button";
import {
  GlassDropdownMenu,
  GlassDropdownMenuContent,
  GlassDropdownMenuItem,
  GlassDropdownMenuSeparator,
  GlassDropdownMenuTrigger,
} from "../components/liquid-glass/glass-dropdown-menu";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Pagination } from "../components/ui/pagination";
import { TableSkeleton } from "../components/ui/loading-skeletons";
import { EmptyState, ErrorState } from "../components/ui/states";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/data-table";
import { FilterBar, SearchInput, Select } from "../components/ui/toolbar";
import { api } from "../lib/api/client";
import type { SessionFilters } from "../lib/api/client";
import type { CustomerSession } from "../lib/api/schemas";
import { formatDateTime, formatRelative, formatSeconds, plural } from "../lib/format";
import { sessionTiming } from "../lib/session";
import { readNumberParam } from "../lib/urlFilters";
import { useUrlFilters } from "../lib/useUrlFilters";
import { cn } from "../lib/cn";

const PAGE_SIZE = 25;

const STATES = [
  { value: "active", label: "Active" },
  { value: "ended", label: "Ended" },
  { value: "all", label: "Any state" },
] as const;

type StateFilter = (typeof STATES)[number]["value"];

function stateOrActive(value: string): StateFilter {
  return STATES.find((state) => state.value === value)?.value ?? "active";
}

/**
 * The desk board: who is sitting at which machine, for how long, and what the
 * last equipment check found.
 *
 * The default filter is "active" rather than "everything", because the question
 * this screen answers all day is "who is on the floor now". History is one
 * keystroke away and is what the duration report is built from.
 */
export function SessionsPage() {
  const { can } = useAuth();
  const { params, get, set } = useUrlFilters();

  const canManage = can("manage_sessions");

  const search = get("q");
  const state = stateOrActive(get("state"));
  const offset = readNumberParam(params, "offset", 0);

  const filters: SessionFilters = {
    state: state === "all" ? undefined : state,
    q: search === "" ? undefined : search,
    limit: PAGE_SIZE,
    offset,
  };

  const sessions = useQuery({
    queryKey: queryKeys.sessions(filters),
    queryFn: () => api.sessions(filters),
  });

  const [starting, setStarting] = useState(false);
  const [viewing, setViewing] = useState<CustomerSession | null>(null);
  const [extending, setExtending] = useState<CustomerSession | null>(null);
  const [ending, setEnding] = useState<CustomerSession | null>(null);

  const close = (open: boolean) => {
    if (!open) setViewing(null);
  };

  return (
    <>
      <PageHeader
        index="01 / Monitor"
        title="Sessions"
        description="Rentals of a gaming PC. A session records the customer label and the booked length; it never restricts the machine."
        actions={
          canManage ? (
            <GlassButton
              size="sm"
              material="tinted"
              className="bg-accent font-semibold text-accent-text"
              onClick={() => setStarting(true)}
            >
              <Play className="size-3.5" aria-hidden="true" />
              Start session
            </GlassButton>
          ) : undefined
        }
      />

      <FilterBar label="Filter the sessions">
        <SearchInput
          label="Search the sessions"
          placeholder="Customer or desk"
          value={search}
          onChange={(value) => set({ q: value, offset: 0 })}
          className="w-56"
        />
        <Select
          label="State"
          value={state}
          options={STATES}
          onChange={(value) => set({ state: value === "active" ? null : value, offset: 0 })}
        />
        {search !== "" && (
          <Button variant="ghost" size="sm" onClick={() => set({ q: null, offset: 0 })}>
            <X className="size-3.5" aria-hidden="true" />
            Clear search
          </Button>
        )}
        {sessions.data !== undefined && sessions.data.total > 0 && (
          <span className="ml-auto text-xs text-muted" role="status">
            {plural(sessions.data.total, "session")} · {sessions.data.active} active ·{" "}
            {formatSeconds(sessions.data.average_secs)} average
          </span>
        )}
      </FilterBar>

      {sessions.isPending ? (
        <TableSkeleton label="Loading the session board" rows={6} />
      ) : sessions.error !== null && sessions.error !== undefined ? (
        <ErrorState error={sessions.error} onRetry={() => void sessions.refetch()} />
      ) : sessions.data.sessions.length === 0 ? (
        <EmptyState
          icon={<Timer className="size-6" />}
          title={state === "active" ? "Nobody is on the floor" : "No session matches this filter"}
          description={
            state === "active"
              ? "Start a session when a customer sits down; the board shows who is on which machine until the desk ends it."
              : "Nothing matches the current search and state filter."
          }
          action={
            state === "active" && canManage ? (
              <Button variant="secondary" size="sm" onClick={() => setStarting(true)}>
                Start the first session
              </Button>
            ) : undefined
          }
        />
      ) : (
        <div className="panel overflow-hidden">
          <Table>
            <Thead>
              <tr>
                <Th>Customer</Th>
                <Th className="w-40">PC</Th>
                <Th className="w-28">Started</Th>
                <Th className="w-28">Duration</Th>
                <Th className="w-44">Booked end</Th>
                {canManage && (
                  <Th className="w-12">
                    <span className="sr-only">Actions</span>
                  </Th>
                )}
              </tr>
            </Thead>
            <Tbody>
              {sessions.data.sessions.map((session) => {
                const timing = sessionTiming(session);
                return (
                  <Tr key={session.id}>
                    <Td className="whitespace-nowrap">
                      <button
                        type="button"
                        onClick={() => setViewing(session)}
                        className="block text-left text-sm font-medium text-text hover:underline focus-visible:outline-none focus-visible:underline"
                      >
                        {session.customer}
                      </button>
                      {session.end_note !== null && (
                        <span className="mt-0.5 block max-w-xs truncate text-[11px] text-muted">
                          {session.end_note}
                        </span>
                      )}
                    </Td>
                    <Td>
                      <Link
                        to={`/pcs/${session.pc_id}`}
                        className="text-xs text-muted hover:text-text focus-visible:outline-none focus-visible:underline"
                      >
                        {session.pc_name}
                      </Link>
                    </Td>
                    <Td>
                      <span className="text-xs text-muted">{formatRelative(session.started_at)}</span>
                    </Td>
                    <Td>
                      <span className="numeric text-xs text-text">{timing.elapsed}</span>
                    </Td>
                    <Td className="whitespace-nowrap">
                      {session.active ? (
                        <span
                          className={cn(
                            "text-xs",
                            timing.overdue ? "font-medium text-warning" : "text-muted",
                          )}
                        >
                          {timing.remaining}
                          {!timing.overdue &&
                            session.planned_end_at !== null &&
                            ` · ${formatDateTime(session.planned_end_at)}`}
                        </span>
                      ) : (
                        <Badge tone="neutral">{session.end_reason_label ?? "Ended"}</Badge>
                      )}
                    </Td>
                    {canManage && (
                      <Td>
                        {/* The glass menu is portalled so the table's horizontal
                            scroll container never clips it. */}
                        <GlassDropdownMenu>
                          <GlassDropdownMenuTrigger
                            aria-label={`Actions for ${session.customer}`}
                            className="!size-8 !px-0"
                          >
                            <MoreHorizontal className="size-4" aria-hidden="true" />
                          </GlassDropdownMenuTrigger>
                          <GlassDropdownMenuContent align="end" className="min-w-48">
                            <div
                              data-glass-item=""
                              className="truncate px-3.5 pb-1 pt-2 font-mono text-[10px] font-semibold uppercase tracking-[0.1em] opacity-60"
                            >
                              {session.customer}
                            </div>
                            <GlassDropdownMenuItem onSelect={() => setViewing(session)}>
                              View details
                            </GlassDropdownMenuItem>
                            {session.active && (
                              <>
                                <GlassDropdownMenuItem onSelect={() => setExtending(session)}>
                                  Extend
                                </GlassDropdownMenuItem>
                                <GlassDropdownMenuSeparator />
                                <GlassDropdownMenuItem destructive onSelect={() => setEnding(session)}>
                                  End session
                                </GlassDropdownMenuItem>
                              </>
                            )}
                          </GlassDropdownMenuContent>
                        </GlassDropdownMenu>
                      </Td>
                    )}
                  </Tr>
                );
              })}
            </Tbody>
          </Table>
          <Pagination
            total={sessions.data.total}
            limit={sessions.data.limit}
            offset={sessions.data.offset}
            onChange={(next) => set({ offset: next === 0 ? null : next })}
            noun="sessions"
          />
        </div>
      )}

      {starting && <StartSessionDialog onOpenChange={(open) => setStarting(open)} />}

      {viewing !== null && (
        <SessionDetailDialog
          session={viewing}
          canManage={canManage}
          onOpenChange={close}
          onExtend={() => {
            setExtending(viewing);
            setViewing(null);
          }}
          onEnd={() => {
            setEnding(viewing);
            setViewing(null);
          }}
        />
      )}

      {extending !== null && (
        <ExtendSessionDialog
          session={extending}
          onOpenChange={(open) => {
            if (!open) setExtending(null);
          }}
        />
      )}

      {ending !== null && (
        <EndSessionDialog
          session={ending}
          onOpenChange={(open) => {
            if (!open) setEnding(null);
          }}
        />
      )}
    </>
  );
}
