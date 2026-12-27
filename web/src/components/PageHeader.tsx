import type { ReactNode } from "react";

/**
 * The title block above every routed screen.
 *
 * The section index is the broadcast-style chapter marker ("01 / MONITOR").
 */
export function PageHeader({
  title,
  description,
  actions,
  index,
}: {
  title: string;
  description?: string;
  actions?: ReactNode;
  index?: string;
}) {
  return (
    <div className="page-header relative mb-6 flex flex-wrap items-end justify-between gap-x-6 gap-y-4 border-b border-border pb-4">
      <div className="min-w-0">
        {index !== undefined && (
          <p className="mb-2 font-mono text-[10.5px] font-semibold uppercase tracking-[0.16em] text-muted">
            {index}
          </p>
        )}
        <h1 className="type-display text-balance text-[42px] leading-[0.9] text-text sm:text-[52px] lg:text-[60px]">
          {title}
        </h1>
        {description !== undefined && (
          <p className="mt-2.5 max-w-2xl text-[13.5px] leading-relaxed text-muted">{description}</p>
        )}
      </div>
      {actions !== undefined && (
        <div className="flex max-w-full flex-wrap items-center gap-2">{actions}</div>
      )}
    </div>
  );
}
