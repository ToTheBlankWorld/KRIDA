/**
 * Presentation helpers.
 *
 * Formatting lives here rather than in components so the same instant is not
 * rendered two different ways on two screens, and so the tests can pin the
 * behaviour without a DOM.
 */

const dateTime = new Intl.DateTimeFormat(undefined, {
  year: "numeric",
  month: "short",
  day: "2-digit",
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
});

const dateOnly = new Intl.DateTimeFormat(undefined, {
  year: "numeric",
  month: "short",
  day: "2-digit",
});

const relative = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });

/** Formats an instant with its date and time of day. */
export function formatDateTime(value: string | null | undefined): string {
  if (value === null || value === undefined) return "—";
  const parsed = new Date(value);
  return Number.isNaN(parsed.getTime()) ? "—" : dateTime.format(parsed);
}

/** Formats an instant as a date only. */
export function formatDate(value: string | null | undefined): string {
  if (value === null || value === undefined) return "—";
  const parsed = new Date(value);
  return Number.isNaN(parsed.getTime()) ? "—" : dateOnly.format(parsed);
}

const UNITS: Array<[Intl.RelativeTimeFormatUnit, number]> = [
  ["year", 31_536_000],
  ["month", 2_592_000],
  ["week", 604_800],
  ["day", 86_400],
  ["hour", 3_600],
  ["minute", 60],
  ["second", 1],
];

/**
 * Formats an instant relative to now.
 *
 * A clock on the venue server and a clock in the operator's browser are rarely
 * the same clock, so an instant a few seconds in the future reads as "now"
 * rather than "in 3 seconds".
 */
export function formatRelative(
  value: string | null | undefined,
  now: Date = new Date(),
): string {
  if (value === null || value === undefined) return "—";
  const parsed = new Date(value);
  if (Number.isNaN(parsed.getTime())) return "—";
  const seconds = Math.round((parsed.getTime() - now.getTime()) / 1000);
  if (Math.abs(seconds) < 10) return "now";
  for (const [unit, size] of UNITS) {
    if (Math.abs(seconds) >= size) {
      return relative.format(Math.round(seconds / size), unit);
    }
  }
  return "now";
}

/** Formats a duration given in seconds as a compact human string. */
export function formatSeconds(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return "—";
  if (seconds < 60) return `${Math.round(seconds)} s`;
  if (seconds < 3_600) return `${Math.round(seconds / 60)} min`;
  if (seconds < 86_400) return `${Math.round(seconds / 3_600)} h`;
  return `${Math.round(seconds / 86_400)} d`;
}

/** Shows the first eight characters of an identifier, enough to recognise it. */
export function shortId(value: string): string {
  return value.slice(0, 8);
}

/** Turns a snake_case wire code into sentence case for display. */
export function humanise(code: string): string {
  const words = code.split("_").filter(Boolean);
  if (words.length === 0) return code;
  const [first, ...rest] = words;
  return [first.charAt(0).toUpperCase() + first.slice(1), ...rest].join(" ");
}

/** Pluralises a count with its noun. */
export function plural(count: number, singular: string, pluralForm?: string): string {
  const noun = count === 1 ? singular : (pluralForm ?? `${singular}s`);
  return `${count} ${noun}`;
}
