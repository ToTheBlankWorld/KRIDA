import { AlertTriangle, Inbox, Lock, RefreshCw } from "lucide-react";
import type { ReactNode } from "react";

import { ApiRequestError } from "../../lib/api/client";
import { cn } from "../../lib/cn";
import { Button } from "./button";
import { Spinner } from "./spinner";

/** A centred panel used by the loading, empty and error states. */
function Panel({
  children,
  className,
}: {
  children: ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        "flex flex-col items-center justify-center gap-3 rounded-2xl border border-dashed border-border bg-surface/45 px-6 py-14 text-center backdrop-blur-sm",
        className,
      )}
    >
      {children}
    </div>
  );
}

/** Shown while a query is in flight for the first time. */
export function LoadingState({ label = "Loading" }: { label?: string }) {
  return (
    <Panel>
      <Spinner label={label} />
    </Panel>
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
    <Panel>
      <span
        className="grid size-12 place-items-center rounded-2xl border border-border bg-surface-2/70 text-accent"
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
    <Panel className="border-critical/40 bg-critical-soft/20">
      <span className="grid size-11 place-items-center rounded-xl border border-critical/30 bg-critical-soft text-critical">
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
    <Panel>
      <span className="grid size-11 place-items-center rounded-xl border border-warning/30 bg-warning-soft text-warning">
        <Lock className="size-5" aria-hidden="true" />
      </span>
      <div>
        <p className="text-sm font-semibold text-text">You do not have access</p>
        <p className="mx-auto mt-1 max-w-prose text-xs leading-relaxed text-muted">
          This screen needs the <span className="numeric">{permission}</span> permission.
          An owner or manager can grant it.
        </p>
      </div>
    </Panel>
  );
}
