import { AlertCircle, CheckCircle2, Info, X } from "lucide-react";
import type { LucideIcon } from "lucide-react";

import { cn } from "../lib/cn";
import { dismissToast, pauseToast, resumeToast, useToasts } from "../lib/toast";
import type { ToastKind } from "../lib/toast";

/**
 * The one toast host.
 *
 * Each notification carries its own live-region role rather than the container
 * carrying one: `role="status"` is announced politely, and `role="alert"` - used
 * for errors - interrupts, which is right when an action failed and wrong for a
 * confirmation. Announcing every toast inside one assertive region would make
 * every "saved" interrupt a screen reader mid-sentence.
 *
 * The container itself is a labelled region so a screen-reader user can find
 * the stack deliberately, and it ignores pointer events except on the toasts
 * themselves, so it never blocks the table underneath.
 */
interface ToastLook {
  icon: LucideIcon;
  iconTone: string;
  iconShell: string;
  rail: string;
}

const LOOKS: Record<ToastKind, ToastLook> = {
  success: {
    icon: CheckCircle2,
    iconTone: "text-success",
    iconShell: "border-success/30 bg-success-soft",
    rail: "bg-success",
  },
  error: {
    icon: AlertCircle,
    iconTone: "text-critical",
    iconShell: "border-critical/30 bg-critical-soft",
    rail: "bg-critical",
  },
  info: {
    icon: Info,
    iconTone: "text-info",
    iconShell: "border-info/30 bg-info-soft",
    rail: "bg-info",
  },
};

export function Toaster() {
  const toasts = useToasts();

  return (
    <section
      aria-label="Notifications"
      className="pointer-events-none fixed inset-x-4 bottom-4 z-[60] flex flex-col items-stretch gap-2.5 sm:left-auto sm:w-[390px]"
    >
      {toasts.map((item) => {
        const look = LOOKS[item.kind];
        const Icon = look.icon;
        return (
          <div
            key={item.id}
            role={item.kind === "error" ? "alert" : "status"}
            onMouseEnter={() => pauseToast(item.id)}
            onMouseLeave={() => resumeToast(item.id)}
            onFocusCapture={() => pauseToast(item.id)}
            onBlurCapture={() => resumeToast(item.id)}
            className={cn(
              "toast pointer-events-auto relative flex items-start gap-3 overflow-hidden rounded-xl border border-border-strong/60 bg-surface/95 py-3 pl-4 pr-3 text-sm text-text backdrop-blur-xl",
              "shadow-[0_24px_56px_-22px_rgba(0,0,0,0.85),inset_0_1px_0_0_color-mix(in_srgb,white_6%,transparent)]",
              `toast-life-${item.kind} motion-safe:animate-toast-pop`,
            )}
          >
            <span
              aria-hidden="true"
              className={cn("absolute inset-y-0 left-0 w-[3px]", look.rail)}
            />
            <span
              aria-hidden="true"
              className={cn(
                "mt-px grid size-7 shrink-0 place-items-center rounded-lg border",
                look.iconShell,
                look.iconTone,
              )}
            >
              <Icon className="size-3.5" />
            </span>
            <p className="min-w-0 flex-1 pt-1 leading-snug">{item.message}</p>
            <button
              type="button"
              aria-label="Dismiss notification"
              onClick={() => dismissToast(item.id)}
              className="-mr-0.5 shrink-0 rounded-md p-1 text-muted transition-colors hover:bg-surface-2 hover:text-text focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
            >
              <X aria-hidden="true" className="size-3.5" />
            </button>
            <span
              aria-hidden="true"
              className={cn("toast-progress absolute inset-x-0 bottom-0 h-[2px] opacity-60", look.rail)}
            />
          </div>
        );
      })}
    </section>
  );
}
