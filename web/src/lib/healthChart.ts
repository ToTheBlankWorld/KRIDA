import type { HealthPoint } from "./api/schemas";

/**
 * The measurements a host reports, in display order.
 *
 * Kept apart from the component so the drawing maths can be tested without a
 * renderer, and so a new measurement is added in one place.
 */
export const HEALTH_METRICS = ["cpu_percent", "memory_used_percent", "disk_free_percent"] as const;

export type HealthMetric = (typeof HEALTH_METRICS)[number];

/**
 * One series drawn as a path per unbroken run of readings.
 *
 * Coordinates are percentages so the chart is resolution-independent: the view
 * box is 100 x 30, and `vector-effect="non-scaling-stroke"` on the path keeps
 * the line one pixel wide however the browser stretches it.
 *
 * A bucket with no samples starts a new path. That is the whole rule this
 * function exists to enforce: joining the neighbours would draw a line across an
 * outage and claim the machine reported while it was gone.
 */
export function segments(points: HealthPoint[], metric: HealthMetric): string[] {
  const paths: string[] = [];
  let current: string[] = [];

  points.forEach((point, index) => {
    const value = point[metric];
    if (value === null) {
      if (current.length > 0) paths.push(current.join(" "));
      current = [];
      return;
    }
    const x = points.length === 1 ? 50 : (index / (points.length - 1)) * 100;
    const y = 30 - (value / 100) * 28;
    current.push(`${current.length === 0 ? "M" : "L"} ${x.toFixed(2)} ${y.toFixed(2)}`);
  });
  if (current.length > 0) paths.push(current.join(" "));

  return paths;
}

/** The observed range of one measurement, for the label beside the chart. */
export function summary(points: HealthPoint[], metric: HealthMetric): string {
  const values = points
    .map((point) => point[metric])
    .filter((value): value is number => value !== null);
  if (values.length === 0) return "no readings";
  const min = Math.max(0, Math.min(...values));
  const max = Math.min(100, Math.max(...values));
  return `${min.toFixed(0)}–${max.toFixed(0)}%`;
}
