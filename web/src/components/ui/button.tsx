import type * as React from "react";
import { cva, type VariantProps } from "class-variance-authority";
import { cn } from "cn";
import { Slot } from "radix-ui";

/**
 * shadcn/ui Button, themed with KRIDA's design tokens.
 *
 * The variant names match the console's vocabulary (primary, secondary,
 * ghost, danger) while keeping shadcn's `asChild`, `data-slot` and CVA
 * composition.
 */
const buttonVariants = cva(
  "group/button inline-flex shrink-0 select-none items-center justify-center whitespace-nowrap border border-transparent font-medium tracking-[-0.005em] outline-none transition-[background-color,border-color,color,box-shadow,transform] duration-150 focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 focus-visible:ring-offset-bg active:scale-[0.97] disabled:pointer-events-none disabled:opacity-45 [&_svg]:pointer-events-none [&_svg]:shrink-0",
  {
    variants: {
      variant: {
        primary:
          "bg-accent font-semibold text-accent-text shadow-[inset_0_1px_0_rgba(255,255,255,0.22),0_1px_2px_rgba(0,0,0,0.22)] hover:bg-accent-strong",
        secondary:
          "border-border bg-surface text-text hover:border-border-strong hover:bg-surface-2/70",
        ghost: "bg-transparent text-muted hover:bg-surface-2/70 hover:text-text",
        danger:
          "border-critical/30 bg-critical-soft text-critical hover:border-critical/60 hover:bg-critical/15",
        default:
          "bg-accent font-semibold text-accent-text shadow-[inset_0_1px_0_rgba(255,255,255,0.22),0_1px_2px_rgba(0,0,0,0.22)] hover:bg-accent-strong",
        outline:
          "border-border bg-surface text-text hover:border-border-strong hover:bg-surface-2/70",
        destructive:
          "border-critical/30 bg-critical-soft text-critical hover:border-critical/60 hover:bg-critical/15",
        link: "text-accent underline-offset-4 hover:text-accent-strong hover:underline",
      },
      size: {
        sm: "h-8 gap-1.5 rounded-lg px-3 text-xs",
        md: "h-10 gap-2 rounded-[10px] px-4 text-[13px]",
        default: "h-10 gap-2 rounded-[10px] px-4 text-[13px]",
        lg: "h-11 gap-2 rounded-[10px] px-5 text-sm",
        icon: "size-10",
        "icon-sm": "size-8 rounded-lg",
        "icon-xs": "size-7 rounded-lg",
        "icon-lg": "size-11",
      },
    },
    defaultVariants: {
      variant: "primary",
      size: "md",
    },
  },
);

function Button({
  className,
  variant,
  size,
  asChild = false,
  ...props
}: React.ComponentProps<"button"> &
  VariantProps<typeof buttonVariants> & {
    asChild?: boolean;
  }) {
  const Comp = asChild ? Slot.Root : "button";

  return (
    <Comp
      data-slot="button"
      data-variant={variant ?? "primary"}
      data-size={size ?? "md"}
      className={cn(buttonVariants({ variant, size, className }))}
      {...props}
    />
  );
}

export { Button, buttonVariants };
