import type * as React from "react";
import type { ReactNode } from "react";
import { Input as GlisseInput } from "glisse";

import { cn } from "cn";

/**
 * KRIDA's text field, drawn by Glisse's Liquid Glass Input.
 *
 * Call sites keep the familiar `onChange(event)` shape while Glisse speaks
 * `onValueChange(value)`; the adapter hands back a value-only change object so
 * existing `event.target.value` handlers continue to work unchanged. File
 * inputs stay native (Glisse has no file control) and use the matching glass
 * surface class from index.css.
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
  size,
  icon,
  trailing,
  clearable,
  onChange,
  onValueChange,
  ...props
}: InputProps) {
  if (type === "file") {
    return (
      <input
        type="file"
        aria-invalid={invalid || undefined}
        className={cn("glass-file-input", className)}
        onChange={(event) => onChange?.({ target: { value: event.target.value } })}
        {...props}
      />
    );
  }

  const value = props.value === undefined ? undefined : String(props.value);
  const defaultValue =
    props.defaultValue === undefined ? undefined : String(props.defaultValue);
  const { value: _value, defaultValue: _defaultValue, ...rest } = props;
  void _value;
  void _defaultValue;

  return (
    <GlisseInput
      {...rest}
      value={value}
      defaultValue={defaultValue}
      type={type}
      size={size}
      icon={icon}
      trailing={trailing}
      clearable={clearable}
      aria-invalid={invalid || undefined}
      className={cn("w-full", className)}
      onValueChange={(next: string) => {
        onChange?.({ target: { value: next } });
        onValueChange?.(next);
      }}
    />
  );
}

export { Input };
