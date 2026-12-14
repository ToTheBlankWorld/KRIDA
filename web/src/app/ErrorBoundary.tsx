import { Component } from "react";
import type { ErrorInfo, ReactNode } from "react";

import { Button } from "../components/ui/button";

interface State {
  error: Error | null;
}

/**
 * The last line of defence.
 *
 * A render error anywhere below this point would otherwise leave a blank page
 * with the console as the only clue. The fallback is deliberately plain and
 * offers a reload, because the alternative — a half-rendered dashboard showing
 * a stale number — is the outcome a monitoring product must never produce.
 */
export class ErrorBoundary extends Component<{ children: ReactNode }, State> {
  override state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  override componentDidCatch(error: Error, info: ErrorInfo): void {
    // The console is the only reporting channel this build has. The message is
    // kept out of the DOM so a stack trace cannot leak a path to the browser.
    console.error("Unhandled render error", error, info.componentStack);
  }

  override render(): ReactNode {
    if (this.state.error === null) return this.props.children;
    return (
      <div className="mx-auto flex min-h-screen max-w-lg flex-col items-center justify-center gap-4 px-6 text-center">
        <div>
          <h1 className="text-lg font-semibold text-text">The dashboard stopped responding</h1>
          <p className="mt-1 text-sm text-muted">
            A screen failed to render. The server and the agents are unaffected; reloading
            the dashboard is safe.
          </p>
          <p className="numeric mt-3 text-[11px] text-muted">{this.state.error.name}</p>
        </div>
        <Button onClick={() => window.location.reload()}>Reload the dashboard</Button>
      </div>
    );
  }
}
