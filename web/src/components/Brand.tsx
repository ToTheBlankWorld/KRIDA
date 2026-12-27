import { cn } from "../lib/cn";

/**
 * The KRIDA mark: a block-cut K for the "Night Broadcast" identity.
 *
 * The tile is a flat volt square with square corners; the glyph is cut from the
 * foreground so the same component reads on both themes and in print.
 */
export function BrandMark({ className }: { className?: string }) {
  return (
    <span
      className={cn(
        "brand-tile relative grid size-10 shrink-0 place-items-center overflow-hidden",
        className,
      )}
      aria-hidden="true"
    >
      <svg viewBox="0 0 40 40" className="size-full" fill="none">
        <path d="M10.5 8v24M28 8 15 20l13 12" stroke="currentColor" strokeWidth="5.2" strokeLinecap="square" />
        <rect x="30" y="6" width="5" height="5" fill="currentColor" opacity="0.55" />
      </svg>
    </span>
  );
}

/** Horizontal wordmark used in the rail, login masthead and loader. */
export function BrandLockup({ className, compact = false }: { className?: string; compact?: boolean }) {
  return (
    <span className={cn("flex items-center gap-3", className)}>
      <BrandMark className={compact ? "size-9" : "size-10"} />
      <span className="min-w-0">
        <span className="type-display block text-[24px] leading-none tracking-[0.03em] text-text">
          KRIDA
        </span>
        {!compact && (
          <span className="mt-0.5 block font-mono text-[9.5px] font-semibold uppercase tracking-[0.2em] text-muted">
            Venue control
          </span>
        )}
      </span>
    </span>
  );
}
