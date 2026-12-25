import { Modal as GlisseModal } from "glisse";
import {
  useCallback,
  useEffect,
  useId,
  useInsertionEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";

/**
 * KRIDA's dialog, drawn by Glisse's Liquid Glass Modal.
 *
 * A native modal `<dialog>` in the top layer: the browser supplies focus
 * containment, inertness of the page behind and Escape handling. This wrapper
 * keeps two console behaviours on top:
 *
 * - the opener is captured before the modal takes focus and focused again when
 *   the dialog closes or unmounts, so a closed dialog never drops focus onto
 *   `<body>`;
 * - the optional description is wired to `aria-describedby` so a screen reader
 *   announces what the decision is about, not only its title.
 *
 * `trigger` keeps working for uncontrolled dialogs; controlled dialogs pass
 * `open` / `onOpenChange` and render only while open.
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
  const dialogRef = useRef<HTMLDialogElement | null>(null);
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

  useEffect(() => {
    const dialog = dialogRef.current;
    if (dialog === null || !isOpen) return;
    if (description !== undefined) dialog.setAttribute("aria-describedby", descriptionId);
    else dialog.removeAttribute("aria-describedby");
  }, [description, descriptionId, isOpen]);

  const handleOpenChange = useCallback(
    (next: boolean) => {
      if (!controlled) setUncontrolled(next);
      onOpenChange?.(next);
      if (!next) {
        // Defer one task so the close has applied before focus moves back.
        window.setTimeout(restoreFocus, 0);
      }
    },
    [controlled, onOpenChange, restoreFocus],
  );

  const widthStyle = {
    "--lg-dialog-width": size === "lg" ? "44rem" : "30rem",
  } as CSSProperties;

  return (
    <>
      {trigger !== undefined && (
        <span
          className="contents"
          onClick={(event) => {
            if (!event.defaultPrevented) handleOpenChange(true);
          }}
        >
          {trigger}
        </span>
      )}
      <GlisseModal
        ref={dialogRef}
        open={isOpen}
        onOpenChange={handleOpenChange}
        title={title}
        footer={footer}
        style={widthStyle}
      >
        {description !== undefined && (
          <p id={descriptionId} className="mb-3 text-xs leading-relaxed text-muted">
            {description}
          </p>
        )}
        {children}
      </GlisseModal>
    </>
  );
}
