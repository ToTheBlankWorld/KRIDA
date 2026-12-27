import {
  Children,
  cloneElement,
  isValidElement,
  type ReactElement,
  type ReactNode,
} from "react";

import { cn } from "../../lib/cn";
import { GlassLayer } from "../liquid-glass/glass-layer";

type LinkButtonVariant = "primary" | "secondary" | "ghost" | "danger" | "destructive" | "link";
type LinkButtonSize = "sm" | "md" | "default" | "lg";

const FALLBACK_SURFACE =
  "border border-border bg-surface/75 backdrop-blur-md shadow-[inset_0_1px_0_rgba(255,255,255,0.14),0_10px_24px_-16px_rgba(0,0,0,0.55)] hover:border-accent/60 hover:bg-surface-2/90";

const VARIANTS: Record<LinkButtonVariant, string> = {
  primary:
    "border-transparent bg-accent text-accent-text shadow-[inset_0_1px_0_rgba(255,255,255,0.35),0_12px_26px_-14px_color-mix(in_srgb,var(--krida-accent)_75%,transparent)] hover:bg-accent-strong",
  secondary: `text-text ${FALLBACK_SURFACE}`,
  ghost:
    "border border-border/70 bg-surface/50 text-muted backdrop-blur-md hover:border-border-strong hover:bg-surface-2/80 hover:text-text",
  link: "border-transparent bg-transparent px-0 text-accent underline underline-offset-4 hover:text-accent-strong",
  danger:
    "border-transparent bg-critical text-bg shadow-[inset_0_1px_0_rgba(255,255,255,0.28)] hover:brightness-110",
  destructive:
    "border-transparent bg-critical text-bg shadow-[inset_0_1px_0_rgba(255,255,255,0.28)] hover:brightness-110",
};

const SIZES: Record<LinkButtonSize, string> = {
  sm: "h-8 gap-1.5 px-4 text-[13px] [&_svg]:size-3.5",
  md: "h-10 gap-2 px-5 text-sm [&_svg]:size-4",
  default: "h-10 gap-2 px-5 text-sm [&_svg]:size-4",
  lg: "h-12 gap-2.5 px-6 text-[15px] [&_svg]:size-[18px]",
};

const MATERIAL: Record<LinkButtonVariant, "clear" | "tinted"> = {
  primary: "tinted",
  secondary: "clear",
  ghost: "clear",
  link: "clear",
  danger: "tinted",
  destructive: "tinted",
};

/**
 * Applies KRIDA's Liquid Glass pill treatment to a real anchor or router Link
 * so navigation, downloads and middle-click keep working. The glass layer is
 * injected as the link's first child and inherits the anchor's radius.
 */
export function LinkButton({
  className,
  variant = "primary",
  size = "md",
  children,
}: {
  variant?: LinkButtonVariant;
  size?: LinkButtonSize;
  children: ReactNode;
  className?: string;
}) {
  if (!isValidElement<{ className?: string; children?: ReactNode }>(children)) return null;
  const child = Children.only(children) as ReactElement<{
    className?: string;
    children?: ReactNode;
  }>;
  const isLink = variant === "link";
  return cloneElement(
    child,
    {
      "data-glass-host": isLink ? undefined : "",
      className: cn(
        "inline-flex shrink-0 select-none items-center justify-center whitespace-nowrap rounded-full border font-semibold leading-none transition-[background-color,border-color,color,transform,opacity,box-shadow] duration-150 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 focus-visible:ring-offset-bg",
        VARIANTS[variant],
        SIZES[size],
        child.props.className,
        className,
      ),
    } as Record<string, unknown>,
    <>
      {!isLink && (
        <GlassLayer
          material={MATERIAL[variant]}
          tint={variant === "ghost" ? 0.25 : undefined}
        />
      )}
      {child.props.children}
    </>,
  );
}
