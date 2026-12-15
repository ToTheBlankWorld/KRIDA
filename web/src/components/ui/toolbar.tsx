import { Search } from "lucide-react";
import type { ReactNode } from "react";
import { useId } from "react";

import { cn } from "../../lib/cn";
import { Input } from "./input";

/**
 * The row of controls above a list.
 *
 * `role="search"` gives the group a landmark, so a screen-reader user can jump
 * straight to the filters instead of tabbing through the navigation to reach
 * them. The controls keep their own visible focus rings.
 */
export function FilterBar({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div
      role="search"
      aria-label={label}
      className="mb-4 flex flex-wrap items-center gap-2 rounded-xl border border-border bg-surface/80 px-3 py-2.5 shadow-[inset_0_1px_0_0_color-mix(in_srgb,white_3%,transparent)]"
    >
      {children}
    </div>
  );
}

/**
 * A search box for a list.
 *
 * Typing filters as you go; there is no submit button because the result set is
 * the feedback. `type="search"` gives the browser's own clear affordance and
 * tells mobile keyboards this is a search field.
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
  const id = useId();
  return (
    <div className={cn("relative w-56", className)}>
      <label htmlFor={id} className="sr-only">
        {label}
      </label>
      <Search
        className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted"
        aria-hidden="true"
      />
      <Input
        id={id}
        type="search"
        value={value}
        placeholder={placeholder ?? label}
        onChange={(event) => onChange(event.target.value)}
        className="h-8 w-full pl-8 text-xs"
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
 *
 * The label is visible here rather than hidden: a bare date box gives no clue
 * which bound of the range it is.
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
    <div className={cn("flex items-center gap-1.5", className)}>
      <label htmlFor={id} className="text-[10px] font-bold uppercase tracking-[0.1em] text-muted">
        {label}
      </label>
      <Input
        id={id}
        type="date"
        value={value}
        onChange={(event) => onChange(event.target.value)}
        className="h-8 w-36 text-xs"
      />
    </div>
  );
}

export interface SelectOption<T extends string> {
  value: T;
  label: string;
}

/**
 * A compact select for a filter.
 *
 * A native `select` rather than a custom popover: it is keyboard-operable,
 * announced correctly, and works with the operating system's own picker on a
 * touch screen without any of that being reimplemented here. The label is
 * visually hidden but present, so the control is never an unlabelled combo box.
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
      <select
        id={controlId}
        aria-describedby={describedBy}
        value={value}
        onChange={(event) => onChange(event.target.value as T)}
        className={cn(
          "rounded-lg border border-border bg-surface pl-2.5 text-text",
          "outline-none transition-colors hover:border-border-strong",
          "focus-visible:border-accent focus-visible:ring-2 focus-visible:ring-focus/35",
          size === "sm" ? "h-8 pr-7 text-xs" : "h-10 pr-8 text-sm",
          className,
        )}
      >
        {options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </select>
    </>
  );
}
