import type { ComponentProps, ReactNode } from "react";

import { cn } from "../../lib/cn";

export type BadgeTone =
  | "neutral"
  | "accent"
  | "critical"
  | "warning"
  | "info"
  | "success";

const TONES: Record<BadgeTone, string> = {
  neutral: "bg-surface-2 text-muted border-border",
  accent: "bg-accent-soft text-accent border-accent/40",
  critical: "bg-critical-soft text-critical border-critical/40",
  warning: "bg-warning-soft text-warning border-warning/40",
  info: "bg-info-soft text-info border-info/40",
  success: "bg-success-soft text-success border-success/40",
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
        "inline-flex items-center gap-1.5 rounded-full border px-2 py-0.5 text-[11px] font-semibold uppercase tracking-wide",
        TONES[tone],
        className,
      )}
      {...props}
    >
      {dot && <span className="size-1.5 rounded-full bg-current" aria-hidden="true" />}
      {children}
    </span>
  );
}

/** A metric with its label, used across the overview and detail screens. */
export function Stat({
  label,
  value,
  hint,
  tone = "neutral",
  icon,
}: {
  label: string;
  value: ReactNode;
  hint?: string;
  tone?: BadgeTone;
  icon?: ReactNode;
}) {
  const valueTone: Record<BadgeTone, string> = {
    neutral: "text-text",
    accent: "text-accent",
    critical: "text-critical",
    warning: "text-warning",
    info: "text-info",
    success: "text-success",
  };
  return (
    <div className="rounded-lg border border-border bg-surface px-4 py-3">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[11px] font-semibold uppercase tracking-wider text-muted">
          {label}
        </span>
        {icon}
      </div>
      <p className={cn("numeric mt-1 text-2xl font-semibold", valueTone[tone])}>{value}</p>
      {hint !== undefined && <p className="mt-0.5 text-xs text-muted">{hint}</p>}
    </div>
  );
}
