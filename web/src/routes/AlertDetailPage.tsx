import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, CheckCheck, Clock, Copy, MoreHorizontal, ShieldCheck } from "lucide-react";
import { useState } from "react";
import { Link, useNavigate, useParams } from "react-router";
import { toast } from "../lib/toast";

import { PageHeader } from "../components/PageHeader";
import { AlertStateBadge, SeverityBadge } from "../components/alerts/badges";
import { useAuth } from "../app/auth";
import { queryKeys } from "../app/query";
import {
  GlassDialog,
  GlassDialogClose,
  GlassDialogContent,
  GlassDialogDescription,
  GlassDialogFooter,
  GlassDialogTitle,
} from "../components/liquid-glass/glass-dialog";
import {
  GlassMenu,
  GlassMenuContent,
  GlassMenuItem,
  GlassMenuSeparator,
  GlassMenuTrigger,
} from "../components/liquid-glass/glass-menu";
import { api, ApiRequestError } from "../lib/api/client";
import { formatDateTime, formatRelative } from "../lib/format";
import { Button } from "../components/ui/button";
import { Card, CardHeader } from "../components/ui/panel";
import { DetailSkeleton } from "../components/ui/loading-skeletons";
import { EmptyState, ErrorState } from "../components/ui/states";

type Action = "acknowledge" | "resolve";

/** One alert, its history, its evidence, and the actions available on it. */
export function AlertDetailPage() {
  const { id = "" } = useParams();
  const { can } = useAuth();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const [action, setAction] = useState<Action | null>(null);
  const [reason, setReason] = useState("");

  const detail = useQuery({
    queryKey: queryKeys.alert(id),
    queryFn: () => api.alert(id),
    enabled: id !== "",
  });

  const transition = useMutation({
    mutationFn: async (input: { action: Action; reason: string }) =>
      input.action === "acknowledge"
        ? api.acknowledge(id, input.reason)
        : api.resolve(id, input.reason),
    onSuccess: async (_result, input) => {
      toast.success(input.action === "acknowledge" ? "Alert acknowledged" : "Alert resolved");
      setAction(null);
      setReason("");
      await queryClient.invalidateQueries({ queryKey: queryKeys.alert(id) });
      await queryClient.invalidateQueries({ queryKey: ["alerts"] });
      await queryClient.invalidateQueries({ queryKey: queryKeys.overview });
    },
    onError: (error) => {
      toast.error(
        error instanceof ApiRequestError ? error.message : "The change could not be saved.",
      );
    },
  });

  if (detail.isPending) return <DetailSkeleton label="Loading the alert" />;
  if (detail.error !== null && detail.error !== undefined) {
    return <ErrorState error={detail.error} onRetry={() => void detail.refetch()} />;
  }

  const { alert, transitions, evidence } = detail.data;
  const canAct = can("acknowledge_alerts");
  const canAcknowledge = canAct && alert.state === "open";
  const canResolve = canAct && alert.state !== "resolved";

  return (
    <>
      <Link
        to="/alerts"
        className="mb-4 inline-flex items-center gap-1.5 text-xs text-muted hover:text-text focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
      >
        <ArrowLeft className="size-3.5" aria-hidden="true" />
        All alerts
      </Link>

      <PageHeader
        index="01 / Monitor / Alerts"
        title={alert.title ?? alert.kind}
        description={`${alert.pc_name} · raised ${formatRelative(alert.created_at)}`}
        actions={
          <div className="flex flex-wrap items-center gap-2">
            <SeverityBadge severity={alert.severity} />
            <AlertStateBadge state={alert.state} />
            {canAcknowledge && (
              <Button
                variant="secondary"
                size="sm"
                onClick={() => {
                  setReason("");
                  setAction("acknowledge");
                }}
              >
                <Clock className="size-3.5" aria-hidden="true" />
                Acknowledge
              </Button>
            )}
            {canResolve && (
              <Button
                size="sm"
                onClick={() => {
                  setReason("");
                  setAction("resolve");
                }}
              >
                <CheckCheck className="size-3.5" aria-hidden="true" />
                Resolve
              </Button>
            )}
            <GlassMenu>
              <GlassMenuTrigger
                aria-label="More alert actions"
                className="grid size-9! place-items-center px-0!"
              >
                <MoreHorizontal className="size-4" aria-hidden="true" />
              </GlassMenuTrigger>
              <GlassMenuContent align="end">
                <GlassMenuItem
                  onSelect={() => {
                    void navigate(`/pcs/${alert.pc_id}`);
                  }}
                >
                  Open {alert.pc_name}
                </GlassMenuItem>
                <GlassMenuItem
                  onSelect={() => {
                    void navigate(`/alerts?pc_id=${encodeURIComponent(alert.pc_id)}`);
                  }}
                >
                  Alerts for this PC
                </GlassMenuItem>
                <GlassMenuSeparator />
                <GlassMenuItem
                  onSelect={() => {
                    if (navigator.clipboard === undefined) {
                      toast.error("Clipboard access is not available in this browser.");
                      return;
                    }
                    void navigator.clipboard
                      .writeText(alert.id)
                      .then(() => toast.success("Alert ID copied"))
                      .catch(() => toast.error("The alert ID could not be copied."));
                  }}
                >
                  <Copy className="size-4" aria-hidden="true" />
                  Copy alert ID
                </GlassMenuItem>
              </GlassMenuContent>
            </GlassMenu>
          </div>
        }
      />

      <div className="grid gap-4 lg:grid-cols-3">
        <Card className="lg:col-span-2">
          <CardHeader title="What happened" />
          <div className="space-y-4 px-5 py-4">
            <p className="text-sm leading-relaxed text-text">{alert.detail}</p>
            <dl className="grid grid-cols-2 gap-x-4 gap-y-3 text-xs sm:grid-cols-3">
              <div>
                <dt className="text-muted">PC</dt>
                <dd className="mt-0.5">
                  <Link
                    to={`/pcs/${alert.pc_id}`}
                    className="text-text hover:text-accent focus-visible:outline-none focus-visible:underline"
                  >
                    {alert.pc_name}
                  </Link>
                </dd>
              </div>
              <div>
                <dt className="text-muted">Kind</dt>
                <dd className="numeric mt-0.5 text-text">{alert.kind}</dd>
              </div>
              <div>
                <dt className="text-muted">Raised</dt>
                <dd className="mt-0.5 text-text">{formatDateTime(alert.created_at)}</dd>
              </div>
              <div>
                <dt className="text-muted">Last change</dt>
                <dd className="mt-0.5 text-text">{formatDateTime(alert.updated_at)}</dd>
              </div>
              <div>
                <dt className="text-muted">Device</dt>
                <dd className="numeric mt-0.5 text-text">{alert.device_id ?? "—"}</dd>
              </div>
              <div>
                <dt className="text-muted">Evidence event</dt>
                <dd className="numeric mt-0.5 text-text">{alert.event_id ?? "—"}</dd>
              </div>
            </dl>
          </div>
        </Card>

        <Card>
          <CardHeader title="History" description="Every transition, oldest first." />
          <ol className="space-y-3 px-5 py-4">
            {transitions.length === 0 ? (
              <li className="text-xs text-muted">No transitions recorded.</li>
            ) : (
              transitions.map((entry, index) => (
                <li key={`${entry.created_at}-${index}`} className="flex gap-3">
                  <span className="mt-1 flex flex-col items-center">
                    <span
                      className={
                        entry.to === "resolved"
                          ? "size-2 rounded-full bg-success"
                          : entry.to === "acknowledged"
                            ? "size-2 rounded-full bg-info"
                            : "size-2 rounded-full bg-warning"
                      }
                      aria-hidden="true"
                    />
                    {index < transitions.length - 1 && (
                      <span className="mt-1 h-full w-px flex-1 bg-border" aria-hidden="true" />
                    )}
                  </span>
                  <div className="min-w-0 pb-1">
                    <p className="text-xs font-medium text-text">
                      {entry.from} → {entry.to}
                    </p>
                    <p className="mt-0.5 text-[11px] text-muted">
                      {entry.actor_name ?? entry.actor_kind} · {formatDateTime(entry.created_at)}
                    </p>
                    {entry.reason !== "" && (
                      <p className="mt-1 text-[11px] italic text-muted">“{entry.reason}”</p>
                    )}
                  </div>
                </li>
              ))
            )}
          </ol>
        </Card>
      </div>

      <Card className="mt-4">
        <CardHeader
          title="Evidence"
          description="The agent report this alert was raised from, exactly as received."
          actions={<ShieldCheck className="size-4 text-success" aria-hidden="true" />}
        />
        <div className="px-5 py-4">
          {evidence === null ? (
            <EmptyState
              title="No evidence attached"
              description="This alert was raised from a condition rather than a single event."
            />
          ) : (
            <>
              <p className="mb-2 text-xs text-muted">
                <span className="numeric">{evidence.kind}</span> at{" "}
                {formatDateTime(evidence.occurred_at)}
              </p>
              <pre className="max-h-80 overflow-auto rounded-md border border-border bg-bg p-3 text-[11px] leading-relaxed text-text">
                {JSON.stringify(evidence.payload, null, 2)}
              </pre>
            </>
          )}
        </div>
      </Card>

      <GlassDialog
        alert
        open={action !== null}
        onOpenChange={(open) => {
          if (!open && !transition.isPending) setAction(null);
        }}
      >
        <GlassDialogContent>
          <GlassDialogTitle>
            {action === "acknowledge" ? "Acknowledge this alert" : "Resolve this alert"}
          </GlassDialogTitle>
          <GlassDialogDescription>
            {action === "acknowledge"
              ? "Acknowledging tells the other operators that someone is handling it. The alert stays open in the audit trail."
              : "Resolving closes the alert. Explain what was found so the next operator can trust the record."}
          </GlassDialogDescription>
          <label htmlFor="alert-reason" className="mt-3 mb-1.5 block text-[12.5px] font-medium text-text">
            Reason
          </label>
          <textarea
            id="alert-reason"
            value={reason}
            onChange={(event) => setReason(event.target.value)}
            rows={3}
            className="w-full rounded-[8px] border border-border bg-surface px-3 py-2 text-sm text-text placeholder:text-muted/70 focus-visible:border-accent focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus/40"
            placeholder="e.g. keyboard returned to PC-07 by the customer"
          />
          <p className="mt-1 px-1 text-[11px] text-muted">
            At least 3 characters. This is kept in the audit trail.
          </p>
          <GlassDialogFooter>
            <GlassDialogClose disabled={transition.isPending}>Cancel</GlassDialogClose>
            <GlassDialogClose
              variant="solid"
              disabled={reason.trim().length < 3 || transition.isPending}
              action={async () => {
                if (action === null) return;
                await transition.mutateAsync({ action, reason: reason.trim() });
              }}
            >
              {transition.isPending ? "Saving…" : action === "resolve" ? "Resolve" : "Acknowledge"}
            </GlassDialogClose>
          </GlassDialogFooter>
        </GlassDialogContent>
      </GlassDialog>
    </>
  );
}
