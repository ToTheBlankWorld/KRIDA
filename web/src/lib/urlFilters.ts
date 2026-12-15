/**
 * Filter state that lives in the URL.
 *
 * The list screens keep their filters in the query string rather than in
 * component state. That is what makes a filtered view a link an operator can
 * paste into a ticket or bookmark, and what makes the browser's back button
 * mean "the previous view" instead of "leave the screen".
 *
 * A saved view is therefore a preset of parameters, not a row in a settings
 * table: there is no per-user settings store, and inventing one to hold six
 * strings would add a permission and a migration for nothing.
 */

/** Reads a parameter, treating blank and whitespace-only as absent. */
export function readParam(params: URLSearchParams, key: string): string {
  return (params.get(key) ?? "").trim();
}

/** Reads a numeric parameter, or the fallback when it is absent or unparseable. */
export function readNumberParam(
  params: URLSearchParams,
  key: string,
  fallback: number,
): number {
  const raw = readParam(params, key);
  if (raw === "") return fallback;
  const value = Number.parseInt(raw, 10);
  return Number.isFinite(value) && value >= 0 ? value : fallback;
}

/**
 * Returns a copy of `params` with `patch` applied.
 *
 * An empty, `null` or `undefined` value removes the parameter, so clearing a
 * filter leaves no `?q=` behind that the server would have to interpret. The
 * caller decides which keys to reset (usually the page offset).
 */
export function withParams(
  params: URLSearchParams,
  patch: Record<string, string | number | null | undefined>,
): URLSearchParams {
  const next = new URLSearchParams(params);
  for (const [key, value] of Object.entries(patch)) {
    if (value === null || value === undefined || value === "") {
      next.delete(key);
    } else {
      next.set(key, String(value));
    }
  }
  return next;
}

/** Returns a parameter set with everything but the given keys removed. */
export function onlyParams(
  params: URLSearchParams,
  keys: ReadonlyArray<string>,
): URLSearchParams {
  const next = new URLSearchParams();
  for (const key of keys) {
    const value = params.get(key);
    if (value !== null && value !== "") next.set(key, value);
  }
  return next;
}
