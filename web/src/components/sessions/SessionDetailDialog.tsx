import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router";

import { queryKeys } from "../../app/query";
import { api } from "../../lib/api/client";
import type { CustomerSession } from "../../lib/api/schemas";
import { formatDateTime, formatRelative, formatSeconds } from "../../lib/format";
import { sessionTiming } from "../../lib/session";
import { AlertStateBadge, SeverityBadge } from "../alerts/badges";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { Dialog } from "../ui/dialog";
import { EmptyState, ErrorState, LoadingState } from "../ui/states";
import { Table, Tbody, Td, Th, Thead, Tr } from "../ui/table";

const EQUIPMENT_TONE = {
  verified: "success",
  missing: "critical",
  unverified: "neutral",
} as const;

/**
 * One session in detail: who was at the machine, what the desk found, and what
 * was raised about it.
 *
 * The equipment rows are the reason this view exists. A session is a rental, but
 * its two boundary checks are the only moments KRIDA looks at a desk as a set of
 * units, so an operator investigating a missing peripheral reads it here.
 */
export function SessionDetailDialog({
  session,
  onOpenChange,
  onExtend,
  onEnd,
  canManage,
}: {
  session: CustomerSession;
  onOpenChange: (open: boolean) => void;
  onExtend: () => void;
  onEnd: () => void;
  canManage: boolean;
}) {
  const detail = useQuery({
    queryKey: queryKeys.session(session.id),
    queryFn: () => api.session(session.id),
  });

  const timing = sessionTiming(session);

  return (
    <Dialog
      open
      onOpenChange={onOpenChange}
      size="lg"
      title={`${session.customer} on ${session.pc_name}`}
      description={`${formatDateTime(session.started_at)} — ${
        session.ended_at === null
          ? `${timing.elapsed} so far`
          : `${formatSeconds(session.duration_secs)}, ${session.end_reason_label ?? "ended"}`
      }`}
      footer={
        <>
          <Button variant="secondary" size="sm" onClick={() => onOpenChange(false)}>
            Close
          </Button>
          {canManage && session.active && (
            <Button variant="secondary" size="sm" onClick={onExtend}>
              Extend
            </Button>
          )}
          {canManage && session.active && (
            <Button variant="danger" size="sm" onClick={onEnd}>
              End session
            </Button>
          )}
        </>
      }
    >
      <div className="flex flex-col gap-5">
        <dl className="grid grid-cols-2 gap-4 text-sm sm:grid-cols-4">
          <div>
            <dt className="text-[11px] uppercase tracking-wider text-muted">PC</dt>
            <dd className="mt-0.5">
              <Link
                to={`/pcs/${session.pc_id}`}
                className="text-text hover:underline focus-visible:outline-none focus-visible:underline"
              >
                {session.pc_name}
              </Link>
            </dd>
          </div>
          <div>
            <dt className="text-[11px] uppercase tracking-wider text-muted">Booked end</dt>
            <dd className="mt-0.5 text-text">
              {session.planned_end_at === null ? "Open-ended" : formatDateTime(session.planned_end_at)}
            </dd>
          </div>
          <div>
            <dt className="text-[11px] uppercase tracking-wider text-muted">Remaining</dt>
            <dd className="mt-0.5 text-text">{timing.remaining ?? "—"}</dd>
          </div>
          <div>
            <dt className="text-[11px] uppercase tracking-wider text-muted">State</dt>
            <dd className="mt-0.5">
              {session.active ? (
                <Badge tone={timing.overdue ? "warning" : "success"} dot>
                  {timing.overdue ? "Overdue" : "Active"}
                </Badge>
              ) : (
                <Badge tone="neutral">{session.end_reason_label ?? "Ended"}</Badge>
              )}
            </dd>
          </div>
        </dl>

        {session.end_note !== null && (
          <p className="rounded-md border border-border bg-surface-2/60 px-3 py-2 text-xs text-muted">
            {session.end_note}
          </p>
        )}

        <section>
          <h3 className="mb-2 text-sm font-semibold text-text">Equipment</h3>
          {detail.isPending ? (
            <LoadingState label="Loading the desk check" />
          ) : detail.error !== null && detail.error !== undefined ? (
            <ErrorState error={detail.error} onRetry={() => void detail.refetch()} />
          ) : detail.data.equipment.length === 0 ? (
            <EmptyState
              title="No units are assigned to this desk"
              description="The register holds nothing for this PC, so there was nothing to check."
            />
          ) : (
            <div className="overflow-hidden rounded-md border border-border">
              <Table>
                <Thead>
                  <tr>
                    <Th>Peripheral</Th>
                    <Th className="w-32">Result</Th>
                    <Th className="w-40">Checked</Th>
                  </tr>
                </Thead>
                <Tbody>
                  {detail.data.equipment.map((item) => (
                    <Tr key={item.asset_id}>
                      <Td className="text-sm text-text">{item.label}</Td>
                      <Td>
                        <Badge tone={EQUIPMENT_TONE[item.state]} dot>
                          {item.state_label ?? item.state}
                        </Badge>
                      </Td>
                      <Td>
                        <span className="text-xs text-muted">{formatRelative(item.checked_at)}</span>
                      </Td>
                    </Tr>
                  ))}
                </Tbody>
              </Table>
            </div>
          )}
        </section>

        <section>
          <h3 className="mb-2 text-sm font-semibold text-text">Alerts</h3>
          {detail.data === undefined ? null : detail.data.alerts.length === 0 ? (
            <p className="text-xs text-muted">Nothing was raised about this session.</p>
          ) : (
            <ul className="flex flex-col gap-2">
              {detail.data.alerts.map((alert) => (
                <li
                  key={alert.id}
                  className="rounded-md border border-border bg-surface-2/40 px-3 py-2"
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <SeverityBadge severity={alert.severity} />
                    <AlertStateBadge state={alert.state} />
                    <span className="text-xs text-text">{alert.detail}</span>
                  </div>
                  <p className="mt-1 text-[11px] text-muted">{formatDateTime(alert.created_at)}</p>
                </li>
              ))}
            </ul>
          )}
        </section>

        {session.warned_at !== null && (
          <p className="text-xs text-muted">
            The disconnection policy warned at {formatDateTime(session.warned_at)}
            {session.escalated_at === null
              ? "."
              : ` and escalated at ${formatDateTime(session.escalated_at)}.`}
          </p>
        )}
      </div>
    </Dialog>
  );
}
