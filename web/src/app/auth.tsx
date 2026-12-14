import { useQuery, useQueryClient } from "@tanstack/react-query";
import { createContext, useCallback, useContext, useEffect, useMemo, useState } from "react";
import type { ReactNode } from "react";

import { api, isUnauthorized, onUnauthorized } from "../lib/api/client";
import type { Permission, Session } from "../lib/api/schemas";
import { queryKeys } from "./query";

interface AuthContextValue {
  /** The signed-in operator, or `null` when there is no usable session. */
  session: Session | null;
  /** True only while the first session check is in flight. */
  isLoading: boolean;
  /** A failure other than "not signed in". */
  error: unknown;
  login: (email: string, password: string) => Promise<Session>;
  logout: () => Promise<void>;
  /** True when the signed-in operator holds the permission. */
  can: (permission: Permission) => boolean;
}

const AuthContext = createContext<AuthContextValue | null>(null);

/**
 * Owns the session.
 *
 * The session is an `httpOnly` cookie that JavaScript cannot read, so the only
 * way to know whether one exists is to ask the server. `null` means "asked and
 * the answer was no"; a thrown error means "could not ask", and is shown as an
 * error rather than a login form, because a server outage is not a logout.
 */
export function AuthProvider({ children }: { children: ReactNode }) {
  const queryClient = useQueryClient();
  const [sessionLost, setSessionLost] = useState(false);

  const sessionQuery = useQuery({
    queryKey: queryKeys.me,
    queryFn: async (): Promise<Session | null> => {
      try {
        return await api.me();
      } catch (error) {
        if (isUnauthorized(error)) return null;
        throw error;
      }
    },
    retry: false,
    staleTime: 60_000,
    gcTime: 5 * 60_000,
  });

  // Any request that comes back `401` means the cookie expired, was revoked or
  // belongs to a deactivated account. The API client reports it once; this is
  // where it becomes a state the UI can act on.
  useEffect(
    () =>
      onUnauthorized(() => {
        setSessionLost(true);
        queryClient.setQueryData(queryKeys.me, null);
      }),
    [queryClient],
  );

  const login = useCallback(
    async (email: string, password: string): Promise<Session> => {
      const session = await api.login(email, password);
      setSessionLost(false);
      queryClient.setQueryData(queryKeys.me, session);
      return session;
    },
    [queryClient],
  );

  const logout = useCallback(async (): Promise<void> => {
    try {
      await api.logout();
    } finally {
      // Even a failed logout clears the client: the operator asked to leave,
      // and leaving the dashboard on screen with a broken session is worse than
      // an extra login.
      queryClient.clear();
      queryClient.setQueryData(queryKeys.me, null);
      setSessionLost(false);
    }
  }, [queryClient]);

  const session = sessionLost ? null : (sessionQuery.data ?? null);

  const value = useMemo<AuthContextValue>(
    () => ({
      session,
      isLoading: sessionQuery.isPending && !sessionLost,
      error: sessionQuery.error,
      login,
      logout,
      can: (permission: Permission) =>
        session !== null && session.permissions.includes(permission),
    }),
    [session, sessionQuery.isPending, sessionQuery.error, sessionLost, login, logout],
  );

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}

/** Reads the session context. */
export function useAuth(): AuthContextValue {
  const context = useContext(AuthContext);
  if (context === null) {
    throw new Error("useAuth must be used inside AuthProvider");
  }
  return context;
}
