import type * as React from "react";
import { cn } from "cn";

/**
 * Multiline text input. Glisse has no textarea, so this keeps the native
 * element and wears the same glass surface as Glisse's fields (index.css).
 */
function Textarea({
  className,
  invalid = false,
  ...props
}: React.ComponentProps<"textarea"> & { invalid?: boolean }) {
  return (
    <textarea
      data-slot="textarea"
      aria-invalid={invalid || undefined}
      className={cn("glass-textarea", className)}
      {...props}
    />
  );
}

export { Textarea };
