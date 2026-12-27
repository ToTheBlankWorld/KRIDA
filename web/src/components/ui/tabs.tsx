import type { ReactNode } from "react";

import { GlassTabs, type GlassTabOption } from "../liquid-glass/glass-tabs";

export interface TabOption<T extends string> {
  value: T;
  label: string;
  icon?: ReactNode;
}

/**
 * KRIDA's segmented tab control, rendered as Liquid Glass `GlassTabs`.
 *
 * The chosen segment lifts into a liquid-glass lens that slides and swells
 * between options (the same travelling lens as the tab bar). Orientation,
 * keyboard handling, roving focus and the hidden form input come from UI SDK's
 * SegmentedControl; options carry the same value/label contract as before.
 */
export function Tabs<T extends string>({
  label,
  value,
  onChange,
  options,
  className,
}: {
  label: string;
  value: T;
  onChange: (value: T) => void;
  options: ReadonlyArray<TabOption<T>>;
  className?: string;
}) {
  const items: ReadonlyArray<GlassTabOption<T>> = options.map((option) => ({
    value: option.value,
    label: option.label,
    icon: option.icon,
  }));
  return (
    <GlassTabs
      aria-label={label}
      value={value}
      onValueChange={onChange}
      options={items}
      size="md"
      className={className}
    />
  );
}
