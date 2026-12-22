import * as DialogPrimitive from "@radix-ui/react-dialog";
import { X } from "lucide-react";
import { useInsertionEffect, useRef, type ReactNode } from "react";

import { cn } from "../../lib/cn";

/**
 * A modal dialog.
 *
 * Radix owns focus trapping, `Escape`, scroll locking and `aria-modal`. The
 * overlay is dark and lightly blurred so the alert list behind a confirmation
 * remains legible without competing with the decision in front of it.
 *
 * A dialog opened from controlled state without a Radix trigger has no trigger
 * for Radix to return focus to, so the opener is captured on mount and
 * focused again on close instead of dropping focus onto `<body>`.
 */
export function Dialog({
  open,
  onOpenChange,
  trigger,
  title,
  description,
  children,
  footer,
  size = "md",
}: {
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  trigger?: ReactNode;
  title: string;
  description?: string;
  children: ReactNode;
  footer?: ReactNode;
  size?: "md" | "lg";
}) {
  const openerRef = useRef<HTMLElement | null>(null);
  const restoresFocus = trigger === undefined;

  // Capture the element that opened a controlled dialog before React applies
  // an `autoFocus` inside the dialog. Insertion effects run in the mutation
  // phase, ahead of layout effects and focus moves; Radix only knows about a
  // trigger when `Dialog.Trigger` is rendered.
  useInsertionEffect(() => {
    if (restoresFocus && open === true) {
      openerRef.current =
        document.activeElement instanceof HTMLElement ? document.activeElement : null;
    }
  }, [restoresFocus, open]);

  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      {trigger !== undefined && (
        <DialogPrimitive.Trigger asChild>{trigger}</DialogPrimitive.Trigger>
      )}
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className="dialog-overlay fixed inset-0 z-40 bg-black/55" />
        <DialogPrimitive.Content
          onCloseAutoFocus={(event) => {
            if (!restoresFocus) return;
            const opener = openerRef.current;
            openerRef.current = null;
            if (opener === null || !opener.isConnected) return;
            event.preventDefault();
            opener.focus();
          }}
          className={cn(
            "dialog-content fixed left-1/2 top-1/2 z-50 max-h-[85vh] w-[calc(100vw-2rem)] -translate-x-1/2 -translate-y-1/2",
            "overflow-y-auto rounded-[14px] border border-border bg-surface p-6 shadow-[0_24px_60px_-18px_rgba(0,0,0,0.45)]",
            "focus:outline-none",
            size === "lg" ? "max-w-2xl" : "max-w-md",
          )}
        >
          <div className="mb-4 flex items-start justify-between gap-4">
            <div>
              <DialogPrimitive.Title className="text-base font-semibold tracking-[-0.015em] text-text">
                {title}
              </DialogPrimitive.Title>
              {description !== undefined && (
                <DialogPrimitive.Description className="mt-1 text-[13px] leading-relaxed text-muted">
                  {description}
                </DialogPrimitive.Description>
              )}
            </div>
            <DialogPrimitive.Close
              className="rounded-md p-1 text-muted transition-colors hover:bg-surface-2 hover:text-text focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
              aria-label="Close"
            >
              <X className="size-4" aria-hidden="true" />
            </DialogPrimitive.Close>
          </div>
          {children}
          {footer !== undefined && (
            <div className="mt-6 flex justify-end gap-2 border-t border-border pt-4">{footer}</div>
          )}
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
