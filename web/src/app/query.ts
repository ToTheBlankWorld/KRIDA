import { QueryClient } from "@tanstack/react-query";

import { isUnauthorized } from "../lib/api/client";

/** Query keys, in one place so an invalidation cannot spell one differently. */
export const queryKeys = {
  me: ["me"] as const,
  health: ["health"] as const,
  overview: ["overview"] as const,
  alerts: (state?: string) => ["alerts", state ?? "all"] as const,
  alert: (id: string) => ["alert", id] as const,
  rules: ["alert-rules"] as const,
  pcs: ["pcs"] as const,
  pc: (id: string) => ["pc", id] as const,
  events: (fingerprint: string) => ["events", fingerprint] as const,
  audit: ["audit"] as const,
};

/**
 * Builds the query cache.
 *
 * Retries are deliberately shallow and never retry a lost session: repeating a
 * `401` cannot produce a session, it only delays the redirect to the login
 * screen. A dashboard on a LAN should show the truth quickly, including bad news.
 */
export function createQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: {
        retry: (failureCount, error) => !isUnauthorized(error) && failureCount < 2,
        staleTime: 15_000,
        refetchOnWindowFocus: true,
      },
      mutations: {
        retry: false,
      },
    },
  });
}
