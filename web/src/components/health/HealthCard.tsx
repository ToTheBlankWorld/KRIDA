import { useQuery } from "@tanstack/react-query";
import { Activity } from "lucide-react";
import { useState } from "react";

import { queryKeys } from "../../app/query";
import { api } from "../../lib/api/client";
import { HEALTH_RANGES } from "../../lib/api/schemas";
import type { HealthRange } from "../../lib/api/schemas";
import { formatDateTime } from "../../lib/format";
import { HEALTH_METRICS, segments, summary } from "../../lib/healthChart";
import type { HealthMetric } from "../../lib/healthChart";
import { Card, CardHeader } from "../ui/card";
import { EmptyState, ErrorState, LoadingState } from "../ui/states";
import { Select } from "../ui/toolbar";

/** How each measurement is named, keyed by the wire field. */
const LABELS: Record<HealthMetric, string> = {
  cpu_percent: "CPU",
  memory_used_percent: "Memory used",
  disk_free_percent: "Disk free",
};

const RANGE_OPTIONS = HEALTH_RANGES.map((range) => ({ value: range, label: range }));

/** The bucket size in words, so "one point per 3600 min" never happens. */
function bucketLabel(seconds: number): string {
  if (seconds >= 86_400) return `${String(seconds / 86_400)} d`;
  if (seconds >= 3600) return `${String(seconds / 3600)} h`;
  return `${String(seconds / 60)} min`;
}

/**
 * A PC's sampled vitals over a chosen window.
 *
 * There is no chart library: three polylines and a gap rule are the whole
 * requirement, and a renderer dependency would cost more bytes than the rest of
 * this screen. Empty buckets are left as gaps because a line drawn through them
 * would claim the machine reported while it was not.
 */
export function HealthCard({ pcId }: { pcId: string }) {
  const [range, setRange] = useState<HealthRange>("24h");
  const series = useQuery({
    queryKey: queryKeys.hostHealth(pcId, range),
    queryFn: () => api.hostHealth(pcId, range),
  });

  const points = series.data?.points ?? [];
  const sampled = points.filter((point) => point.samples > 0).length;

  return (
    <Card className="mt-4">
      <CardHeader
        title="Health history"
        description={
          series.data === undefined
            ? "Sampled CPU, memory and disk, reported on the heartbeat."
            : sampled === points.length
              ? `All ${String(points.length)} buckets carry a reading.`
              : `${String(sampled)} of ${String(points.length)} buckets carry a reading; the gaps are outages, not zeroes.`
        }
        actions={
          <label className="flex items-center gap-2 text-[11px] font-semibold uppercase tracking-wider text-muted">
            Range
            <Select
              label="Health history range"
              value={range}
              options={RANGE_OPTIONS}
              onChange={(value) => setRange(value)}
            />
          </label>
        }
      />

      {series.isPending ? (
        <LoadingState label="Loading health history" />
      ) : series.error !== null && series.error !== undefined ? (
        <ErrorState error={series.error} onRetry={() => void series.refetch()} />
      ) : sampled === 0 ? (
        <EmptyState
          icon={<Activity className="size-6" />}
          title="No samples in this window"
          description={
            series.data.oldest_sample_at === null
              ? "This agent has not reported a sample yet. Older agents send heartbeats without them."
              : `The oldest sample kept for this PC is from ${formatDateTime(
                  series.data.oldest_sample_at,
                )}. History is retained for ${String(series.data.retention_days)} days.`
          }
        />
      ) : (
        <figure className="px-5 py-4">
          <div className="grid gap-4 sm:grid-cols-3">
            {HEALTH_METRICS.map((metric) => (
              <div key={metric}>
                <div className="flex items-baseline justify-between gap-2">
                  <span className="text-xs font-medium text-text">{LABELS[metric]}</span>
                  <span className="numeric text-[11px] text-muted">{summary(points, metric)}</span>
                </div>
                <svg
                  viewBox="0 0 100 30"
                  preserveAspectRatio="none"
                  role="img"
                  aria-label={`${LABELS[metric]} over the last ${range}: ${summary(points, metric)}`}
                  className="mt-1 h-16 w-full"
                >
                  <line
                    x1="0"
                    y1="16"
                    x2="100"
                    y2="16"
                    className="stroke-border"
                    strokeDasharray="2 2"
                    vectorEffect="non-scaling-stroke"
                  />
                  {segments(points, metric).map((path, index) => (
                    <path
                      key={index}
                      d={path}
                      fill="none"
                      strokeWidth="1.5"
                      strokeLinejoin="round"
                      strokeLinecap="round"
                      vectorEffect="non-scaling-stroke"
                      className={metric === "disk_free_percent" ? "stroke-success" : "stroke-accent"}
                    />
                  ))}
                </svg>
              </div>
            ))}
          </div>
          <figcaption className="mt-3 flex flex-wrap items-center justify-between gap-2 text-[11px] text-muted">
            <span>
              {formatDateTime(series.data.from)} → {formatDateTime(series.data.to)}, one point per{" "}
              {bucketLabel(series.data.bucket_secs)}
            </span>
            <span>
              Retained {String(series.data.retention_days)} days
              {series.data.latest_sample_at !== null &&
                `; latest sample ${formatDateTime(series.data.latest_sample_at)}`}
            </span>
          </figcaption>
        </figure>
      )}
    </Card>
  );
}
