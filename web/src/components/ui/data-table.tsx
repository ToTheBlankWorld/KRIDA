import { ArrowDown, ArrowUp, ArrowUpDown } from "lucide-react";
import type { ReactNode } from "react";

import { cn } from "../../lib/cn";
import {
  Table as ShadcnTable,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "./table";

/**
 * KRIDA's data-table wrapper around the shadcn/ui Table primitives.
 *
 * The container scrolls horizontally rather than truncating columns: on a
 * narrow console the value that matters is often the rightmost one, and a
 * table that silently hides it is worse than one that scrolls. `scope="col"` is
 * set on every header so a screen reader can associate a cell with its column.
 * The scroll container is a tab stop: a keyboard user on a narrow screen has
 * no other way to reach the columns past the right edge.
 */
export function Table({ className, ...props }: React.ComponentProps<"table">) {
  return <ShadcnTable className={className} {...props} />;
}

export function Thead({ children }: { children: ReactNode }) {
  return <TableHeader>{children}</TableHeader>;
}

export function Tbody({ children }: { children: ReactNode }) {
  return <TableBody>{children}</TableBody>;
}

export function Tr({ children, className }: { children: ReactNode; className?: string }) {
  return <TableRow className={className}>{children}</TableRow>;
}

/**
 * A header cell.
 *
 * Passing `onSort` makes the header the sort control for its column. The
 * `aria-sort` value lives on the `th`, which is where assistive technology
 * expects it; the button inside carries the click target and the visible icon.
 */
export function Th({
  children,
  className,
  sort,
  onSort,
}: {
  children: ReactNode;
  className?: string;
  /** Current direction for this column, or `undefined` when another column sorts. */
  sort?: "asc" | "desc";
  onSort?: () => void;
}) {
  const ariaSort =
    onSort === undefined
      ? undefined
      : sort === "asc"
        ? ("ascending" as const)
        : sort === "desc"
          ? ("descending" as const)
          : ("none" as const);

  return (
    // Headers are short labels; letting one break mid-word makes a column look
    // like two. Cells keep wrapping, because a detail string must.
    <TableHead scope="col" aria-sort={ariaSort} className={cn("font-medium", className)}>
      {onSort === undefined ? (
        children
      ) : (
        <button
          type="button"
          onClick={onSort}
          className={cn(
            "-mx-1 inline-flex items-center gap-1 rounded px-1 py-0.5",
            "transition-colors hover:text-text focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus",
            sort === undefined ? "text-muted" : "text-text",
          )}
        >
          {children}
          {sort === "asc" ? (
            <ArrowUp className="size-3" aria-hidden="true" />
          ) : sort === "desc" ? (
            <ArrowDown className="size-3" aria-hidden="true" />
          ) : (
            <ArrowUpDown className="size-3 opacity-40" aria-hidden="true" />
          )}
        </button>
      )}
    </TableHead>
  );
}

export function Td({ children, className }: { children: ReactNode; className?: string }) {
  return <TableCell className={className}>{children}</TableCell>;
}
