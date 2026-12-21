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
  accent: "bg-accent-soft text-accent border-accent/35",
  critical: "bg-critical-soft text-critical border-critical/35",
  warning: "bg-warning-soft text-warning border-warning/35",
  info: "bg-info-soft text-info border-info/35",
  success: "bg-success-soft text-success border-success/35",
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
        "inline-flex items-center gap-1.5 rounded-full border px-2.5 py-[3px] font-mono text-[10px] font-semibold uppercase leading-none tracking-[0.09em]",
        TONES[tone],
        className,
      )}
      {...props}
    >
      {dot && (
        <span
          className="size-1.5 shrink-0 rounded-full bg-current shadow-[0_0_0_2px_color-mix(in_srgb,currentColor_22%,transparent)]"
          aria-hidden="true"
        />
      )}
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
    info: "text-info",
    success: "text-success",
  };
  return (
    <div className={cn("stat-card group panel relative overflow-hidden rounded-2xl p-4", className)}>
      <div className="relative flex items-center justify-between gap-2">
        <span className="micro-label">{label}</span>
        {icon !== undefined && (
          <span className="grid size-8 place-items-center rounded-lg border border-border/80 bg-surface-2/70 transition-colors duration-200 group-hover:border-accent/45">
            {icon}
          </span>
        )}
      </div>
      <p
        className={cn(
          "numeric relative mt-4 text-[30px] leading-none font-semibold sm:text-[32px]",
          valueTone[tone],
        )}
      >
        {typeof value === "number" ? <CountUp value={value} /> : value}
      </p>
      {hint !== undefined && (
        <p className="relative mt-2.5 text-[11px] leading-snug text-muted">{hint}</p>
      )}
    </div>
  );
}
