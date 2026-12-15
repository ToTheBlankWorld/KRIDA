import { useCallback } from "react";
import { useSearchParams } from "react-router";

import { withParams } from "./urlFilters";

/**
 * Filter state that lives in the URL.
 *
 * Wraps `useSearchParams` so every screen writes a filter the same way: a patch
 * is merged into the current parameters, an empty value removes the key, and the
 * navigation replaces the history entry. `replace` matters: typing in a search
 * box must not push fifty entries, or the back button stops meaning "the
 * previous screen".
 */
export function useUrlFilters() {
  const [params, setParams] = useSearchParams();

  const set = useCallback(
    (patch: Record<string, string | number | null | undefined>) => {
      setParams((previous) => withParams(previous, patch), { replace: true });
    },
    [setParams],
  );

  const get = useCallback((key: string) => (params.get(key) ?? "").trim(), [params]);

  return { params, get, set };
}
