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
        "h-10 w-full rounded-md border bg-surface px-3 text-sm text-text placeholder:text-muted/70",
        "outline-none transition-colors duration-150",
        "focus-visible:border-accent focus-visible:ring-2 focus-visible:ring-focus/40",
        "disabled:cursor-not-allowed disabled:opacity-60",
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
        "min-h-20 w-full rounded-md border bg-surface px-3 py-2 text-sm text-text placeholder:text-muted/70",
        "outline-none transition-colors duration-150",
        "focus-visible:border-accent focus-visible:ring-2 focus-visible:ring-focus/40",
        "disabled:cursor-not-allowed disabled:opacity-60",
        invalid ? "border-critical" : "border-border hover:border-border-strong",
        className,
      )}
      aria-invalid={invalid || undefined}
      {...props}
    />
  );
}
