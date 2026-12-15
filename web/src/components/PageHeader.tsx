import type { ReactNode } from "react";

/** A consistent title block above a screen. */
export function PageHeader({
  title,
  description,
  actions,
}: {
  title: string;
  description?: string;
  actions?: ReactNode;
}) {
  return (
    <div className="mb-6 flex flex-wrap items-end justify-between gap-4">
      <div className="min-w-0">
        <h1 className="text-2xl font-semibold tracking-[-0.035em] text-text lg:text-[28px] lg:leading-tight">
          {title}
        </h1>
        {description !== undefined && (
          <p className="mt-1.5 max-w-3xl text-[13px] leading-relaxed text-muted">{description}</p>
        )}
      </div>
      {actions !== undefined && (
        <div className="flex flex-wrap items-center gap-2">{actions}</div>
      )}
    </div>
  );
}
