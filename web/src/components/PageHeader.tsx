import type { ReactNode } from "react";

/** A consistent title block above a screen. */
export function PageHeader({
  title,
  description,
  eyebrow,
  actions,
}: {
  title: string;
  description?: string;
  /** A short monospaced kicker above the title. */
  eyebrow?: string;
  actions?: ReactNode;
}) {
  return (
    <div className="rise mb-7 flex flex-wrap items-end justify-between gap-4">
      <div className="min-w-0">
        {eyebrow !== undefined && (
          <p className="mb-2.5 flex items-center gap-2.5 font-mono text-[10px] font-semibold uppercase tracking-[0.16em] text-accent">
            <span className="h-px w-5 bg-accent" aria-hidden="true" />
            {eyebrow}
          </p>
        )}
        <h1 className="text-[32px] font-semibold leading-[1.02] tracking-[-0.045em] text-text lg:text-[42px]">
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
