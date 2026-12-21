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
        "inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 font-mono text-[10px] font-semibold uppercase tracking-[0.08em]",
        TONES[tone],
        className,
      )}
      {...props}
    >
      {dot && (
        <span
          className="size-1.5 shrink-0 rounded-full bg-current shadow-[0_0_0_2px_color-mix(in_srgb,currentColor_20%,transparent)]"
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
  const glowTone: Record<BadgeTone, string> = {
    neutral: "bg-border-strong",
    accent: "bg-accent",
    critical: "bg-critical",
    warning: "bg-warning",
    info: "bg-info",
    success: "bg-success",
  };
  return (
    <div className="group panel relative overflow-hidden rounded-2xl p-4 transition duration-200 hover:-translate-y-0.5 hover:border-border-strong">
      <span
        className={cn(
          "pointer-events-none absolute -right-8 -top-10 size-24 rounded-full opacity-20 blur-2xl transition-opacity duration-300 group-hover:opacity-40",
          glowTone[tone],
        )}
        aria-hidden="true"
      />
      <div className="relative flex items-center justify-between gap-2">
        <span className="micro-label">{label}</span>
        {icon !== undefined && (
          <span className="grid size-8 place-items-center rounded-xl border border-border/80 bg-surface-2/70">
            {icon}
          </span>
        )}
      </div>
      <p
        className={cn(
          "numeric relative mt-3 text-[30px] leading-none font-semibold",
          valueTone[tone],
        )}
      >
        {value}
      </p>
      {hint !== undefined && <p className="relative mt-2.5 text-[11px] text-muted">{hint}</p>}
    </div>
  );
}
