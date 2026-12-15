import type { CustomerSession } from "./api/schemas";
import { formatSeconds } from "./format";

/**
 * How a session's timings read on a screen.
 *
 * The server computes `duration_secs` and `overdue` against its own clock, and
 * those are the values used here: a browser whose clock is a few minutes off
 * must not claim a rental has run longer than the server that holds the record.
 * The one thing the browser has to work out is the time left, because that is a
 * countdown rather than a stored fact.
 */
export interface SessionTiming {
  /** How long it has run, or the whole rental once it has ended. */
  elapsed: string;
  /** The countdown while it runs, `null` once it has ended. */
  remaining: string | null;
  /** The booked end has passed and the session is still open. */
  overdue: boolean;
}

/**
 * Reads a session's timings.
 *
 * A session with no booked end says so rather than showing a blank: "open-ended"
 * is a decision the front desk made, and an empty cell would read as missing
 * data instead.
 */
export function sessionTiming(
  session: CustomerSession,
  now: Date = new Date(),
): SessionTiming {
  const elapsed = formatSeconds(session.duration_secs);

  if (!session.active) return { elapsed, remaining: null, overdue: false };
  if (session.planned_end_at === null) {
    return { elapsed, remaining: "Open-ended", overdue: false };
  }

  const end = new Date(session.planned_end_at).getTime();
  if (Number.isNaN(end)) return { elapsed, remaining: null, overdue: false };

  const seconds = Math.round((end - now.getTime()) / 1000);
  if (seconds <= 0) return { elapsed, remaining: "Overdue", overdue: true };
  return { elapsed, remaining: `${formatSeconds(seconds)} left`, overdue: false };
}

/**
 * The minutes a session is booked for, for the "extend" field's default.
 *
 * The front desk extends in the increments the venue actually sells; a default
 * of 30 min is one keystroke instead of typing a number every time.
 */
export const EXTENSION_MINUTES = 30;
