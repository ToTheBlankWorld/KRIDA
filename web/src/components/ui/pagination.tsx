import { ChevronLeft, ChevronRight } from "lucide-react";

import { Button } from "./button";

/**
 * A paged list footer.
 *
 * The counts are announced rather than left to the eye: "Showing 1-50 of 120"
 * tells a screen-reader user where they are, and the buttons carry explicit
 * labels because "Previous" beside a disabled arrow is ambiguous about what it
 * navigates. Both buttons are disabled at the ends instead of hidden, so the
 * control does not jump around as pages change.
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
  /** What the rows are called, for the summary line. */
  noun?: string;
}) {
  if (total === 0) return null;

  const first = offset - 0 + 1;
  const last = Math.min(offset + limit, total);
  const hasPrevious = offset > 0;
  const hasNext = offset + limit < total;
  const page = Math.floor(offset / limit) + 1;
  const pages = Math.max(1, Math.ceil(total / limit));

  return (
    <nav
      aria-label="Pagination"
      className="flex flex-wrap items-center justify-between gap-3 border-t border-border/80 bg-surface-2/25 px-4 py-3"
    >
      <p className="text-xs text-muted" role="status">
        Showing <span className="numeric text-text">{first}</span>-
        <span className="numeric text-text">{last}</span> of{" "}
        <span className="numeric text-text">{total}</span> {noun}
      </p>
      <div className="flex items-center gap-2">
        <span className="text-xs text-muted">
          Page <span className="numeric text-text">{page}</span> of{" "}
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
