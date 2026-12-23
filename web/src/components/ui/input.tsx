import type { ComponentProps } from "react";

import { cn } from "../../lib/cn";

/** A labelled text input with an inline error message. */
export function Input({
  className,
  invalid = false,
  ...props
}: ComponentProps<"input"> & { invalid?: boolean }) {
  return (
    <input
      className={cn(
        "field-shell h-10 w-full rounded-lg border px-3 text-sm text-text shadow-[inset_0_1px_2px_rgba(0,0,0,0.08)] placeholder:text-muted/60",
        "outline-none transition-[border-color,box-shadow] duration-150",
        "focus-visible:border-accent focus-visible:ring-2 focus-visible:ring-accent/25",
        "disabled:cursor-not-allowed disabled:opacity-55",
        invalid ? "border-critical" : "border-border hover:border-border-strong",
        className,
      )}
      aria-invalid={invalid || undefined}
      {...props}
    />
  );
}

/** A multi-line text input, for notes that would not fit one line. */
export function Textarea({
  className,
  invalid = false,
  ...props
}: ComponentProps<"textarea"> & { invalid?: boolean }) {
  return (
    <textarea
      className={cn(
        "field-shell min-h-20 w-full rounded-lg border px-3 py-2 text-sm text-text shadow-[inset_0_1px_2px_rgba(0,0,0,0.08)] placeholder:text-muted/60",
        "outline-none transition-[border-color,box-shadow] duration-150",
        "focus-visible:border-accent focus-visible:ring-2 focus-visible:ring-accent/25",
        "disabled:cursor-not-allowed disabled:opacity-55",
        invalid ? "border-critical" : "border-border hover:border-border-strong",
        className,
      )}
      aria-invalid={invalid || undefined}
      {...props}
    />
  );
}
