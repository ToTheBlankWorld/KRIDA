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
          "inline-block animate-[spin_700ms_linear_infinite] rounded-full border-2 border-current border-r-transparent text-accent",
          size === "sm" ? "size-3.5" : "size-5",
        )}
      />
      <span className="text-xs font-medium text-muted">{label}</span>
    </span>
  );
}
