import { Children, isValidElement, type ComponentProps, type ReactNode } from "react";

import { cn } from "../../lib/cn";
import { GlassButton } from "../liquid-glass/glass-button";

type GlassLinkVariant = "primary" | "secondary" | "ghost" | "danger" | "destructive" | "link";
type GlassLinkSize = "sm" | "md" | "default" | "lg";

function glassSize(size: GlassLinkSize): "sm" | "md" | "lg" {
  if (size === "sm") return "sm";
  if (size === "md" || size === "default") return "md";
  return "lg";
}

/**
 * A router link or download anchor drawn by Liquid Glass UI's `GlassButton`.
 *
 * Kept out of the universal `Button` on purpose: this component pulls in the
 * WebGL glass engine, so only the lazy-loaded routes that render a link button
 * pay for it. The child stays a real `<a>` (or router `<Link>`) — navigation,
 * downloads and middle-click keep working — while the glass sits on it.
 */
export function GlassLinkButton({
  className,
  variant = "primary",
  size = "md",
  children,
  ...props
}: Omit<ComponentProps<"button">, "children" | "className"> & {
  variant?: GlassLinkVariant;
  size?: GlassLinkSize;
  children: ReactNode;
  className?: string;
}) {
  if (!isValidElement<{ className?: string }>(children)) return null;
  const child = Children.only(children);
  const primary = variant === "primary";
  const destructive = variant === "danger" || variant === "destructive";
  return (
    <GlassButton
      asChild
      size={glassSize(size)}
      material={primary || destructive ? "tinted" : "clear"}
      className={cn(
        "krida-glass-link",
        primary && "bg-accent font-semibold text-accent-text hover:bg-accent-strong",
        destructive && "bg-critical text-white hover:brightness-110",
        !primary && !destructive &&
          "border border-border/70 bg-surface/60 text-text hover:bg-surface-2/70",
        variant === "ghost" && "krida-glass-ghost font-medium",
        variant === "link" && "krida-glass-ghost underline underline-offset-4",
        className,
      )}
      {...(props as Record<string, unknown>)}
    >
      {child}
    </GlassButton>
  );
}
