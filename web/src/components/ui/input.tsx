import type * as React from "react";
import { cn } from "cn";

/**
 * shadcn/ui Input, themed with KRIDA's design tokens and an `invalid` prop
 * that maps to `aria-invalid`.
 */
function Input({
  className,
  type,
  invalid = false,
  ...props
}: React.ComponentProps<"input"> & { invalid?: boolean }) {
  return (
    <input
      type={type}
      data-slot="input"
      aria-invalid={invalid || undefined}
      className={cn(
        "field-shell h-10 w-full min-w-0 rounded-lg border px-3 text-sm text-text shadow-[inset_0_1px_2px_rgba(0,0,0,0.08)] outline-none transition-[border-color,box-shadow] duration-150 placeholder:text-muted/60 focus-visible:border-accent focus-visible:ring-2 focus-visible:ring-accent/25 disabled:cursor-not-allowed disabled:opacity-55",
        invalid ? "border-critical" : "border-border hover:border-border-strong",
        className,
      )}
      {...props}
    />
  );
}

export { Input };
