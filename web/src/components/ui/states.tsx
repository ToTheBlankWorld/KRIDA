import { AlertTriangle, Inbox, Lock, RefreshCw } from "lucide-react";
import type { ReactNode } from "react";

import { ApiRequestError } from "../../lib/api/client";
import { cn } from "../../lib/cn";
import { BrandMark } from "../Brand";
import { AsciiFieldBackground } from "../background/AsciiFieldBackground";
import { Button } from "./button";
import { Skeleton } from "./skeleton";

/** A ruled panel used by loading, empty and error states. */
function Panel({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <div
      className={cn(
        "state-enter flex flex-col items-center justify-center gap-3 rounded-[8px] border border-border bg-surface px-6 py-12 text-center",
        className,
      )}
    >
      {children}
    </div>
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
        <span className="flex items-center gap-2 font-mono text-[10.5px] uppercase tracking-[0.08em] text-muted">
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

/** Full-screen brand loader for the session check and lazy route chunks. */
export function FullScreenLoader({ label = "Opening the console" }: { label?: string }) {
  return (
    <div
      role="status"
      className="opening-screen relative flex min-h-screen flex-col items-center justify-center gap-7 px-6 text-center text-text"
    >
      <AsciiFieldBackground
        theme="auto"
        accentColor="blue"
        position="absolute"
        quietCenter
        quietCenterStrength={0.72}
        opacity={0.9}
        speed={0.7}
        className="bg-bg"
      />
      <div className="relative z-10 flex flex-col items-center gap-6 rounded-[26px] border border-border-strong bg-surface/80 px-10 py-9 shadow-[0_28px_70px_-30px_rgba(0,0,0,0.6)] backdrop-blur-xl">
        <BrandMark className="size-14" />
        <div className="loader-bar" aria-hidden="true">
          <span />
        </div>
        <p className="flex items-center gap-2 font-mono text-[10.5px] font-semibold uppercase tracking-[0.12em] text-muted">
          {label}
          <span className="loading-dots" aria-hidden="true">
            <span />
            <span />
            <span />
          </span>
        </p>
      </div>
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
    <Panel className="border-dashed">
      <span
        className="grid size-10 place-items-center rounded-[5px] border border-border bg-surface-2 text-muted"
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
 * Shown when a query failed. The message is the server's own wording where the
 * server gave one, because "invalid_cursor" is more useful in a ticket.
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
    <Panel className="border-critical/40 bg-critical-soft/30">
      <span className="grid size-10 place-items-center rounded-[5px] border border-critical/30 bg-critical-soft text-critical">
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
    <Panel className="border-warning/40">
      <span className="grid size-10 place-items-center rounded-[5px] border border-warning/30 bg-warning-soft text-warning">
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
