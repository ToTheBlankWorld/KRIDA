import type * as React from "react";
import type { ReactNode } from "react";

import { cn } from "cn";

/**
 * KRIDA's text field: a ruled, squared native input.
 * Keeps the call-site `onChange({ target: { value } })` shape used across the app.
 */
export interface InputProps
  extends Omit<React.ComponentProps<"input">, "onChange" | "size"> {
  invalid?: boolean;
  size?: "sm" | "md" | "lg";
  icon?: ReactNode;
  trailing?: ReactNode;
  clearable?: boolean;
  onChange?: (event: { target: { value: string } }) => void;
  onValueChange?: (value: string) => void;
}

function Input({
  className,
  type,
  invalid = false,
  size = "md",
  icon,
  trailing,
  clearable: _clearable,
  onChange,
  onValueChange,
  ...props
}: InputProps) {
  void _clearable;
  const height = size === "sm" ? "h-8 text-xs" : size === "lg" ? "h-11 text-sm" : "h-10 text-sm";
  const input = (
    <input
      type={type}
      aria-invalid={invalid || undefined}
      onChange={(event) => {
        onChange?.({ target: { value: event.target.value } });
        onValueChange?.(event.target.value);
      }}
      className={cn(
        "field-shell w-full min-w-0 rounded-full border border-border bg-surface/75 px-4 shadow-[inset_0_1px_0_rgba(255,255,255,0.12)] outline-none backdrop-blur-md transition-[border-color,box-shadow,background-color] duration-150 hover:border-border-strong focus-visible:border-accent focus-visible:ring-2 focus-visible:ring-focus/30 disabled:cursor-not-allowed disabled:opacity-50 aria-[invalid=true]:border-critical",
        height,
        icon !== undefined && "pl-10",
        trailing !== undefined && "pr-11",
        className,
      )}
      {...props}
    />
  );

  if (icon === undefined && trailing === undefined) return input;

  return (
    <div className="relative w-full min-w-0">
      {icon !== undefined && (
        <span
          className="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 text-muted [&>svg]:size-4"
          aria-hidden="true"
        >
          {icon}
        </span>
      )}
      {input}
      {trailing !== undefined && (
        <span className="absolute right-1.5 top-1/2 flex -translate-y-1/2 items-center">{trailing}</span>
      )}
    </div>
  );
}

export { Input };
