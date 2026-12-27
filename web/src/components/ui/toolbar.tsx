import type { ReactNode } from "react";
import { useId } from "react";
import { Search, X } from "lucide-react";

import { cn } from "../../lib/cn";
import { GlassSelect } from "../liquid-glass/glass-select";
import { Input } from "./input";

/**
 * The row of controls above a list. `role="search"` gives the group a landmark.
 */
export function FilterBar({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div
      role="search"
      aria-label={label}
      className="krida-filter-bar mb-4 flex flex-wrap items-center gap-2 px-2.5 py-2.5"
    >
      {children}
    </div>
  );
}

/** A search box for a list: magnifier, live filtering and a clear control. */
export function SearchInput({
  value,
  onChange,
  label,
  placeholder,
  className,
}: {
  value: string;
  onChange: (value: string) => void;
  label: string;
  placeholder?: string;
  className?: string;
}) {
  return (
    <div className={cn("relative w-full sm:w-60", className)}>
      <Input
        type="search"
        aria-label={label}
        size="sm"
        value={value}
        placeholder={placeholder ?? label}
        onChange={(event) => onChange(event.target.value)}
        icon={<Search aria-hidden="true" />}
        className={cn(value !== "" && "pr-9")}
      />
      {value !== "" && (
        <button
          type="button"
          aria-label="Clear search"
          onClick={() => onChange("")}
          className="absolute right-1.5 top-1/2 grid size-7 -translate-y-1/2 place-items-center rounded-full text-muted transition-colors hover:bg-surface-2 hover:text-text focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
        >
          <X className="size-3.5" aria-hidden="true" />
        </button>
      )}
    </div>
  );
}

/** A calendar-day filter using the platform date picker. */
export function DateInput({
  value,
  onChange,
  label,
  className,
}: {
  value: string;
  onChange: (value: string) => void;
  label: string;
  className?: string;
}) {
  const id = useId();
  return (
    <div className={cn("flex items-center gap-2", className)}>
      <label htmlFor={id} className="text-xs font-medium text-muted">
        {label}
      </label>
      <div className="w-36 shrink-0">
        <Input
          id={id}
          type="date"
          size="md"
          value={value}
          onChange={(event) => onChange(event.target.value)}
          className="w-full"
        />
      </div>
    </div>
  );
}

export interface SelectOption<T extends string> {
  value: T;
  label: string;
}

/** UI SDK's Select treats an empty string as "nothing chosen"; the filters use
 * `""` as a real "any" option, so it travels through this private sentinel. */
const ANY_VALUE = "__krida_any__";

/**
 * A compact Liquid Glass select used by every list filter and form dialog.
 *
 * The trigger keeps the same pill language as the Audit date filters, and the
 * list opens as one body of glass with its trigger (GlassSelect: stretch on a
 * neck, glass rendering the options in sequence). It replaces the old native
 * `<select>` everywhere so no platform menu breaks the dark/light material.
 */
export function Select<T extends string>({
  value,
  onChange,
  options,
  label,
  id,
  describedBy,
  size = "sm",
  className,
  disabled,
}: {
  value: T;
  onChange: (value: T) => void;
  options: ReadonlyArray<SelectOption<T>>;
  label: string;
  id?: string;
  describedBy?: string;
  size?: "sm" | "md";
  className?: string;
  disabled?: boolean;
}) {
  const encoded = options.map((option) => ({
    value: option.value === "" ? ANY_VALUE : option.value,
    label: option.label,
  }));
  const selected = value === "" ? ANY_VALUE : value;
  return (
    <GlassSelect
      label={label}
      hideLabel
      options={encoded}
      value={selected}
      disabled={disabled}
      id={id}
      describedBy={describedBy}
      size={size}
      className={cn(size === "sm" ? "w-auto" : "w-full", className)}
      onValueChange={(next) => {
        onChange((next === null || next === ANY_VALUE ? "" : next) as T);
      }}
    />
  );
}
