import { ChevronLeft, ChevronRight } from "lucide-react";

import { Button } from "./button";

/**
 * A paged list footer. Counts are announced through `role="status"` and both
 * buttons stay rendered but disabled at the ends so the controls do not jump.
 */
export function Pagination({
  total,
  limit,
  offset,
  onChange,
  noun = "rows",
}: {
  total: number;
  limit: number;
  offset: number;
  onChange: (offset: number) => void;
  noun?: string;
}) {
  if (total === 0) return null;

  const first = offset + 1;
  const last = Math.min(offset + limit, total);
  const hasPrevious = offset > 0;
  const hasNext = offset + limit < total;
  const page = Math.floor(offset / limit) + 1;
  const pages = Math.max(1, Math.ceil(total / limit));

  return (
    <nav
      aria-label="Pagination"
      className="flex flex-wrap items-center justify-between gap-3 border-t border-border bg-surface-2/45 px-4 py-3"
    >
      <p className="text-xs text-muted" role="status">
        Showing <span className="numeric text-text">{first}</span>-
        <span className="numeric text-text">{last}</span> of{" "}
        <span className="numeric text-text">{total}</span> {noun}
      </p>
      <div className="flex items-center gap-2">
        <span className="font-mono text-[10.5px] uppercase tracking-[0.06em] text-muted">
          Page <span className="numeric text-text">{page}</span> /{" "}
          <span className="numeric text-text">{pages}</span>
        </span>
        <Button
          variant="secondary"
          size="sm"
          disabled={!hasPrevious}
          aria-label="Previous page"
          onClick={() => onChange(Math.max(0, offset - limit))}
        >
          <ChevronLeft className="size-3.5" aria-hidden="true" />
          Previous
        </Button>
        <Button
          variant="secondary"
          size="sm"
          disabled={!hasNext}
          aria-label="Next page"
          onClick={() => onChange(offset + limit)}
        >
          Next
          <ChevronRight className="size-3.5" aria-hidden="true" />
        </Button>
      </div>
    </nav>
  );
}
