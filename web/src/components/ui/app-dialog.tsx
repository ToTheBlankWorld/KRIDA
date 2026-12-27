import { X } from "lucide-react";
import {
  useCallback,
  useEffect,
  useId,
  useInsertionEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { Dialog as DialogPrimitive } from "radix-ui";

import { cn } from "../../lib/cn";
import { Button } from "./button";

/**
 * KRIDA's controlled dialog, built on Radix Dialog.
 *
 * Radix supplies the focus trap, inert background and Escape handling. On top
 * of that this wrapper captures the opener before opening and restores focus to
 * it after close, so a dialog mounted from state (with no Radix Trigger) never
 * drops focus onto `<body>`.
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
  const controlled = open !== undefined;
  const [uncontrolled, setUncontrolled] = useState(false);
  const isOpen = controlled ? open : uncontrolled;
  const openerRef = useRef<HTMLElement | null>(null);
  const wasOpen = useRef(false);
  const descriptionId = useId();

  useInsertionEffect(() => {
    if (isOpen && !wasOpen.current) {
      openerRef.current =
        document.activeElement instanceof HTMLElement ? document.activeElement : null;
    }
    wasOpen.current = isOpen;
  }, [isOpen]);

  const restoreFocus = useCallback(() => {
    const opener = openerRef.current;
    openerRef.current = null;
    if (opener !== null && opener.isConnected) opener.focus();
  }, []);

  useEffect(() => () => restoreFocus(), [restoreFocus]);

  const handleOpenChange = useCallback(
    (next: boolean) => {
      if (!controlled) setUncontrolled(next);
      onOpenChange?.(next);
      if (!next) window.setTimeout(restoreFocus, 0);
    },
    [controlled, onOpenChange, restoreFocus],
  );

  return (
    <DialogPrimitive.Root open={isOpen} onOpenChange={handleOpenChange}>
      {trigger !== undefined && (
        <DialogPrimitive.Trigger asChild>{trigger}</DialogPrimitive.Trigger>
      )}
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className="dialog-overlay fixed inset-0 z-[70]" />
        <DialogPrimitive.Content
          aria-describedby={description === undefined ? undefined : descriptionId}
          className={cn(
            "dialog-panel dialog-content fixed left-1/2 top-1/2 z-[80] flex max-h-[88vh] w-[calc(100vw-2rem)] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden text-sm text-text outline-none focus:outline-none",
            size === "lg" ? "max-w-[44rem]" : "max-w-[30rem]",
          )}
        >
          <div className="krida-dialog-head">
            <span className="mt-0.5 h-8 w-1.5 shrink-0 bg-highlight" aria-hidden="true" />
            <div className="min-w-0 flex-1">
              <DialogPrimitive.Title className="type-title text-[27px] leading-none text-text">
                {title}
              </DialogPrimitive.Title>
              {description !== undefined && (
                <DialogPrimitive.Description
                  id={descriptionId}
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
          <div className="krida-dialog-body min-h-0 flex-1 overflow-y-auto">{children}</div>
          {footer !== undefined && <div className="krida-dialog-foot">{footer}</div>}
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
