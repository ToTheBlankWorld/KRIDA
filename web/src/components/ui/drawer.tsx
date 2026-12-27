import { X } from "lucide-react";
import type { ReactNode } from "react";
import { Dialog as DialogPrimitive } from "radix-ui";

import { cn } from "../../lib/cn";
import { Button } from "./button";

/**
 * A right-hand sheet used for inspection and navigation. Radix Dialog keeps
 * focus inside, closes on Escape and restores focus to the opener on close.
 */
export function Drawer({
  open,
  onOpenChange,
  title,
  description,
  children,
  className,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description?: string;
  children: ReactNode;
  className?: string;
}) {
  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className="dialog-overlay fixed inset-0 z-[70]" />
        <DialogPrimitive.Content
          aria-describedby={description === undefined ? undefined : "drawer-description"}
          className={cn(
            "drawer-panel-right fixed inset-y-0 right-0 z-[80] flex w-[min(100vw-1.5rem,34rem)] flex-col overflow-hidden outline-none",
            className,
          )}
        >
          <div className="flex items-start gap-3 border-b border-border px-5 py-4">
            <span className="mt-0.5 h-8 w-1.5 shrink-0 bg-highlight" aria-hidden="true" />
            <div className="min-w-0 flex-1">
              <DialogPrimitive.Title className="type-title text-[27px] leading-none text-text">
                {title}
              </DialogPrimitive.Title>
              {description !== undefined && (
                <DialogPrimitive.Description
                  id="drawer-description"
                  className="mt-2 text-xs leading-relaxed text-muted"
                >
                  {description}
                </DialogPrimitive.Description>
              )}
            </div>
            <DialogPrimitive.Close asChild>
              <Button variant="ghost" size="icon-sm" aria-label="Close" className="-mr-1 -mt-1">
                <X className="size-4" aria-hidden="true" />
              </Button>
            </DialogPrimitive.Close>
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-5 py-4">
            {children}
          </div>
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
