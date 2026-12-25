import { toast as glassToast } from "../components/liquid-glass/glass-toast";

/**
 * KRIDA's notification surface, backed by Liquid Glass UI's toaster.
 *
 * Call sites keep the small `toast.success(message)` / `.error()` / `.info()`
 * API they have always used. The engine, queue, timers, swipe dismissal, paging
 * and page-lean animation live in the vendored glass toast components; this
 * module only trims blank messages (an API error with no text must not raise an
 * empty glass pane) and picks the type-specific entry point.
 */
export type ToastKind = "success" | "error" | "info" | "warning";

function show(kind: ToastKind, message: string): string | null {
  const text = message.trim();
  if (text === "") return null;
  return glassToast[kind](text);
}

/** The call-site surface: `toast.success(".")`, `toast.error(".")`. */
export const toast = {
  success(message: string): string | null {
    return show("success", message);
  },
  error(message: string): string | null {
    return show("error", message);
  },
  info(message: string): string | null {
    return show("info", message);
  },
  warning(message: string): string | null {
    return show("warning", message);
  },
} as const;

/** Clears every visible notification. Used by tests and on a full reset. */
export function dismissAllToasts(): void {
  glassToast.dismiss();
}
