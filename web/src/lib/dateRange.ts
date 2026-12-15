/**
 * Calendar-day bounds, in the operator's own timezone.
 *
 * The server speaks instants; an operator thinks in "the shift that ended this
 * morning". A `YYYY-MM-DD` from a date input is therefore expanded to the two
 * UTC instants that bracket that *local* day, `[00:00, 24:00)`. Doing the
 * arithmetic with `new Date(year, month, day)` lets the browser's timezone do
 * the work, so a venue in UTC+2 filters by its own midnight rather than
 * London's — and the table, which formats in local time, agrees with the filter.
 *
 * A malformed or impossible date returns `null` so the caller can ignore a
 * half-typed value instead of sending `1970-01-01` and silently hiding the
 * trail it was looking for.
 */

export interface DayBounds {
  /** The first instant of the day, ISO-8601. */
  since: string;
  /** The first instant *after* the day, ISO-8601. */
  until: string;
}

const DAY = /^(\d{4})-(\d{2})-(\d{2})$/;

export function dayBounds(day: string): DayBounds | null {
  const match = DAY.exec(day);
  if (match === null) return null;

  const year = Number(match[1]);
  const month = Number(match[2]);
  const date = Number(match[3]);
  const start = new Date(year, month - 1, date);

  // `new Date(2026, 1, 31)` rolls into March rather than failing, which would
  // turn a typo into a plausible-looking filter over the wrong day.
  if (
    Number.isNaN(start.getTime()) ||
    start.getFullYear() !== year ||
    start.getMonth() !== month - 1 ||
    start.getDate() !== date
  ) {
    return null;
  }

  const end = new Date(year, month - 1, date + 1);
  return { since: start.toISOString(), until: end.toISOString() };
}
