import type * as React from "react";
import { cn } from "cn";

/** Multiline text input on the same ruled field surface as Input. */
function Textarea({
  className,
  invalid = false,
  ...props
}: React.ComponentProps<"textarea"> & { invalid?: boolean }) {
  return (
    <textarea
      data-slot="textarea"
      aria-invalid={invalid || undefined}
      className={cn("krida-textarea field-shell", className)}
      {...props}
    />
  );
}

export { Textarea };
