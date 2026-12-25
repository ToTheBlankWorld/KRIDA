import { useQuery } from "@tanstack/react-query";
import { Play, Timer } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router";

import { queryKeys } from "../../app/query";
import { api } from "../../lib/api/client";
import type { CustomerSession } from "../../lib/api/schemas";
import { formatDateTime } from "../../lib/format";
import { sessionTiming } from "../../lib/session";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { GlassLinkButton } from "../ui/glass-link-button";
import { Skeleton } from "../ui/skeleton";
import { Card, CardHeader } from "../ui/panel";
import { EndSessionDialog } from "./EndSessionDialog";
import { ExtendSessionDialog } from "./ExtendSessionDialog";
import { StartSessionDialog } from "./StartSessionDialog";

const EMPTY: CustomerSession[] = [];

/**
 * The rental state of one machine, on its own page.
 *
 * The desk usually works from the session board, but the question "is someone
 * on this PC, and since when" belongs on the PC's page too: it is the first
 * thing a technician checks before touching a machine that is in use.
 */
export function PcSessionCard({ pcId, pcName }: { pcId: string; pcName: string }) {
  const [starting, setStarting] = useState(false);
  const [extending, setExtending] = useState(false);
  const [ending, setEnding] = useState(false);

  const sessions = useQuery({
    queryKey: queryKeys.sessions({ pcId, state: "active", limit: 1 }),
    queryFn: () => api.sessions({ pcId, state: "active", limit: 1 }),
  });

  const session: CustomerSession | undefined = (sessions.data?.sessions ?? EMPTY)[0];
  const timing = session === undefined ? null : sessionTiming(session);

  return (
    <Card className="mt-4">
      <CardHeader
        title="Session"
        description="Who is sitting at this machine, and what it is booked until."
        actions={
          sessions.data === undefined ? undefined : session === undefined ? (
            <Button size="sm" onClick={() => setStarting(true)}>
              <Play className="size-3.5" aria-hidden="true" />
              Start session
            </Button>
          ) : (
            <Badge tone={timing?.overdue === true ? "warning" : "success"} dot>
              {timing?.overdue === true ? "Overdue" : "Active"}
            </Badge>
          )
        }
      />
      <div className="px-5 py-4">
        {sessions.isPending ? (
          <div role="status" aria-busy="true" className="flex flex-wrap items-center gap-3">
            <div className="min-w-0 flex-1 space-y-2">
              <Skeleton className="h-3 w-40" />
              <Skeleton className="h-2.5 w-64 max-w-full" />
            </div>
            <Skeleton className="h-8 w-24 rounded-lg" />
            <span className="sr-only">Loading the session state…</span>
          </div>
        ) : sessions.error !== null && sessions.error !== undefined ? (
          <p className="text-xs text-muted">The session state could not be read.</p>
        ) : session === undefined ? (
          <p className="flex items-center gap-1.5 text-xs text-muted">
            <Timer className="size-3.5" aria-hidden="true" />
            Nobody is on this machine.
          </p>
        ) : (
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <p className="text-sm font-medium text-text">{session.customer}</p>
              <p className="mt-0.5 text-xs text-muted">
                Started {formatDateTime(session.started_at)} · {timing?.elapsed} so far ·{" "}
                {session.planned_end_at === null
                  ? "open-ended"
                  : `until ${formatDateTime(session.planned_end_at)}`}
              </p>
            </div>
            <div className="flex items-center gap-2">
              <GlassLinkButton variant="ghost" size="sm">
                <Link to="/sessions">Session board</Link>
              </GlassLinkButton>
              <Button variant="secondary" size="sm" onClick={() => setExtending(true)}>
                Extend
              </Button>
              <Button variant="danger" size="sm" onClick={() => setEnding(true)}>
                End session
              </Button>
            </div>
          </div>
        )}
      </div>

      {starting && (
        <StartSessionDialog
          pcId={pcId}
          pcName={pcName}
          onOpenChange={(open) => setStarting(open)}
        />
      )}
      {extending && session !== undefined && (
        <ExtendSessionDialog
          session={session}
          onOpenChange={(open) => {
            if (!open) setExtending(false);
          }}
        />
      )}
      {ending && session !== undefined && (
        <EndSessionDialog
          session={session}
          onOpenChange={(open) => {
            if (!open) setEnding(false);
          }}
        />
      )}
    </Card>
  );
}
