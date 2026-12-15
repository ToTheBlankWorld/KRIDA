import type { AssetObservation, AssetState } from "../../lib/api/schemas";
import { Badge } from "../ui/badge";
import type { BadgeTone } from "../ui/badge";

/**
 * Observation badges.
 *
 * The tone is chosen by how much an operator needs to care, not by the code:
 * "missing" and "on another PC" are the reasons this screen exists, so they are
 * the two that are loud. Every badge still carries its own words, so it works
 * in monochrome and in a screenshot of a ticket.
 */
const OBSERVATIONS: Record<AssetObservation, { tone: BadgeTone; label: string }> = {
  in_place: { tone: "success", label: "In place" },
  in_stock: { tone: "neutral", label: "In stock" },
  missing: { tone: "critical", label: "Missing" },
  moved: { tone: "warning", label: "On another PC" },
  plugged_in: { tone: "warning", label: "Plugged in, unassigned" },
  retired: { tone: "neutral", label: "Retired" },
  unobservable: { tone: "info", label: "No serial" },
};

export function ObservationBadge({ observation }: { observation: AssetObservation }) {
  const entry = OBSERVATIONS[observation];
  return (
    <Badge tone={entry.tone} dot>
      {entry.label}
    </Badge>
  );
}

const STATES: Record<AssetState, { tone: BadgeTone; label: string }> = {
  in_stock: { tone: "neutral", label: "In stock" },
  assigned: { tone: "accent", label: "Assigned" },
  retired: { tone: "neutral", label: "Retired" },
};

export function AssetStateBadge({ state }: { state: AssetState }) {
  const entry = STATES[state];
  return <Badge tone={entry.tone}>{entry.label}</Badge>;
}
