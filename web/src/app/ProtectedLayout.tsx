import { Navigate, Outlet, useLocation } from "react-router";

import { AppShell } from "../components/layout/AppShell";
import { ErrorState, LoadingState } from "../components/ui/states";
import { useAuth } from "./auth";

/**
 * The gate in front of every authenticated screen.
 *
 * This is a convenience, not a security boundary: the server checks the session
 * and the permission on every request, and a caller who skips this component
 * entirely still gets `401` or `403` from the API.
 */
export function ProtectedLayout() {
  const { session, isLoading, error } = useAuth();
  const location = useLocation();

  if (isLoading) {
    return (
      <div className="flex min-h-screen items-center justify-center">
        <LoadingState label="Checking your session" />
      </div>
    );
  }

  if (error !== null && error !== undefined && session === null) {
    return (
      <div className="mx-auto flex min-h-screen max-w-md items-center px-4">
        <ErrorState
          error={error}
          title="The server could not be reached"
        />
      </div>
    );
  }

  if (session === null) {
    return <Navigate to="/login" replace state={{ from: location.pathname + location.search }} />;
  }

  return (
    <AppShell>
      <Outlet />
    </AppShell>
  );
}
