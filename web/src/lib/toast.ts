import { useSyncExternalStore } from "react";

/**
 * Notifications that outlive the click that produced them.
 *
 * The product used a third-party toast library until Stage 10. It cost about
 * nine KiB gzipped in the entry chunk — five percent of the whole JavaScript
 * budget — and the entire surface this dashboard called was `success(string)`
 * and `error(string)`. A toast host is a list, a timer and a live region, so it
 * lives here where its semantics are ours to state and test.
 *
 * The store is module state rather than a context: a toast is raised from an
 * event handler and read by one host near the root, so threading a provider
 * through every dialog to reach it would buy nothing.
 */

export type ToastKind = "success" | "error" | "info";

export interface ToastMessage {
  id: number;
  kind: ToastKind;
  message: string;
}

/**
 * How long a notification stays before it dismisses itself.
 *
 * Exported so the toast host can draw a matching lifetime progress rail.
 */
export const TOAST_LIFETIME_MS: Record<ToastKind, number> = {
  success: 5_000,
  info: 5_000,
  // An error usually means "the change did not happen" and needs longer to
  // read than a confirmation does.
  error: 9_000,
};

/**
 * How many notifications are visible at once.
 *
 * Beyond three the stack covers the table the operator is working in, and the
 * fourth message is almost always a consequence of the same failure.
 */
const MAX_VISIBLE = 3;

let nextId = 1;
let visible: readonly ToastMessage[] = [];
const listeners = new Set<() => void>();
const timers = new Map<number, ReturnType<typeof setTimeout>>();

function publish(next: readonly ToastMessage[]): void {
  visible = next;
  for (const listener of listeners) listener();
}

function clearTimer(id: number): void {
  const timer = timers.get(id);
  if (timer !== undefined) {
    clearTimeout(timer);
    timers.delete(id);
  }
}

function schedule(id: number, kind: ToastKind): void {
  clearTimer(id);
  timers.set(
    id,
    setTimeout(() => dismissToast(id), TOAST_LIFETIME_MS[kind]),
  );
}

/** Subscribes to changes; the shape React's `useSyncExternalStore` expects. */
export function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** The current stack, newest first. */
export function getToasts(): readonly ToastMessage[] {
  return visible;
}

/** The current stack, re-rendering when it changes. */
export function useToasts(): readonly ToastMessage[] {
  return useSyncExternalStore(subscribe, getToasts, getToasts);
}

/**
 * Adds a notification and returns its identifier.
 *
 * An empty message is ignored rather than rendering an empty box: the call
 * sites pass an API error message, and a blank one means there was nothing to
 * say.
 */
export function pushToast(kind: ToastKind, message: string): number | null {
  const text = message.trim();
  if (text === "") return null;

  const id = nextId;
  nextId += 1;

  const next = [{ id, kind, message: text }, ...visible].slice(0, MAX_VISIBLE);
  const dropped = visible.slice(MAX_VISIBLE - 1);
  for (const message of dropped) clearTimer(message.id);

  publish(next);
  schedule(id, kind);
  return id;
}

/** Removes one notification. A no-op for an identifier already gone. */
export function dismissToast(id: number): void {
  clearTimer(id);
  const next = visible.filter((message) => message.id !== id);
  if (next.length !== visible.length) publish(next);
}

/** Stops the timer while a pointer or keyboard focus is inside the toast. */
export function pauseToast(id: number): void {
  clearTimer(id);
}

/** Restarts the full lifetime, which may briefly extend the original one. */
export function resumeToast(id: number): void {
  const message = visible.find((candidate) => candidate.id === id);
  if (message !== undefined) schedule(id, message.kind);
}

/** Clears the stack. Used when a route change makes the old result irrelevant. */
export function dismissAllToasts(): void {
  for (const timer of timers.values()) clearTimeout(timer);
  timers.clear();
  if (visible.length > 0) publish([]);
}

/** The call-site surface: `toast.success("…")`, `toast.error("…")`. */
export const toast = {
  success(message: string): number | null {
    return pushToast("success", message);
  },
  error(message: string): number | null {
    return pushToast("error", message);
  },
  info(message: string): number | null {
    return pushToast("info", message);
  },
} as const;
