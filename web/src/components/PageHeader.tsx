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
    <div className="mb-7 flex flex-wrap items-end justify-between gap-4">
      <div className="min-w-0">
        <div className="mb-2 flex items-center gap-2" aria-hidden="true">
          <span className="h-1.5 w-4 rounded-full bg-accent" />
          <span className="h-1.5 w-1.5 rounded-full bg-accent/50" />
        </div>
        <h1 className="text-[30px] font-bold leading-none tracking-[-0.045em] text-text lg:text-[38px]">
          {title}
        </h1>
        {description !== undefined && (
          <p className="mt-3 max-w-3xl text-[13px] leading-relaxed text-muted">{description}</p>
        )}
      </div>
      {actions !== undefined && (
        <div className="flex flex-wrap items-center gap-2">{actions}</div>
      )}
    </div>
  );
}
