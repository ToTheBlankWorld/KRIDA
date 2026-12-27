import type * as React from "react";
import { cva, type VariantProps } from "class-variance-authority";
import { cn } from "cn";
import { Slot } from "radix-ui";

import { CountUp } from "./count-up";

export type BadgeTone =
  | "neutral"
  | "accent"
  | "critical"
  | "warning"
  | "info"
  | "success";

/**
 * KRIDA's status tag: a rectangular mono label, never a pill.
 * Tone is never the only signal — the words carry the meaning.
 */
const badgeVariants = cva(
  "group/badge inline-flex w-fit shrink-0 items-center justify-center gap-1.5 whitespace-nowrap rounded-[3px] border px-2 py-1 font-mono text-[10px] font-semibold uppercase leading-none tracking-[0.07em] transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus [&>svg]:pointer-events-none [&>svg]:size-3",
  {
    variants: {
      tone: {
        neutral: "border-border-strong bg-surface-2 text-muted",
        accent: "border-accent/35 bg-accent-soft text-accent",
        critical: "border-critical/40 bg-critical-soft text-critical",
        warning: "border-warning/40 bg-warning-soft text-warning",
        info: "border-info/40 bg-info-soft text-info",
        success: "border-success/40 bg-success-soft text-success",
      },
    },
    defaultVariants: {
      tone: "neutral",
    },
  },
);

export interface BadgeProps
  extends React.ComponentProps<"span">,
    VariantProps<typeof badgeVariants> {
  dot?: boolean;
  asChild?: boolean;
}

function Badge({
  className,
  tone = "neutral",
  dot = false,
  asChild = false,
  children,
  ...props
}: BadgeProps) {
  const Comp = asChild ? Slot.Root : "span";
  return (
    <Comp
      data-slot="badge"
      data-tone={tone}
      className={cn(badgeVariants({ tone }), className)}
      {...props}
    >
      {dot && (
        <span className="badge-dot size-1.5 shrink-0 rounded-[1px] bg-current" aria-hidden="true" />
      )}
      {children}
    </Comp>
  );
}

/** A metric cell used by the overview telemetry strip. */
export function Stat({
  label,
  value,
  hint,
  tone = "neutral",
  icon,
  className,
}: {
  label: string;
  value: React.ReactNode;
  hint?: string;
  tone?: BadgeTone;
  icon?: React.ReactNode;
  className?: string;
}) {
  const valueTone: Record<BadgeTone, string> = {
    neutral: "text-text",
    accent: "text-accent",
    critical: "text-critical",
    warning: "text-warning",
    info: "text-info",
    success: "text-text",
  };
  return (
    <div
      className={cn(
        "flex min-w-0 flex-col bg-surface px-4 py-3.5 transition-colors duration-150 hover:bg-surface-2 sm:px-5 sm:py-4",
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <span className="font-mono text-[10px] font-semibold uppercase tracking-[0.12em] text-muted">
          {label}
        </span>
        {icon !== undefined && <span className="shrink-0 text-muted">{icon}</span>}
      </div>
      <p className={cn("type-stat mt-3 text-[40px] sm:text-[44px]", valueTone[tone])}>
        {typeof value === "number" ? <CountUp value={value} /> : value}
      </p>
      {hint !== undefined && <p className="mt-2 text-[11.5px] leading-snug text-muted">{hint}</p>}
    </div>
  );
}

export { Badge, badgeVariants };
