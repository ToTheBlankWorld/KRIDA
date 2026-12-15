import { Slot } from "@radix-ui/react-slot";
import type { ComponentProps } from "react";

import { cn } from "../../lib/cn";

export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";
export type ButtonSize = "sm" | "md";

const VARIANTS: Record<ButtonVariant, string> = {
  primary:
    "bg-accent text-accent-text hover:bg-accent-strong active:translate-y-px shadow-[0_1px_0_0_color-mix(in_srgb,white_28%,transparent)_inset,0_8px_20px_-12px_color-mix(in_srgb,var(--krida-accent)_55%,transparent)]",
  secondary:
    "bg-surface-2 text-text border border-border hover:border-border-strong hover:bg-surface",
  ghost: "bg-transparent text-muted hover:bg-surface-2/80 hover:text-text",
  danger:
    "bg-critical-soft text-critical border border-critical/40 hover:border-critical hover:bg-critical/15",
};

const SIZES: Record<ButtonSize, string> = {
  sm: "h-8 px-3 text-xs gap-1.5",
  md: "h-10 px-4 text-sm gap-2",
};

interface ButtonProps extends ComponentProps<"button"> {
  variant?: ButtonVariant;
  size?: ButtonSize;
  /** Renders the child element instead of a `button`, for links styled as buttons. */
  asChild?: boolean;
}

/**
 * The one button.
 *
 * Every variant has a visible focus ring and a disabled state that does not
 * rely on opacity alone: a washed-out primary button is still obviously a
 * button, but the cursor and the `aria-disabled` semantics are what a keyboard
 * or screen-reader user actually encounters.
 */
export function Button({
  variant = "primary",
  size = "md",
  asChild = false,
  className,
  type,
  ...props
}: ButtonProps) {
  const Component = asChild ? Slot : "button";
  return (
    <Component
      type={asChild ? undefined : (type ?? "button")}
      className={cn(
        "inline-flex select-none items-center justify-center whitespace-nowrap rounded-lg font-semibold tracking-[-0.01em]",
        "transition-[background-color,border-color,color,box-shadow,transform] duration-150",
        "outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 focus-visible:ring-offset-bg",
        "disabled:pointer-events-none disabled:opacity-45",
        VARIANTS[variant],
        SIZES[size],
        className,
      )}
      {...props}
    />
  );
}
