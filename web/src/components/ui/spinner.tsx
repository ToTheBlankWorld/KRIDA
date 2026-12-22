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
      <span
        aria-hidden="true"
        className={cn(
          "inline-block shrink-0 animate-spin rounded-full border-2 border-border-strong/45 border-t-accent",
          size === "sm" ? "size-3.5" : "size-4",
        )}
      />
      <span className="text-xs font-medium text-muted">{label}</span>
    </span>
  );
}
