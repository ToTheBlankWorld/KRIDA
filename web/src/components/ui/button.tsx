import type * as React from "react";
import { Button as GlisseButton } from "glisse";

import { cn } from "../../lib/cn";

type ButtonVariant =
  | "primary"
  | "secondary"
  | "ghost"
  | "danger"
  | "default"
  | "outline"
  | "destructive"
  | "link";

type ButtonSize =
  | "sm"
  | "md"
  | "default"
  | "lg"
  | "icon"
  | "icon-sm"
  | "icon-xs"
  | "icon-lg";

type GlisseSize = "sm" | "md" | "lg";

/**
 * KRIDA's button, drawn by Glisse's Liquid Glass Button.
 *
 * The console's existing vocabulary (primary/secondary/ghost/danger and the
 * compact/size scale) maps onto Glisse's glass/filled/destructive variants and
 * 28/32/40 px control heights. Links that should wear WebGL glass use
 * `GlassLinkButton` instead, keeping the Liquid Glass engine out of first load.
 */
export interface ButtonProps
  extends Omit<React.ComponentProps<"button">, "children"> {
  variant?: ButtonVariant;
  size?: ButtonSize;
  /** Shows Glisse's spinner in the icon slot and takes no presses. */
  loading?: boolean;
  children?: React.ReactNode;
}

function glisseSize(size: ButtonSize | undefined): GlisseSize {
  switch (size) {
    case "sm":
    case "icon-xs":
      return "sm";
    case "md":
    case "icon-sm":
      return "md";
    default:
      return "lg";
  }
}

function isIconOnly(size: ButtonSize | undefined): boolean {
  return size !== undefined && size.startsWith("icon");
}

function Button({
  className,
  variant = "primary",
  size = "md",
  loading = false,
  children,
  ...props
}: ButtonProps) {
  const filled = variant === "primary" || variant === "default";
  const destructive = variant === "danger" || variant === "destructive";
  const ghost = variant === "ghost";
  const iconOnly = isIconOnly(size);

  return (
    <GlisseButton
      variant={filled ? "filled" : "glass"}
      destructive={destructive}
      loading={loading}
      size={glisseSize(size)}
      icon={iconOnly ? children : undefined}
      className={cn(
        ghost && "krida-glass-ghost font-medium",
        variant === "link" && "krida-glass-ghost underline underline-offset-4",
        iconOnly && "shrink-0",
        className,
      )}
      {...props}
    >
      {iconOnly ? undefined : children}
    </GlisseButton>
  );
}

export { Button };
