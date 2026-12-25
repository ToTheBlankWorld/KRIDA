import { Spinner as GlisseSpinner } from "glisse";

import { cn } from "../../lib/cn";

/** A spinner with a text label a screen reader will announce. */
export function Spinner({
  size = "md",
  label = "Loading",
  className,
}: {
  size?: "sm" | "md";
  label?: string;
  className?: string;
}) {
  return (
    <span className={cn("inline-flex items-center gap-2.5", className)} role="status">
      <GlisseSpinner size={size === "sm" ? "sm" : "md"} aria-hidden="true" />
      <span className="text-xs font-medium text-muted">{label}</span>
    </span>
  );
}
