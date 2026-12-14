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
        "flex flex-col items-center justify-center gap-3 rounded-lg border border-dashed border-border px-6 py-12 text-center",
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
      <span className="text-muted" aria-hidden="true">
        {icon ?? <Inbox className="size-6" />}
      </span>
      <div>
        <p className="text-sm font-medium text-text">{title}</p>
        {description !== undefined && (
          <p className="mt-1 max-w-prose text-xs text-muted">{description}</p>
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
    <Panel className="border-critical/40">
      <AlertTriangle className="size-6 text-critical" aria-hidden="true" />
      <div>
        <p className="text-sm font-medium text-text">{title}</p>
        <p className="mt-1 max-w-prose text-xs text-muted">{message}</p>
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
      <Lock className="size-6 text-warning" aria-hidden="true" />
      <div>
        <p className="text-sm font-medium text-text">You do not have access</p>
        <p className="mt-1 max-w-prose text-xs text-muted">
          This screen needs the <span className="numeric">{permission}</span> permission.
          An owner or manager can grant it.
        </p>
      </div>
    </Panel>
  );
}
