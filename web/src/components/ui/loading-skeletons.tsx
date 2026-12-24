import { cn } from "../../lib/cn";
import { Skeleton } from "./skeleton";

/** Visible, announced loading caption shared by the skeleton compositions. */
function LoadingLabel({ label, className }: { label: string; className?: string }) {
  return (
    <span
      className={cn("flex items-center gap-2 text-xs font-medium text-muted", className)}
    >
      {label}
      <span className="loading-dots" aria-hidden="true">
        <span />
        <span />
        <span />
      </span>
    </span>
  );
}

/** Deterministic line widths so skeleton rows look like data, not noise. */
const LINE_WIDTHS = ["w-1/3", "w-2/5", "w-1/4", "w-1/2", "w-5/12"];

function SkeletonRow({ index }: { index: number }) {
  return (
    <div className="flex items-center gap-3 px-4 py-3.5 sm:gap-4">
      <Skeleton className="h-5 w-16 shrink-0 rounded-full sm:w-20" />
      <div className="min-w-0 flex-1 space-y-2">
        <Skeleton className={cn("h-2.5", LINE_WIDTHS[index % LINE_WIDTHS.length])} />
        <Skeleton className="h-2 w-2/3" />
      </div>
      <Skeleton className="hidden h-2.5 w-14 shrink-0 sm:block" />
      <Skeleton className="hidden h-5 w-14 shrink-0 rounded-full md:block" />
      <Skeleton className="hidden h-2.5 w-16 shrink-0 lg:block" />
    </div>
  );
}

/**
 * A paged table's first-load skeleton: header strip, eight readable row
 * placeholders and a footer that carries the status label and pagination
 * placeholders. Used by every list screen while its first query is in flight.
 */
export function TableSkeleton({ label, rows = 8 }: { label: string; rows?: number }) {
  return (
    <div className="panel state-enter overflow-hidden" role="status" aria-busy="true">
      <div
        aria-hidden="true"
        className="flex items-center gap-4 border-b border-border bg-surface-2/45 px-4 py-3"
      >
        <Skeleton className="h-2.5 w-16" />
        <Skeleton className="h-2.5 w-24 sm:w-40" />
        <Skeleton className="ml-auto hidden h-2.5 w-16 sm:block" />
        <Skeleton className="hidden h-2.5 w-14 md:block" />
      </div>
      <div aria-hidden="true" className="divide-y divide-border/60">
        {Array.from({ length: rows }, (_, index) => (
          <SkeletonRow key={index} index={index} />
        ))}
      </div>
      <div className="flex flex-wrap items-center justify-between gap-3 border-t border-border/80 bg-surface-2/30 px-4 py-3">
        <LoadingLabel label={label} />
        <div aria-hidden="true" className="flex items-center gap-2">
          <Skeleton className="h-7 w-24 rounded-lg" />
          <Skeleton className="h-7 w-16 rounded-lg" />
        </div>
      </div>
    </div>
  );
}

/** Skeleton rows for the compact lists inside overview cards. */
export function RowsSkeleton({ label, rows = 4 }: { label: string; rows?: number }) {
  return (
    <div role="status" aria-busy="true" className="state-enter flex flex-col gap-2 p-3">
      <div className="flex items-center justify-between gap-3 px-1">
        <Skeleton className="h-2.5 w-24" />
        <LoadingLabel label={label} />
      </div>
      <div aria-hidden="true" className="divide-y divide-border/60">
        {Array.from({ length: rows }, (_, index) => (
          <div key={index} className="flex items-start gap-3 px-1 py-3">
            <Skeleton className="h-5 w-16 shrink-0 rounded-full" />
            <div className="min-w-0 flex-1 space-y-2">
              <Skeleton
                className={cn("h-2.5", LINE_WIDTHS[index % LINE_WIDTHS.length])}
              />
              <Skeleton className="h-2 w-2/3" />
            </div>
            <Skeleton className="hidden h-2.5 w-14 shrink-0 sm:block" />
          </div>
        ))}
      </div>
    </div>
  );
}

/** Skeleton station tiles for the Venue floor grid. */
export function StationGridSkeleton({
  label,
  tiles = 12,
}: {
  label: string;
  tiles?: number;
}) {
  return (
    <div role="status" aria-busy="true" className="state-enter flex flex-col gap-3">
      <div className="flex items-center justify-between gap-3 px-1">
        <Skeleton className="h-2.5 w-28" />
        <LoadingLabel label={label} />
      </div>
      <div
        aria-hidden="true"
        className="grid grid-cols-2 gap-2 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-6"
      >
        {Array.from({ length: tiles }, (_, index) => (
          <div
            key={index}
            className="flex flex-col justify-between gap-3 rounded-[10px] border border-border/70 bg-bg/45 px-3 py-2.5"
          >
            <div className="flex items-center gap-2">
              <Skeleton className="size-2 shrink-0 rounded-full" />
              <Skeleton
                className={cn(
                  "h-2.5",
                  index % 3 === 0 ? "w-16" : index % 3 === 1 ? "w-20" : "w-14",
                )}
              />
            </div>
            <Skeleton className="ml-4 h-2 w-14" />
          </div>
        ))}
      </div>
    </div>
  );
}

function StatSkeletons() {
  return (
    <>
      {Array.from({ length: 6 }, (_, index) => (
        <div
          key={index}
          aria-hidden="true"
          className="bg-surface px-4 py-4 sm:px-5 sm:py-[18px]"
        >
          <div className="flex items-center justify-between gap-2">
            <Skeleton className="h-2.5 w-16" />
            <Skeleton className="size-4 rounded-md" />
          </div>
          <Skeleton className="mt-4 h-8 w-16 rounded-md" />
          <Skeleton className="mt-2.5 h-2 w-24" />
        </div>
      ))}
    </>
  );
}

/**
 * The overview's full first-load skeleton, shaped like the real status board,
 * metric strip, station floor and bottom panels so nothing jumps when data
 * arrives.
 */
export function OverviewSkeleton({ label }: { label: string }) {
  return (
    <div role="status" aria-busy="true" className="state-enter flex flex-col gap-5">
      <div className="flex items-center justify-end">
        <LoadingLabel label={label} />
      </div>

      <div aria-hidden="true" className="panel relative overflow-hidden">
        <span className="absolute inset-y-0 left-0 w-1 bg-border" />
        <div className="grid gap-6 px-5 py-5 pl-6 sm:px-7 sm:py-6 lg:grid-cols-[minmax(0,1fr)_300px] lg:items-center lg:gap-8">
          <div className="flex min-w-0 items-start gap-4">
            <Skeleton className="hidden size-12 shrink-0 rounded-xl sm:block" />
            <div className="min-w-0 flex-1">
              <Skeleton className="h-5 w-24 rounded-full" />
              <Skeleton className="mt-4 h-8 w-3/4 max-w-md rounded-md" />
              <Skeleton className="mt-3 h-3 w-full max-w-lg" />
              <Skeleton className="mt-2 h-3 w-2/3 max-w-md" />
              <div className="mt-5 flex flex-wrap gap-2.5">
                <Skeleton className="h-10 w-40 rounded-[10px]" />
                <Skeleton className="h-10 w-36 rounded-[10px]" />
              </div>
            </div>
          </div>
          <div className="panel-inset w-full px-5 py-4">
            <div className="flex items-baseline justify-between gap-3">
              <Skeleton className="h-3 w-28" />
              <Skeleton className="h-8 w-16 rounded-md" />
            </div>
            <Skeleton className="mt-4 h-2.5 w-full rounded-sm" />
            <div className="mt-3 flex justify-between gap-3">
              <Skeleton className="h-3 w-24" />
              <Skeleton className="h-3 w-20" />
            </div>
            <Skeleton className="mt-4 h-3 w-2/3" />
          </div>
        </div>
      </div>

      <div
        aria-hidden="true"
        className="panel grid grid-cols-2 divide-x divide-y divide-border overflow-hidden sm:grid-cols-3 xl:grid-cols-6 xl:divide-y-0"
      >
        <StatSkeletons />
      </div>

      <div aria-hidden="true" className="panel overflow-hidden">
        <div className="flex flex-wrap items-start justify-between gap-3 border-b border-border px-5 py-4">
          <div>
            <Skeleton className="h-4 w-28" />
            <Skeleton className="mt-2 h-3 w-64 max-w-full" />
          </div>
          <div className="flex items-center gap-2">
            <Skeleton className="h-5 w-20 rounded-full" />
            <Skeleton className="h-5 w-24 rounded-full" />
            <Skeleton className="h-3 w-10" />
          </div>
        </div>
        <div className="p-3 sm:p-4">
          <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-6">
            {Array.from({ length: 12 }, (_, index) => (
              <div
                key={index}
                className="flex flex-col justify-between gap-3 rounded-[10px] border border-border/70 bg-bg/45 px-3 py-2.5"
              >
                <div className="flex items-center gap-2">
                  <Skeleton className="size-2 shrink-0 rounded-full" />
                  <Skeleton
                    className={cn(
                      "h-2.5",
                      index % 3 === 0 ? "w-16" : index % 3 === 1 ? "w-20" : "w-14",
                    )}
                  />
                </div>
                <Skeleton className="ml-4 h-2 w-14" />
              </div>
            ))}
          </div>
        </div>
      </div>

      <div aria-hidden="true" className="grid gap-4 lg:grid-cols-5">
        {[
          { span: 3, rows: 4 },
          { span: 2, rows: 3 },
        ].map(({ span, rows }) => (
          <div
            key={span}
            className={cn(
              "panel overflow-hidden",
              span === 3 ? "lg:col-span-3" : "lg:col-span-2",
            )}
          >
            <div className="border-b border-border px-5 py-4">
              <Skeleton className="h-4 w-32" />
              <Skeleton className="mt-2 h-3 w-48" />
            </div>
            <div className="divide-y divide-border/60 p-2">
              {Array.from({ length: rows }, (_, index) => (
                <div key={index} className="flex items-start gap-3 px-3 py-3">
                  <Skeleton className="h-5 w-16 shrink-0 rounded-full" />
                  <div className="min-w-0 flex-1 space-y-2">
                    <Skeleton
                      className={cn("h-2.5", LINE_WIDTHS[index % LINE_WIDTHS.length])}
                    />
                    <Skeleton className="h-2 w-2/3" />
                  </div>
                  <Skeleton className="hidden h-2.5 w-14 shrink-0 sm:block" />
                </div>
              ))}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

/**
 * Detail-screen skeleton (alert detail and PC detail): back link, title block,
 * main/side panels and a lower full-width panel.
 */
export function DetailSkeleton({ label }: { label: string }) {
  return (
    <div role="status" aria-busy="true" className="state-enter flex flex-col gap-4">
      <div className="flex items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <Skeleton className="size-3.5 rounded-full" />
          <Skeleton className="h-3 w-20" />
        </div>
        <LoadingLabel label={label} />
      </div>

      <div aria-hidden="true">
        <Skeleton className="h-9 w-72 max-w-full rounded-md" />
        <Skeleton className="mt-2.5 h-3 w-56 max-w-full" />
      </div>

      <div aria-hidden="true" className="grid gap-4 lg:grid-cols-3">
        <div className="panel p-5 lg:col-span-2">
          <Skeleton className="h-4 w-32" />
          <div className="mt-4 space-y-2.5">
            <Skeleton className="h-3 w-full" />
            <Skeleton className="h-3 w-11/12" />
            <Skeleton className="h-3 w-2/3" />
          </div>
          <div className="mt-6 grid grid-cols-2 gap-4 sm:grid-cols-3">
            {Array.from({ length: 6 }, (_, index) => (
              <div key={index}>
                <Skeleton className="h-2.5 w-16" />
                <Skeleton className="mt-2 h-3 w-28 max-w-full" />
              </div>
            ))}
          </div>
        </div>
        <div className="panel p-5">
          <Skeleton className="h-4 w-20" />
          <Skeleton className="mt-2 h-3 w-40 max-w-full" />
          <div className="mt-5 space-y-5">
            {Array.from({ length: 3 }, (_, index) => (
              <div key={index} className="flex gap-3">
                <Skeleton className="mt-1 size-2 shrink-0 rounded-full" />
                <div className="min-w-0 flex-1 space-y-2">
                  <Skeleton className="h-2.5 w-24" />
                  <Skeleton className="h-2 w-32 max-w-full" />
                </div>
              </div>
            ))}
          </div>
        </div>
      </div>

      <div aria-hidden="true" className="panel overflow-hidden">
        <div className="border-b border-border px-5 py-4">
          <Skeleton className="h-4 w-28" />
          <Skeleton className="mt-2 h-3 w-64 max-w-full" />
        </div>
        <div className="space-y-3 p-5">
          <Skeleton className="h-3 w-1/4" />
          <Skeleton className="h-24 w-full rounded-lg" />
          <Skeleton className="h-3 w-1/3" />
          <Skeleton className="h-3 w-2/3" />
        </div>
      </div>
    </div>
  );
}
