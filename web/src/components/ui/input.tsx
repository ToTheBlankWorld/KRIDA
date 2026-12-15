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
        "h-10 w-full rounded-lg border bg-surface px-3 text-sm text-text placeholder:text-muted/60",
        "shadow-[inset_0_1px_2px_0_rgba(0,0,0,0.12)] outline-none transition-colors duration-150",
        "focus-visible:border-accent focus-visible:ring-2 focus-visible:ring-focus/35",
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
        "min-h-20 w-full rounded-lg border bg-surface px-3 py-2 text-sm text-text placeholder:text-muted/60",
        "shadow-[inset_0_1px_2px_0_rgba(0,0,0,0.12)] outline-none transition-colors duration-150",
        "focus-visible:border-accent focus-visible:ring-2 focus-visible:ring-focus/35",
        "disabled:cursor-not-allowed disabled:opacity-55",
        invalid ? "border-critical" : "border-border hover:border-border-strong",
        className,
      )}
      aria-invalid={invalid || undefined}
      {...props}
    />
  );
}
