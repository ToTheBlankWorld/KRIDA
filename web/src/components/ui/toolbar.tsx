import type { ReactNode } from "react";
import { useId } from "react";
import { SearchField, Select as GlisseSelect } from "glisse";

import { cn } from "../../lib/cn";
import { Input } from "./input";

/**
 * The row of controls above a list, now a pane of glass over the ambient
 * backdrop.
 *
 * `role="search"` gives the group a landmark, so a screen-reader user can jump
 * straight to the filters instead of tabbing through the navigation to reach
 * them.
 */
export function FilterBar({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div
      role="search"
      aria-label={label}
      className="glass-filter-bar mb-4 flex flex-wrap items-center gap-2 rounded-2xl border border-border/60 bg-surface/50 px-3 py-2.5 backdrop-blur-xl"
    >
      {children}
    </div>
  );
}

/**
 * A search box for a list, drawn by Glisse's SearchField.
 *
 * Typing filters as you go; there is no submit button because the result set is
 * the feedback. Glisse supplies the magnifier icon and the clear button once
 * the field has text.
 */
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
    <div className={cn("w-56", className)}>
      <SearchField
        aria-label={label}
        size="sm"
        value={value}
        placeholder={placeholder ?? label}
        onValueChange={onChange}
        className="w-full"
      />
    </div>
  );
}

/**
 * A calendar-day filter.
 *
 * `type="date"` delegates picking to the platform, which is the only way to get
 * one control that works with a keyboard, a screen reader and a phone's own date
 * picker without reimplementing any of it. The value stays a `YYYY-MM-DD`
 * string; turning it into the instants the server compares against is the
 * caller's job (`lib/dateRange`), because only the caller knows which end of the
 * day it means.
 */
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

/**
 * A compact select, drawn by Glisse's Liquid Glass Select.
 *
 * Glisse renders a native `<select>` inside a glass pop-up button, so it stays
 * keyboard-operable, is announced correctly, and works with the operating
 * system's own picker on a touch screen. The label is visually hidden unless a
 * `Field` label already names the control.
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
  /** Supplied by `Field` so the visible label is associated with the control. */
  id?: string;
  describedBy?: string;
  size?: "sm" | "md";
  className?: string;
  disabled?: boolean;
}) {
  const generated = useId();
  const controlId = id ?? generated;
  return (
    <>
      {/* A field label already names the control; a second label would make the
          select ambiguous to a screen reader. */}
      {id === undefined && (
        <label htmlFor={controlId} className="sr-only">
          {label}
        </label>
      )}
      <GlisseSelect
        id={controlId}
        aria-describedby={describedBy}
        value={value}
        disabled={disabled}
        size={size === "sm" ? "sm" : "lg"}
        onValueChange={(next: string) => onChange(next as T)}
        items={options.map((option) => ({ value: option.value, label: option.label }))}
        className={cn("max-w-full", className, disabled && "opacity-55")}
      />
    </>
  );
}
