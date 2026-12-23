import type { ComponentProps, ReactNode } from "react";

import { cn } from "../../lib/cn";
import { CountUp } from "./count-up";

export type BadgeTone =
  | "neutral"
  | "accent"
  | "critical"
  | "warning"
  | "info"
  | "success";

const TONES: Record<BadgeTone, string> = {
  neutral: "bg-surface-2 text-muted border-border",
  accent: "bg-accent-soft text-accent border-accent/25",
  critical: "bg-critical-soft text-critical border-critical/25",
  warning: "bg-warning-soft text-warning border-warning/25",
  info: "bg-info-soft text-info border-info/25",
  success: "bg-success-soft text-success border-success/25",
};

interface BadgeProps extends ComponentProps<"span"> {
  tone?: BadgeTone;
  /** Draws a small status dot before the content. */
  dot?: boolean;
}

/**
 * A small status label.
 *
 * Tone is never the only signal: the text itself carries the meaning, so the
 * badge survives a monochrome display, a screenshot pasted into a ticket, and
 * a form of colour blindness that collapses the palette.
 */
export function Badge({ tone = "neutral", dot = false, className, children, ...props }: BadgeProps) {
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1.5 rounded-md border px-2 py-0.5 text-[11px] font-medium capitalize leading-none",
        TONES[tone],
        className,
      )}
      {...props}
    >
      {dot && (
        <span className="badge-dot size-1.5 shrink-0 rounded-full bg-current" aria-hidden="true" />
      )}
      {children}
    </span>
  );
}

/** A metric cell used by the overview strip. */
export function Stat({
  label,
  value,
  hint,
  tone = "neutral",
  icon,
  className,
}: {
  label: string;
  value: ReactNode;
  hint?: string;
  tone?: BadgeTone;
  icon?: ReactNode;
  className?: string;
}) {
  const valueTone: Record<BadgeTone, string> = {
    neutral: "text-text",
    accent: "text-accent",
    critical: "text-critical",
    warning: "text-warning",
    info: "text-text",
    success: "text-text",
  };
  return (
    <div
      className={cn(
        "bg-surface px-4 py-4 transition-colors duration-200 hover:bg-surface-2/35 sm:px-5 sm:py-[18px]",
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium text-muted">{label}</span>
        {icon !== undefined && <span className="shrink-0 text-muted">{icon}</span>}
      </div>
      <p
        className={cn(
          "numeric mt-3 text-[26px] font-semibold leading-none tracking-[-0.025em] sm:text-[28px]",
          valueTone[tone],
        )}
      >
        {typeof value === "number" ? <CountUp value={value} /> : value}
      </p>
      {hint !== undefined && <p className="mt-2 text-[11.5px] leading-snug text-muted">{hint}</p>}
    </div>
  );
}
