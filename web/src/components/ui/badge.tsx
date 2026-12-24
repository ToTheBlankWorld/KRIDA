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
 * shadcn/ui Badge, with KRIDA's semantic status tones.
 *
 * Tone is never the only signal: the text itself carries the meaning, so the
 * badge survives a monochrome display, a screenshot pasted into a ticket, and
 * a form of colour blindness that collapses the palette.
 */
const badgeVariants = cva(
  "group/badge inline-flex w-fit shrink-0 items-center justify-center gap-1.5 whitespace-nowrap rounded-full border px-2 py-0.5 text-[11px] font-semibold capitalize leading-none transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus [&>svg]:pointer-events-none [&>svg]:size-3",
  {
    variants: {
      tone: {
        neutral: "border-border bg-surface-2 text-muted",
        accent: "border-accent/25 bg-accent-soft text-accent",
        critical: "border-critical/30 bg-critical-soft text-critical",
        warning: "border-warning/30 bg-warning-soft text-warning",
        info: "border-info/30 bg-info-soft text-info",
        success: "border-success/30 bg-success-soft text-success",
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
  /** Draws a small status dot before the content. */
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
        <span className="badge-dot size-1.5 shrink-0 rounded-full bg-current" aria-hidden="true" />
      )}
      {children}
    </Comp>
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
        "bg-surface px-4 py-4 transition-colors duration-200 hover:bg-surface-2/35 sm:px-5 sm:py-[18px]",
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <span className="text-[11.5px] font-semibold text-muted">{label}</span>
        {icon !== undefined && <span className="shrink-0 text-muted">{icon}</span>}
      </div>
      <p className={cn("type-stat mt-3 text-[34px] sm:text-[38px]", valueTone[tone])}>
        {typeof value === "number" ? <CountUp value={value} /> : value}
      </p>
      {hint !== undefined && <p className="mt-2 text-[11.5px] leading-snug text-muted">{hint}</p>}
    </div>
  );
}

export { Badge, badgeVariants };
