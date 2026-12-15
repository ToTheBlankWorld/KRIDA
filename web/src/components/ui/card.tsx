import type { ComponentProps, ReactNode } from "react";

import { cn } from "../../lib/cn";

/** A bordered surface used for panels and metric cards. */
export function Card({ className, ...props }: ComponentProps<"section">) {
  return (
    <section
      className={cn(
        "rounded-xl border border-border bg-surface/95 shadow-[inset_0_1px_0_0_color-mix(in_srgb,white_4%,transparent),0_18px_40px_-32px_rgba(0,0,0,0.7)]",
        className,
      )}
      {...props}
    />
  );
}

/** The header strip of a card, with a title and optional trailing content. */
export function CardHeader({
  title,
  description,
  actions,
  className,
}: {
  title: string;
  description?: string;
  actions?: ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        "flex flex-wrap items-start justify-between gap-3 border-b border-border/80 px-5 py-4",
        className,
      )}
    >
      <div className="min-w-0">
        <h2 className="text-[13px] font-semibold tracking-[-0.01em] text-text">{title}</h2>
        {description !== undefined && (
          <p className="mt-1 max-w-2xl text-xs leading-relaxed text-muted">{description}</p>
        )}
      </div>
      {actions !== undefined && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
    </div>
  );
}
