import { QueryClientProvider } from "@tanstack/react-query";
import { Suspense, lazy } from "react";
import { BrowserRouter, Navigate, Route, Routes } from "react-router";

import { AuthProvider } from "./auth";
import { ErrorBoundary } from "./ErrorBoundary";
import { LiveProvider } from "./live";
import { ProtectedLayout } from "./ProtectedLayout";
import { createQueryClient } from "./query";
import { ThemeProvider } from "./theme";
import { Toaster } from "../components/Toaster";
import { LoadingState } from "../components/ui/states";
import { TooltipProvider } from "../components/ui/tooltip";
import { LoginPage } from "../routes/LoginPage";

/**
 * Screens are loaded on demand.
 *
 * The sign-in screen is eager because it is the first thing a signed-out
 * operator sees; every authenticated screen is a separate chunk, so the bundle
 * that has to arrive before the first paint is the shell rather than every table
 * and dialog in the product.
 */
const OverviewPage = lazy(() =>
  import("../routes/OverviewPage").then((module) => ({ default: module.OverviewPage })),
);
const AlertsPage = lazy(() =>
  import("../routes/AlertsPage").then((module) => ({ default: module.AlertsPage })),
);
const AlertDetailPage = lazy(() =>
  import("../routes/AlertDetailPage").then((module) => ({ default: module.AlertDetailPage })),
);
const FleetPage = lazy(() =>
  import("../routes/FleetPage").then((module) => ({ default: module.FleetPage })),
);
const InventoryPage = lazy(() =>
  import("../routes/InventoryPage").then((module) => ({ default: module.InventoryPage })),
);
const PcDetailPage = lazy(() =>
  import("../routes/PcDetailPage").then((module) => ({ default: module.PcDetailPage })),
);
const EventsPage = lazy(() =>
  import("../routes/EventsPage").then((module) => ({ default: module.EventsPage })),
);
const SessionsPage = lazy(() =>
  import("../routes/SessionsPage").then((module) => ({ default: module.SessionsPage })),
);
const SettingsPage = lazy(() =>
  import("../routes/SettingsPage").then((module) => ({ default: module.SettingsPage })),
);
const AdministrationPage = lazy(() =>
  import("../routes/AdministrationPage").then((module) => ({
    default: module.AdministrationPage,
  })),
);
const AuditPage = lazy(() =>
  import("../routes/AuditPage").then((module) => ({ default: module.AuditPage })),
);
const NotFoundPage = lazy(() =>
  import("../routes/NotFoundPage").then((module) => ({ default: module.NotFoundPage })),
);

const queryClient = createQueryClient();

/** The routing table. */
export function AppRoutes() {
  return (
    <Suspense
      fallback={
        <div className="mx-auto max-w-md px-4 py-16">
          <LoadingState label="Loading the screen" />
        </div>
      }
    >
      <Routes>
        <Route path="/login" element={<LoginPage />} />
        <Route element={<ProtectedLayout />}>
          <Route index element={<OverviewPage />} />
          <Route path="/alerts" element={<AlertsPage />} />
          <Route path="/alerts/:id" element={<AlertDetailPage />} />
          <Route path="/pcs" element={<FleetPage />} />
          <Route path="/pcs/:id" element={<PcDetailPage />} />
          <Route path="/inventory" element={<InventoryPage />} />
          <Route path="/events" element={<EventsPage />} />
          <Route path="/sessions" element={<SessionsPage />} />
          <Route path="/settings" element={<SettingsPage />} />
          <Route path="/administration" element={<AdministrationPage />} />
          {/* Alert rules moved onto the settings screen; the old path stays as a
              redirect so a bookmarked link still lands on the content. */}
          <Route path="/rules" element={<Navigate to="/settings" replace />} />
          <Route path="/audit" element={<AuditPage />} />
          <Route path="*" element={<NotFoundPage />} />
        </Route>
      </Routes>
    </Suspense>
  );
}

/** The application root. */
export function App() {
  return (
    <ErrorBoundary>
      <QueryClientProvider client={queryClient}>
        <ThemeProvider>
          <TooltipProvider>
            <BrowserRouter>
              <AuthProvider>
                <LiveProvider>
                  <AppRoutes />
                  <Toaster />
                </LiveProvider>
              </AuthProvider>
            </BrowserRouter>
          </TooltipProvider>
        </ThemeProvider>
      </QueryClientProvider>
    </ErrorBoundary>
  );
}
