import { AlertCircle, CheckCircle2, Info, TriangleAlert } from "lucide-react";
import type { LucideIcon } from "lucide-react";

import {
  GlassToast,
  GlassToastAction,
  GlassToastClose,
  GlassToastDescription,
  GlassToastTitle,
  GlassToaster,
  type GlassToastData,
} from "./liquid-glass/glass-toast";

const LOOKS: Record<string, { icon: LucideIcon; shell: string }> = {
  success: { icon: CheckCircle2, shell: "bg-success-soft text-success" },
  error: { icon: AlertCircle, shell: "bg-critical-soft text-critical" },
  warning: { icon: TriangleAlert, shell: "bg-warning-soft text-warning" },
  info: { icon: Info, shell: "bg-info-soft text-info" },
  default: { icon: Info, shell: "bg-surface-2 text-muted" },
  loading: { icon: Info, shell: "bg-surface-2 text-muted" },
};

function ToastRow({ item }: { item: GlassToastData }) {
  const look = LOOKS[item.type] ?? LOOKS.default;
  const Icon = look.icon;
  return (
    <GlassToast
      icon={
        <span
          aria-hidden="true"
          className={`grid size-8 shrink-0 place-items-center rounded-full ${look.shell}`}
        >
          <Icon className="size-4" />
        </span>
      }
    >
      <div className="min-w-0 flex-1">
        <GlassToastTitle />
        <GlassToastDescription />
      </div>
      <GlassToastAction />
      <GlassToastClose />
    </GlassToast>
  );
}

/**
 * The one toast host, drawn by Liquid Glass UI's `GlassToaster`.
 *
 * Each toast arrives through the glass stack with the library's page-lean and
 * ripple, can be swiped away, piles behind newer ones and opens into a list
 * with Show less / Clear. Errors are announced assertively and confirmations
 * politely by the library's own live region; the region is named Notifications.
 */
export function Toaster() {
  return (
    <GlassToaster
      title="Notifications"
      aria-label="Notifications"
      side="bottom"
      align="end"
      labels={{ less: "Show less", clear: "Clear all" }}
    >
      {(item) => <ToastRow item={item} />}
    </GlassToaster>
  );
}
