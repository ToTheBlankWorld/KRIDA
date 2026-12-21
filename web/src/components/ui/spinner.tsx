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
          "relative inline-grid shrink-0 place-items-center",
          size === "sm" ? "size-3.5" : "size-5",
        )}
      >
        <span className="absolute inset-0 animate-spin rounded-full border-2 border-border-strong/55 border-t-accent" />
        <span className="size-1 rounded-full bg-accent motion-safe:animate-pulse-soft" />
      </span>
      <span className="font-mono text-[10px] font-semibold uppercase tracking-[0.14em] text-muted">
        {label}
      </span>
    </span>
  );
}
