import type { ComponentProps, ReactNode } from "react";

import { cn } from "../../lib/cn";

/** A surface used for panels and metric cards. */
export function Card({ className, ...props }: ComponentProps<"section">) {
  return <section className={cn("panel", className)} {...props} />;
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
        "flex flex-wrap items-start justify-between gap-3 border-b border-border/70 px-5 py-4",
        className,
      )}
    >
      <div className="min-w-0">
        <h2 className="flex items-center gap-2.5 text-[13px] font-semibold tracking-[-0.015em] text-text">
          <span className="h-3.5 w-[3px] rounded-full bg-accent" aria-hidden="true" />
          {title}
        </h2>
        {description !== undefined && (
          <p className="mt-1 max-w-2xl pl-[13px] text-xs leading-relaxed text-muted">{description}</p>
        )}
      </div>
      {actions !== undefined && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
    </div>
  );
}
