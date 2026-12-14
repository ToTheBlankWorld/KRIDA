import type { ComponentProps, ReactNode } from "react";

import { cn } from "../../lib/cn";

/**
 * A data table.
 *
 * The container scrolls horizontally rather than truncating columns: on a
 * narrow console the value that matters is often the rightmost one, and a
 * table that silently hides it is worse than one that scrolls. `scope="col"` is
 * set on every header so a screen reader can associate a cell with its column.
 */
export function Table({ className, ...props }: ComponentProps<"table">) {
  return (
    <div className="w-full overflow-x-auto">
      <table
        className={cn("w-full border-collapse text-left text-sm", className)}
        {...props}
      />
    </div>
  );
}

export function Thead({ children }: { children: ReactNode }) {
  return (
    <thead className="border-b border-border text-[11px] uppercase tracking-wider text-muted">
      {children}
    </thead>
  );
}

export function Tbody({ children }: { children: ReactNode }) {
  return <tbody className="divide-y divide-border/70">{children}</tbody>;
}

export function Tr({ children, className }: { children: ReactNode; className?: string }) {
  return <tr className={cn("transition-colors hover:bg-surface-2/60", className)}>{children}</tr>;
}

export function Th({ children, className }: { children: ReactNode; className?: string }) {
  return (
    // Headers are short labels; letting one break mid-word makes a column look
    // like two. Cells keep wrapping, because a detail string must.
    <th scope="col" className={cn("whitespace-nowrap px-4 py-2.5 font-semibold", className)}>
      {children}
    </th>
  );
}

export function Td({ children, className }: { children: ReactNode; className?: string }) {
  return <td className={cn("px-4 py-2.5 align-middle", className)}>{children}</td>;
}
