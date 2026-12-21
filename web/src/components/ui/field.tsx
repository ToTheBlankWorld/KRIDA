import * as Label from "@radix-ui/react-label";
import type { ReactNode } from "react";
import { useId } from "react";

import { cn } from "../../lib/cn";

interface FieldProps {
  label: string;
  /** Rendered below the label, before the control. */
  description?: ReactNode;
  /** Extra classes for the description, for example to reserve equal height in a two-column row. */
  descriptionClassName?: string;
  /** Rendered below the control and announced as the control's error. */
  error?: string | null;
  className?: string;
  /** Receives the generated id and error id the control must carry. */
  children: (ids: { id: string; describedBy: string | undefined }) => ReactNode;
}

/**
 * A labelled form field.
 *
 * The label is associated by id rather than by wrapping, and the error is wired
 * through `aria-describedby`, so a screen reader reads the message when the
 * control takes focus instead of leaving the operator to guess which field the
 * red text belongs to.
 */
export function Field({
  label,
  description,
  descriptionClassName,
  error,
  className,
  children,
}: FieldProps) {
  const id = useId();
  const descriptionId = `${id}-description`;
  const errorId = `${id}-error`;
  const describedBy = error !== null && error !== undefined && error !== ""
    ? errorId
    : description !== undefined
      ? descriptionId
      : undefined;

  return (
    <div className={cn("flex flex-col gap-1.5", className)}>
      <Label.Root
        htmlFor={id}
        className="font-mono text-[10px] font-semibold uppercase tracking-[0.12em] text-muted"
      >
        {label}
      </Label.Root>
      {description !== undefined && (
        <p id={descriptionId} className={cn("text-xs leading-relaxed text-muted", descriptionClassName)}>
          {description}
        </p>
      )}
      {children({ id, describedBy })}
      {error !== null && error !== undefined && error !== "" && (
        <p id={errorId} className="text-xs font-medium text-critical" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
