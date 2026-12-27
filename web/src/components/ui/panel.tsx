import type { ComponentProps, ReactNode } from "react";

import { cn } from "../../lib/cn";

/** A solid ruled panel from the Night Broadcast system. */
export function Card({ className, ...props }: ComponentProps<"section">) {
  return <section className={cn("panel overflow-hidden", className)} {...props} />;
}

/** The header strip of a panel: a broadcast section title and optional trailing controls. */
export function CardHeader({
  title,
  description,
  actions,
  className,
  index,
}: {
  title: string;
  description?: string;
  actions?: ReactNode;
  className?: string;
  index?: string;
}) {
  return (
    <div
      className={cn(
        "flex flex-wrap items-start justify-between gap-3 border-b border-border px-4 py-3.5 sm:px-5",
        className,
      )}
    >
      <div className="min-w-0">
        <div className="flex items-baseline gap-2.5">
          {index !== undefined && (
            <span className="font-mono text-[10px] font-semibold tracking-[0.1em] text-muted">
              {index}
            </span>
          )}
          <h2 className="type-title text-balance text-[21px] leading-none text-text">{title}</h2>
        </div>
        {description !== undefined && (
          <p className="mt-1.5 max-w-2xl text-[12.5px] leading-relaxed text-muted">{description}</p>
        )}
      </div>
      {actions !== undefined && (
        <div className="flex min-w-0 max-w-full flex-wrap items-center gap-2 sm:shrink-0">{actions}</div>
      )}
    </div>
  );
}
