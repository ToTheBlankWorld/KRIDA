import { ArrowRight, Compass, LayoutDashboard } from "lucide-react";
import { Link } from "react-router";

import { BrandMark } from "../components/Brand";

/** Shown for a path the application does not route. */
export function NotFoundPage() {
  return (
    <div className="relative mx-auto flex min-h-[62vh] max-w-3xl flex-col justify-center py-10">
      <p className="font-mono text-[10.5px] font-semibold uppercase tracking-[0.18em] text-muted">
        Signal lost / 404
      </p>
      <p
        className="type-display pointer-events-none mt-4 select-none text-[clamp(7rem,26vw,15rem)] leading-[0.78] text-muted"
        aria-hidden="true"
      >
        404
      </p>
      <div className="mt-5 flex flex-col gap-5 border-t border-border pt-6 sm:flex-row sm:items-end sm:justify-between">
        <div className="max-w-lg">
          <h1 className="type-display text-[40px] leading-[0.9] text-text sm:text-[48px]">
            That screen does not exist
          </h1>
          <p className="mt-3 text-sm leading-relaxed text-muted">
            The address may be mistyped, or the screen may belong to a newer build of the
            dashboard. Your floor data is unaffected — jump back to a working channel.
          </p>
        </div>
        <Link
          to="/"
          className="inline-flex h-11 shrink-0 items-center gap-2 rounded-[5px] border border-accent bg-accent px-5 text-sm font-semibold text-accent-text transition-colors hover:bg-accent-strong focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 focus-visible:ring-offset-bg"
        >
          <LayoutDashboard className="size-4" aria-hidden="true" />
          Back to the overview
          <ArrowRight className="size-4" aria-hidden="true" />
        </Link>
      </div>
      <div className="mt-8 flex flex-wrap items-center gap-x-5 gap-y-2 font-mono text-[10px] uppercase tracking-[0.1em] text-muted">
        <span className="inline-flex items-center gap-2">
          <BrandMark className="size-4" />
          KRIDA venue console
        </span>
        <Link to="/alerts" className="inline-flex items-center gap-1.5 underline-offset-4 hover:text-text hover:underline">
          Alerts
          <Compass className="size-3.5" aria-hidden="true" />
        </Link>
        <Link to="/sessions" className="inline-flex items-center gap-1.5 underline-offset-4 hover:text-text hover:underline">
          Sessions
          <Compass className="size-3.5" aria-hidden="true" />
        </Link>
        <Link to="/pcs" className="inline-flex items-center gap-1.5 underline-offset-4 hover:text-text hover:underline">
          Fleet
          <Compass className="size-3.5" aria-hidden="true" />
        </Link>
      </div>
    </div>
  );
}
