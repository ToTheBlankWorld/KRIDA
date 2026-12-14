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
    <span className={cn("inline-flex items-center gap-2", className)} role="status">
      <span
        aria-hidden="true"
        className={cn(
          "animate-spin rounded-full border-2 border-border-strong border-t-accent",
          size === "sm" ? "size-3.5" : "size-5",
        )}
      />
      <span className="text-xs text-muted">{label}</span>
    </span>
  );
}
