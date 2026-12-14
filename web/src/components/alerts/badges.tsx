import type { AlertState, Severity } from "../../lib/api/schemas";
import { Badge } from "../ui/badge";
import type { BadgeTone } from "../ui/badge";

const SEVERITY_TONE: Record<Severity, BadgeTone> = {
  info: "info",
  warning: "warning",
  critical: "critical",
};

const STATE_TONE: Record<AlertState, BadgeTone> = {
  open: "warning",
  acknowledged: "info",
  resolved: "success",
};

/** Severity of an alert, as text plus tone. */
export function SeverityBadge({ severity }: { severity: Severity }) {
  return (
    <Badge tone={SEVERITY_TONE[severity]} dot>
      {severity}
    </Badge>
  );
}

/** Lifecycle state of an alert, as text plus tone. */
export function AlertStateBadge({ state }: { state: AlertState }) {
  return <Badge tone={STATE_TONE[state]}>{state}</Badge>;
}
