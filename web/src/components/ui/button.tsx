import type * as React from "react";

import { cn } from "../../lib/cn";
import { GlassLayer, GlassSwap } from "../liquid-glass/glass-layer";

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

const FALLBACK_SURFACE =
  "border border-border bg-surface/75 backdrop-blur-md shadow-[inset_0_1px_0_rgba(255,255,255,0.14),0_10px_24px_-16px_rgba(0,0,0,0.55)] hover:border-accent/60 hover:bg-surface-2/90";

const VARIANTS: Record<ButtonVariant, string> = {
  primary:
    "border-transparent bg-accent text-accent-text shadow-[inset_0_1px_0_rgba(255,255,255,0.35),0_12px_26px_-14px_color-mix(in_srgb,var(--krida-accent)_75%,transparent)] hover:bg-accent-strong active:bg-accent",
  default:
    "border-transparent bg-accent text-accent-text shadow-[inset_0_1px_0_rgba(255,255,255,0.35),0_12px_26px_-14px_color-mix(in_srgb,var(--krida-accent)_75%,transparent)] hover:bg-accent-strong active:bg-accent",
  secondary: `text-text ${FALLBACK_SURFACE}`,
  outline: `text-text ${FALLBACK_SURFACE}`,
  ghost:
    "border border-border/70 bg-surface/50 text-muted backdrop-blur-md hover:border-border-strong hover:bg-surface-2/80 hover:text-text",
  link: "border-transparent bg-transparent px-0 text-accent underline decoration-1 underline-offset-4 hover:text-accent-strong",
  danger:
    "border-transparent bg-critical text-bg shadow-[inset_0_1px_0_rgba(255,255,255,0.28)] hover:brightness-110",
  destructive:
    "border-transparent bg-critical text-bg shadow-[inset_0_1px_0_rgba(255,255,255,0.28)] hover:brightness-110",
};

const SIZES: Record<ButtonSize, string> = {
  sm: "h-8 gap-1.5 px-4 text-[13px] [&_svg]:size-3.5",
  md: "h-10 gap-2 px-5 text-sm [&_svg]:size-4",
  default: "h-10 gap-2 px-5 text-sm [&_svg]:size-4",
  lg: "h-12 gap-2.5 px-6 text-[15px] [&_svg]:size-[18px]",
  icon: "size-10 p-0 [&_svg]:size-4",
  "icon-sm": "size-8 p-0 [&_svg]:size-3.5",
  "icon-xs": "size-7 p-0 [&_svg]:size-3.5",
  "icon-lg": "size-11 p-0 [&_svg]:size-5",
};

const MATERIAL: Record<ButtonVariant, "clear" | "tinted"> = {
  primary: "tinted",
  default: "tinted",
  secondary: "clear",
  outline: "clear",
  ghost: "clear",
  link: "clear",
  danger: "tinted",
  destructive: "tinted",
};

/**
 * KRIDA's button, rendered as a Liquid Glass pill.
 *
 * Every action in the console — primary, secondary, ghost, danger, icon and
 * dialog footer buttons — shares the same liquid-glass material. The fallback
 * CSS keeps a frosted pill look before WebGL draws (and without WebGL2); once
 * the layer is ready, the kit's engine takes over the refraction, hover swell,
 * press light and hold-and-pull motion. Labels that change (Save → Saving…)
 * morph letter by letter through `GlassSwap`.
 */
export interface ButtonProps extends Omit<React.ComponentProps<"button">, "children"> {
  variant?: ButtonVariant;
  size?: ButtonSize;
  loading?: boolean;
  children?: React.ReactNode;
}

function Button({
  className,
  variant = "primary",
  size = "md",
  loading = false,
  disabled,
  children,
  type = "button",
  ...props
}: ButtonProps) {
  const isLink = variant === "link";
  return (
    <button
      type={type}
      disabled={disabled === true || loading}
      aria-busy={loading || undefined}
      data-glass-host={isLink ? undefined : ""}
      className={cn(
        "inline-flex shrink-0 select-none items-center justify-center whitespace-nowrap rounded-full border font-semibold leading-none outline-none transition-[background-color,border-color,color,transform,opacity,box-shadow] duration-150 active:translate-y-px disabled:pointer-events-none disabled:opacity-45 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 focus-visible:ring-offset-bg",
        VARIANTS[variant],
        SIZES[size],
        className,
      )}
      {...props}
    >
      {!isLink && (
        <GlassLayer
          material={MATERIAL[variant]}
          tint={variant === "ghost" ? 0.25 : undefined}
          pull={size !== "icon-xs"}
        />
      )}
      {loading && (
        <span
          aria-hidden="true"
          className="size-3.5 shrink-0 animate-[spin_700ms_linear_infinite] rounded-full border-2 border-current border-r-transparent"
        />
      )}
      {isLink ? children : <GlassSwap>{children}</GlassSwap>}
    </button>
  );
}

export { Button };
