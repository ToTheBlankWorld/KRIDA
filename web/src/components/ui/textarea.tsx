import type * as React from "react";
import { cn } from "cn";

/** shadcn/ui Textarea, themed with KRIDA's design tokens. */
function Textarea({
  className,
  invalid = false,
  ...props
}: React.ComponentProps<"textarea"> & { invalid?: boolean }) {
  return (
    <textarea
      data-slot="textarea"
      aria-invalid={invalid || undefined}
      className={cn(
        "field-shell min-h-20 w-full rounded-lg border px-3 py-2 text-sm text-text shadow-[inset_0_1px_2px_rgba(0,0,0,0.08)] outline-none transition-[border-color,box-shadow] duration-150 placeholder:text-muted/60 focus-visible:border-accent focus-visible:ring-2 focus-visible:ring-accent/25 disabled:cursor-not-allowed disabled:opacity-55",
        invalid ? "border-critical" : "border-border hover:border-border-strong",
        className,
      )}
      {...props}
    />
  );
}

export { Textarea };
