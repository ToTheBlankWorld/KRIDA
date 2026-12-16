import { QueryClient } from "@tanstack/react-query";

import type { AlertFilters, FleetFilters, InventoryFilters, SessionFilters } from "../lib/api/client";
import { isUnauthorized } from "../lib/api/client";

/**
 * A stable fingerprint for a filter object.
 *
 * Two screens that build the same filters in a different key order must share a
 * cache entry, and a filter that is absent must not produce a different entry
 * from one that is `undefined`. Keys are sorted and undefined values dropped.
 */
export function filterKey(filters: object): string {
  const entries = Object.entries(filters)
    .filter(([, value]) => value !== undefined)
    .sort(([left], [right]) => left.localeCompare(right));
  return JSON.stringify(entries);
}

/** Query keys, in one place so an invalidation cannot spell one differently. */
export const queryKeys = {
  me: ["me"] as const,
  health: ["health"] as const,
  overview: ["overview"] as const,
  alerts: (filters: AlertFilters = {}) => ["alerts", filterKey(filters)] as const,
  alert: (id: string) => ["alert", id] as const,
  rules: ["alert-rules"] as const,
  pcs: (filters: FleetFilters = {}) => ["pcs", filterKey(filters)] as const,
  pc: (id: string) => ["pc", id] as const,
  hostHealth: (id: string, range: string) => ["host-health", id, range] as const,
  inventory: (filters: InventoryFilters = {}) => ["inventory", filterKey(filters)] as const,
  events: (fingerprint: string) => ["events", fingerprint] as const,
  audit: ["audit"] as const,
  sessions: (filters: SessionFilters = {}) => ["sessions", filterKey(filters)] as const,
  session: (id: string) => ["session", id] as const,
  policy: ["policy"] as const,
  users: ["users"] as const,
  enrollmentTokens: ["enrollment-tokens"] as const,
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
