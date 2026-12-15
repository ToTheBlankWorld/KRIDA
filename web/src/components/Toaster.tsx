import { AlertCircle, CheckCircle2, Info, X } from "lucide-react";
import type { LucideIcon } from "lucide-react";

import { cn } from "../lib/cn";
import { dismissToast, pauseToast, resumeToast, useToasts } from "../lib/toast";
import type { ToastKind } from "../lib/toast";

/**
 * The one toast host.
 *
 * Each notification carries its own live-region role rather than the container
 * carrying one: `role="status"` is announced politely, and `role="alert"` — used
 * for errors — interrupts, which is right when an action failed and wrong for a
 * confirmation. Announcing every toast inside one assertive region would make
 * every "saved" interrupt a screen reader mid-sentence.
 *
 * The container itself is a labelled region so a screen-reader user can find
 * the stack deliberately, and it ignores pointer events except on the toasts
 * themselves, so it never blocks the table underneath.
 */
const ICONS: Record<ToastKind, LucideIcon> = {
  success: CheckCircle2,
  error: AlertCircle,
  info: Info,
};

const TONES: Record<ToastKind, string> = {
  success: "text-success",
  error: "text-critical",
  info: "text-info",
};

export function Toaster() {
  const toasts = useToasts();

  return (
    <section
      aria-label="Notifications"
      className="pointer-events-none fixed inset-x-4 bottom-4 z-[60] flex flex-col items-stretch gap-2 sm:left-auto sm:w-96"
    >
      {toasts.map((item) => {
        const Icon = ICONS[item.kind];
        return (
          <div
            key={item.id}
            role={item.kind === "error" ? "alert" : "status"}
            onMouseEnter={() => pauseToast(item.id)}
            onMouseLeave={() => resumeToast(item.id)}
            onFocusCapture={() => pauseToast(item.id)}
            onBlurCapture={() => resumeToast(item.id)}
            className={cn(
              "pointer-events-auto flex items-start gap-2.5 rounded-xl border border-border-strong/60 bg-surface-2 px-3.5 py-3",
              "text-sm text-text shadow-[0_22px_50px_-18px_rgba(0,0,0,0.8)] motion-safe:animate-toast-in",
            )}
          >
            <Icon aria-hidden="true" className={cn("mt-0.5 size-4 shrink-0", TONES[item.kind])} />
            <p className="min-w-0 flex-1 leading-snug">{item.message}</p>
            <button
              type="button"
              aria-label="Dismiss notification"
              onClick={() => dismissToast(item.id)}
              className="-mr-1 shrink-0 rounded p-0.5 text-muted transition-colors hover:text-text focus-visible:ring-2 focus-visible:ring-focus focus-visible:outline-none"
            >
              <X aria-hidden="true" className="size-4" />
            </button>
          </div>
        );
      })}
    </section>
  );
}
