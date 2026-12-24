import { useInsertionEffect, useRef, type ReactNode } from "react";

import {
  Dialog as ShadcnDialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "./dialog";

/**
 * KRIDA's dialog wrapper around the shadcn/ui Dialog primitive.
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
    <ShadcnDialog open={open} onOpenChange={onOpenChange}>
      {trigger !== undefined && <DialogTrigger asChild>{trigger}</DialogTrigger>}
      <DialogContent
        className={size === "lg" ? "max-w-2xl" : "max-w-md"}
        onCloseAutoFocus={(event) => {
          if (!restoresFocus) return;
          const opener = openerRef.current;
          openerRef.current = null;
          if (opener === null || !opener.isConnected) return;
          event.preventDefault();
          opener.focus();
        }}
      >
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          {description !== undefined && <DialogDescription>{description}</DialogDescription>}
        </DialogHeader>
        {children}
        {footer !== undefined && (
          <div className="-mx-6 -mb-6 mt-2 flex justify-end gap-2 rounded-b-2xl border-t border-border bg-surface-2/40 p-4">
            {footer}
          </div>
        )}
      </DialogContent>
    </ShadcnDialog>
  );
}
