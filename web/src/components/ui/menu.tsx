import type { ReactNode } from "react";

import {
  GlassDropdownMenu,
  GlassDropdownMenuContent,
  GlassDropdownMenuItem,
  GlassDropdownMenuSeparator,
  GlassDropdownMenuTrigger,
} from "../liquid-glass/glass-dropdown-menu";

/**
 * Compatibility wrapper over Liquid Glass UI's `GlassDropdownMenu`.
 *
 * The old Radix dropdown is retired: menus now swell out of their trigger as
 * one body of liquid glass. Screens with a dedicated pill trigger use the
 * Glass* primitives directly; this wrapper exists for callers that pass their
 * own trigger element.
 */
export function Menu({
  trigger,
  label,
  children,
  align = "end",
}: {
  trigger: ReactNode;
  /** Overrides the trigger's accessible name; omit when the trigger has visible text. */
  label?: string;
  children: ReactNode;
  align?: "start" | "center" | "end";
}) {
  return (
    <GlassDropdownMenu>
      <GlassDropdownMenuTrigger asChild aria-label={label}>
        {trigger}
      </GlassDropdownMenuTrigger>
      <GlassDropdownMenuContent align={align}>{children}</GlassDropdownMenuContent>
    </GlassDropdownMenu>
  );
}

export function MenuItem({
  children,
  onSelect,
  danger = false,
}: {
  children: ReactNode;
  onSelect: () => void;
  danger?: boolean;
}) {
  return (
    <GlassDropdownMenuItem destructive={danger} onSelect={onSelect}>
      {children}
    </GlassDropdownMenuItem>
  );
}

export function MenuSeparator() {
  return <GlassDropdownMenuSeparator />;
}

export function MenuLabel({ children }: { children: ReactNode }) {
  return (
    <div
      data-glass-item=""
      className="truncate px-3.5 pb-1 pt-2 font-mono text-[10px] font-semibold uppercase tracking-[0.1em] opacity-60"
    >
      {children}
    </div>
  );
}
