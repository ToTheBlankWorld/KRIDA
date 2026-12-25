import { AlertTriangle, Inbox, Lock, RefreshCw } from "lucide-react";
import type { ReactNode } from "react";
import { Glass, Progress } from "glisse";

import { ApiRequestError } from "../../lib/api/client";
import { cn } from "../../lib/cn";
import { GlassBackdrop } from "../GlassBackdrop";
import { BrandMark } from "../Brand";
import { Button } from "./button";
import { Skeleton } from "./skeleton";

/** A centred panel used by the loading, empty and error states. */
function Panel({
  children,
  className,
}: {
  children: ReactNode;
  className?: string;
}) {
  return (
    <Glass
      className={cn(
        "state-enter flex flex-col items-center justify-center gap-3 rounded-2xl px-6 py-12 text-center",
        className,
      )}
    >
      {children}
    </Glass>
  );
}

/** Shown while a query is in flight for the first time. */
export function LoadingState({
  label = "Loading",
  className,
}: {
  label?: string;
  className?: string;
}) {
  return (
    <div
      role="status"
      aria-busy="true"
      className={cn("state-enter flex flex-col gap-3", className)}
    >
      <div className="flex items-center justify-between gap-3">
        <Skeleton className="h-3 w-28" />
        <span className="flex items-center gap-2 text-xs font-medium text-muted">
          {label}
          <span className="loading-dots" aria-hidden="true">
            <span />
            <span />
            <span />
          </span>
        </span>
      </div>
      <div aria-hidden="true" className="space-y-2.5">
        <Skeleton className="h-2.5 w-full" />
        <Skeleton className="h-2.5 w-11/12" />
        <Skeleton className="h-2.5 w-4/5" />
        <Skeleton className="h-2.5 w-3/5" />
      </div>
    </div>
  );
}

/**
 * Branded full-screen loader for the session check and lazy route chunks.
 *
 * The brand tile breathes inside a rotating ring while an indeterminate bar
 * sweeps beneath it; the label is the accessible status text.
 */
export function FullScreenLoader({ label = "Opening the console" }: { label?: string }) {
  return (
    <div
      role="status"
      className="opening-screen relative flex min-h-screen flex-col items-center justify-center gap-7 px-6 text-center text-text"
    >
      <GlassBackdrop />
      <Glass className="relative z-10 flex flex-col items-center gap-6 rounded-3xl px-10 py-9">
        <span className="loader-orbit">
          <BrandMark className="loader-brand size-14 rounded-xl" />
        </span>
        <div className="w-48">
          <Progress aria-label={label} />
        </div>
        <p className="flex items-center gap-2 text-xs font-medium text-muted">
          {label}
          <span className="loading-dots" aria-hidden="true">
            <span />
            <span />
            <span />
          </span>
        </p>
      </Glass>
    </div>
  );
}

/** Shown when a query succeeded with nothing in it. */
export function EmptyState({
  title,
  description,
  action,
  icon,
}: {
  title: string;
  description?: string;
  action?: ReactNode;
  icon?: ReactNode;
}) {
  return (
    <Panel className="border-dashed bg-surface/60">
      <span
        className="grid size-10 place-items-center rounded-lg border border-border bg-surface-2/60 text-muted"
        aria-hidden="true"
      >
        {icon ?? <Inbox className="size-5" />}
      </span>
      <div>
        <p className="text-sm font-semibold text-text">{title}</p>
        {description !== undefined && (
          <p className="mx-auto mt-1 max-w-prose text-xs leading-relaxed text-muted">
            {description}
          </p>
        )}
      </div>
      {action}
    </Panel>
  );
}

/**
 * Shown when a query failed.
 *
 * The message is the server's own wording where the server gave one, because
 * "invalid_cursor" is more useful in a ticket than "something went wrong". A
 * `401` is not shown here: the layout has already redirected to the login
 * screen, and a second message would flash behind it.
 */
export function ErrorState({
  error,
  onRetry,
  title = "This could not be loaded",
}: {
  error: unknown;
  onRetry?: () => void;
  title?: string;
}) {
  const message =
    error instanceof ApiRequestError
      ? error.message
      : error instanceof Error
        ? error.message
        : "An unexpected error occurred.";
  return (
    <Panel className="border-critical/35 bg-critical-soft/30">
      <span className="grid size-10 place-items-center rounded-lg border border-critical/25 bg-critical-soft text-critical">
        <AlertTriangle className="size-5" aria-hidden="true" />
      </span>
      <div>
        <p className="text-sm font-semibold text-text">{title}</p>
        <p className="mx-auto mt-1 max-w-prose text-xs leading-relaxed text-muted">{message}</p>
      </div>
      {onRetry !== undefined && (
        <Button variant="secondary" size="sm" onClick={onRetry}>
          <RefreshCw className="size-3.5" aria-hidden="true" />
          Try again
        </Button>
      )}
    </Panel>
  );
}

/** Shown when the server refused the request because of the operator's role. */
export function PermissionDenied({ permission }: { permission: string }) {
  return (
    <Panel className="border-dashed bg-surface/60">
      <span className="grid size-10 place-items-center rounded-lg border border-warning/25 bg-warning-soft text-warning">
        <Lock className="size-5" aria-hidden="true" />
      </span>
      <div>
        <p className="text-sm font-semibold text-text">You do not have access</p>
        <p className="mx-auto mt-1 max-w-prose text-xs leading-relaxed text-muted">
          This screen needs the <span className="numeric font-mono">{permission}</span> permission.
          An owner or manager can grant it.
        </p>
      </div>
    </Panel>
  );
}
