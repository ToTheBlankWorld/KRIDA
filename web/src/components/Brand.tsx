import { cn } from "../lib/cn";

/**
 * The KRIDA mark: a bold geometric K cut into an acid-lime tile.
 *
 * The tile paints its own gradient via `.brand-tile` and the glyph inherits
 * `currentColor`, so the same component reads correctly on dark, light and
 * flattened print surfaces without a second asset.
 */
export function BrandMark({ className }: { className?: string }) {
  return (
    <span
      className={cn(
        "brand-tile relative grid size-10 shrink-0 place-items-center overflow-hidden rounded-[0.95rem]",
        className,
      )}
      aria-hidden="true"
    >
      <svg viewBox="0 0 40 40" className="size-[68%]" fill="none">
        <path
          d="M12.8 10.6v18.8M27.4 10.6 17 20l10.4 9.4"
          stroke="currentColor"
          strokeWidth="4.6"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
    </span>
  );
}
