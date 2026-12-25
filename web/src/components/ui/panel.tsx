import type { ComponentProps, ReactNode } from "react";
import { Glass } from "glisse";

import { cn } from "../../lib/cn";

/**
 * KRIDA's card, now a surface of Glisse's Liquid Glass.
 *
 * `Glass` renders a plain div whose shape comes from its border-radius; the
 * ambient backdrop behind the shell gives it colour and motion to frost. The
 * semantic header stays the same as before, with a hairline divider.
 */
export function Card({ className, ...props }: ComponentProps<"section">) {
  return (
    <Glass
      className={cn("krida-card overflow-hidden rounded-2xl", className)}
      {...(props as ComponentProps<"div">)}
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
        "flex flex-wrap items-start justify-between gap-3 border-b border-border/60 px-5 py-4",
        className,
      )}
    >
      <div className="min-w-0">
        <h2 className="type-title text-balance text-[16px] leading-5 text-text">{title}</h2>
        {description !== undefined && (
          <p className="mt-1 max-w-2xl text-[12.5px] leading-relaxed text-muted">{description}</p>
        )}
      </div>
      {actions !== undefined && (
        <div className="flex shrink-0 items-center gap-2">{actions}</div>
      )}
    </div>
  );
}
