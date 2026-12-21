import * as MenuPrimitive from "@radix-ui/react-dropdown-menu";
import type { ReactNode } from "react";
import { cn } from "../../lib/cn";

/**
 * A dropdown menu.
 *
 * `aria-haspopup` and arrow-key navigation come from Radix; the item classes
 * keep a visible focus state so a keyboard user can see which entry is about to
 * be activated.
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
  align?: "start" | "end";
}) {
  return (
    <MenuPrimitive.Root>
      <MenuPrimitive.Trigger asChild aria-label={label}>
        {trigger}
      </MenuPrimitive.Trigger>
      <MenuPrimitive.Portal>
        <MenuPrimitive.Content
          align={align}
          sideOffset={8}
          className="z-50 min-w-52 rounded-2xl border border-border-strong/50 bg-surface/95 p-1.5 shadow-[0_24px_60px_-20px_rgba(0,0,0,0.8)] backdrop-blur-xl"
        >
          {children}
        </MenuPrimitive.Content>
      </MenuPrimitive.Portal>
    </MenuPrimitive.Root>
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
    <MenuPrimitive.Item
      onSelect={onSelect}
      className={cn(
        "flex cursor-pointer select-none items-center gap-2 rounded-lg px-2.5 py-2 text-xs font-medium outline-none",
        "data-[highlighted]:bg-surface-2",
        danger ? "text-critical data-[highlighted]:bg-critical-soft" : "text-text",
      )}
    >
      {children}
    </MenuPrimitive.Item>
  );
}

export function MenuSeparator() {
  return <MenuPrimitive.Separator className="my-1.5 h-px bg-border" />;
}

export function MenuLabel({ children }: { children: ReactNode }) {
  return (
    <MenuPrimitive.Label className="px-2.5 py-1 text-[10px] font-bold uppercase tracking-[0.12em] text-muted">
      {children}
    </MenuPrimitive.Label>
  );
}
