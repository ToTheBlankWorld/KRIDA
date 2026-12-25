import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Save, Timer, Wrench } from "lucide-react";
import { useId, useState } from "react";
import { Stepper } from "glisse";

import { useAuth } from "../app/auth";
import { queryKeys } from "../app/query";
import { GlassTabs, type GlassTabOption } from "../components/liquid-glass/glass-tabs";
import { PageHeader } from "../components/PageHeader";
import { RuleDialog } from "../components/settings/RuleDialog";
import { SeverityBadge } from "../components/alerts/badges";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Card, CardHeader } from "../components/ui/panel";
import { Field } from "../components/ui/field";
import { Input } from "../components/ui/input";
import { EmptyState, ErrorState, LoadingState } from "../components/ui/states";
import { Switch } from "../components/ui/switch";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/data-table";
import { api, ApiRequestError } from "../lib/api/client";
import type { AlertRule, VenuePolicy } from "../lib/api/schemas";
import { formatDateTime, formatSeconds, humanise } from "../lib/format";
import { toast } from "../lib/toast";

/** Reads a whole number of minutes, or `null` when the text is not one. */
function parseMinutes(value: string): number | null {
  const trimmed = value.trim();
  if (!/^\d+$/.test(trimmed)) return null;
  const parsed = Number(trimmed);
  return Number.isSafeInteger(parsed) ? parsed : null;
}

/**
 * The venue's settings.
 *
 * Two things live here. The disconnection policy is opt-in and default-off, and
 * it only decides when to *tell* someone a customer's machine has gone silent —
 * it never ends a session and never restricts a PC (D-010). Alert rules are the
 * per-kind calibration the engine reads each sweep.
 *
 * Reading is open to anyone who may see the fleet; both writes need
 * `manage_settings`, which only the owner holds. A manager or viewer sees the
 * same values with the controls absent, and the server would refuse the write
 * regardless.
 */
export function SettingsPage() {
  const { can } = useAuth();
  const canManage = can("manage_settings");

  const policy = useQuery({ queryKey: queryKeys.policy, queryFn: api.policy });
  const rules = useQuery({ queryKey: queryKeys.rules, queryFn: api.alertRules });

  const [editing, setEditing] = useState<AlertRule | null>(null);
  const [section, setSection] = useState<"policy" | "rules">("policy");
  const sections: ReadonlyArray<GlassTabOption<"policy" | "rules">> = [
    { value: "policy", label: "Disconnection policy" },
    { value: "rules", label: "Alert rules" },
  ];

  return (
    <>
      <PageHeader
        title="Settings"
        description="How this venue reacts to the fleet, and the rules the alert engine applies."
      />

      <GlassTabs
        aria-label="Settings sections"
        className="mb-5"
        value={section}
        onValueChange={setSection}
        options={sections}
      />

      <div className="flex flex-col gap-6">
        {section === "policy" ? (
        <Card>
          <CardHeader
            title="Disconnection policy"
            description="Watches for a session whose PC has stopped reporting, and raises a warning and then a critical alert. It does not end the session and does not touch the PC."
            actions={
              policy.data === undefined ? undefined : (
                <Badge tone={policy.data.enabled ? "success" : "neutral"} dot>
                  {policy.data.enabled ? "Enabled" : "Off"}
                </Badge>
              )
            }
          />
          {policy.isPending ? (
            <div className="p-5">
              <LoadingState label="Loading the policy" />
            </div>
          ) : policy.error !== null && policy.error !== undefined ? (
            <div className="p-5">
              <ErrorState error={policy.error} onRetry={() => void policy.refetch()} />
            </div>
          ) : (
            // Keyed so the form's initial values are the loaded policy rather
            // than a copy an effect has to keep in step afterwards.
            <PolicyForm
              key={policy.data.updated_at ?? "unset"}
              policy={policy.data}
              canEdit={canManage}
            />
          )}
        </Card>
        ) : (
        <Card>
          <CardHeader
            title="Alert rules"
            description="Each kind's severity outside and during a customer session, how long the condition must hold, and how long the engine stays quiet after it resolves. Changing a rule does not rewrite alerts already raised."
          />
          {rules.isPending ? (
            <div className="p-5">
              <LoadingState label="Loading the rules" />
            </div>
          ) : rules.error !== null && rules.error !== undefined ? (
            <div className="p-5">
              <ErrorState error={rules.error} onRetry={() => void rules.refetch()} />
            </div>
          ) : rules.data.rules.length === 0 ? (
            <div className="p-5">
              <EmptyState
                title="No rules are seeded"
                description="The engine seeds one rule per alert kind when the database is migrated."
              />
            </div>
          ) : (
            <Table>
              <Thead>
                <tr>
                  <Th>Alert kind</Th>
                  <Th className="w-32">Outside session</Th>
                  <Th className="w-32">During session</Th>
                  <Th className="w-32">Verify</Th>
                  <Th className="w-32">Cooldown</Th>
                  <Th className="w-28">State</Th>
                  {canManage && (
                    <Th className="w-24">
                      <span className="sr-only">Actions</span>
                    </Th>
                  )}
                </tr>
              </Thead>
              <Tbody>
                {rules.data.rules.map((rule) => (
                  <Tr key={rule.kind}>
                    <Td className="whitespace-nowrap">
                      <span className="block text-sm font-medium text-text">
                        {rule.title ?? humanise(rule.kind)}
                      </span>
                      <span className="numeric mt-0.5 block text-[11px] text-muted">{rule.kind}</span>
                    </Td>
                    <Td>
                      <SeverityBadge severity={rule.severity} />
                    </Td>
                    <Td>
                      <SeverityBadge severity={rule.session_severity} />
                    </Td>
                    <Td>
                      <span className="text-xs text-muted">
                        {rule.verification_secs === 0 ? "Immediate" : formatSeconds(rule.verification_secs)}
                      </span>
                    </Td>
                    <Td>
                      <span className="text-xs text-muted">{formatSeconds(rule.cooldown_secs)}</span>
                    </Td>
                    <Td>
                      <Badge tone={rule.enabled ? "success" : "neutral"}>
                        {rule.enabled ? "Enabled" : "Disabled"}
                      </Badge>
                    </Td>
                    {canManage && (
                      <Td>
                        <Button variant="ghost" size="sm" onClick={() => setEditing(rule)}>
                          Edit
                        </Button>
                      </Td>
                    )}
                  </Tr>
                ))}
              </Tbody>
            </Table>
          )}
        </Card>
        )}
      </div>

      {editing !== null && (
        <RuleDialog
          rule={editing}
          onOpenChange={(open) => {
            if (!open) setEditing(null);
          }}
        />
      )}
    </>
  );
}

/**
 * The policy form.
 *
 * Shown to everyone, editable only by the owner. The escalation threshold is not
 * an input: it is the warning plus the grace, and typing it separately would let
 * a venue save a policy whose three numbers disagree.
 */
function PolicyForm({
  policy,
  canEdit,
}: {
  policy: VenuePolicy;
  canEdit: boolean;
}) {
  const queryClient = useQueryClient();
  const switchId = useId();
  const [enabled, setEnabled] = useState(policy.enabled);
  const [warning, setWarning] = useState(String(policy.warning_after_minutes));
  const [grace, setGrace] = useState(String(policy.grace_minutes));
  const [error, setError] = useState<string | null>(null);

  const warningMinutes = parseMinutes(warning);
  const graceMinutes = parseMinutes(grace);

  const save = useMutation({
    mutationFn: () =>
      api.updatePolicy({
        enabled,
        warningAfterSecs: (warningMinutes ?? 0) * 60,
        graceSecs: (graceMinutes ?? 0) * 60,
      }),
    onSuccess: async (saved) => {
      toast.success(saved.enabled ? "Disconnection policy enabled" : "Disconnection policy saved");
      await queryClient.invalidateQueries({ queryKey: queryKeys.policy });
      await queryClient.invalidateQueries({ queryKey: ["sessions"] });
      setError(null);
    },
    onError: (failure) => {
      setError(
        failure instanceof ApiRequestError ? failure.message : "The policy could not be saved.",
      );
    },
  });

  const changed =
    enabled !== policy.enabled ||
    (warningMinutes ?? -1) !== policy.warning_after_minutes ||
    (graceMinutes ?? -1) !== policy.grace_minutes;
  const valid = warningMinutes !== null && graceMinutes !== null && !save.isPending;
  const escalateMinutes =
    warningMinutes === null || graceMinutes === null ? null : warningMinutes + graceMinutes;

  return (
    <form
      className="flex flex-col gap-5 p-5"
      onSubmit={(event) => {
        event.preventDefault();
        if (valid && changed) {
          setError(null);
          save.mutate();
        }
      }}
    >
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-border bg-bg/40 px-4 py-3">
        <div className="flex gap-2.5">
          <span
            className="mt-0.5 grid size-7 shrink-0 place-items-center rounded-lg border border-border bg-surface text-muted"
            aria-hidden="true"
          >
            <Timer className="size-3.5" />
          </span>
          <div>
            <label htmlFor={switchId} className="text-sm font-medium text-text">
              Watch sessions whose PC stops reporting
            </label>
            <p className="mt-0.5 text-xs text-muted">
              {enabled
                ? "A warning is raised first, and a critical alert if the silence continues."
                : "Off. Silence from a rented machine raises nothing."}
            </p>
          </div>
        </div>
        <div className="flex items-center gap-2.5">
          <span
            className={
              enabled
                ? "text-xs font-semibold text-accent"
                : "text-xs font-semibold text-muted"
            }
          >
            {enabled ? "Enabled" : "Off"}
          </span>
          <Switch
            id={switchId}
            checked={enabled}
            disabled={!canEdit}
            onCheckedChange={setEnabled}
          />
        </div>
      </div>

      <div className="grid gap-4 sm:grid-cols-3">
        <Field
          label="Warn after (minutes)"
          description="Silence tolerated before the warning alert."
          error={warningMinutes === null ? "Enter a whole number of minutes." : null}
        >
          {({ id, describedBy }) => (
            <div className="flex items-center gap-2">
              <Input
                id={id}
                aria-describedby={describedBy}
                value={warning}
                onChange={(event) => setWarning(event.target.value)}
                inputMode="numeric"
                autoComplete="off"
                disabled={!canEdit}
                invalid={warningMinutes === null}
                className="flex-1"
              />
              <Stepper
                aria-label="Adjust warn after minutes"
                size="lg"
                value={warningMinutes ?? 0}
                min={0}
                max={720}
                step={5}
                disabled={!canEdit}
                onValueChange={(next) => setWarning(String(next))}
              />
            </div>
          )}
        </Field>

        <Field
          label="Grace (minutes)"
          description="Extra silence tolerated after the warning."
          error={graceMinutes === null ? "Enter a whole number of minutes." : null}
        >
          {({ id, describedBy }) => (
            <div className="flex items-center gap-2">
              <Input
                id={id}
                aria-describedby={describedBy}
                value={grace}
                onChange={(event) => setGrace(event.target.value)}
                inputMode="numeric"
                autoComplete="off"
                disabled={!canEdit}
                invalid={graceMinutes === null}
                className="flex-1"
              />
              <Stepper
                aria-label="Adjust grace minutes"
                size="lg"
                value={graceMinutes ?? 0}
                min={0}
                max={720}
                step={5}
                disabled={!canEdit}
                onValueChange={(next) => setGrace(String(next))}
              />
            </div>
          )}
        </Field>

        <Field
          label="Escalates after"
          description="Derived: the warning plus the grace. Not stored separately."
        >
          {({ id }) => (
            <div
              id={id}
              className="flex h-10 items-center rounded-md border border-border bg-surface-2/40 px-3 text-sm text-muted"
            >
              {escalateMinutes === null
                ? "—"
                : escalateMinutes === 0
                  ? "Immediately"
                  : `${escalateMinutes} minutes`}
            </div>
          )}
        </Field>
      </div>

      {error !== null && (
        <p role="alert" className="text-xs font-medium text-critical">
          {error}
        </p>
      )}

      <div className="flex flex-wrap items-center justify-between gap-3 border-t border-border pt-4">
        <p className="text-xs text-muted">
          {policy.updated_at === null
            ? "Never changed since the venue was created."
            : `Last changed ${formatDateTime(policy.updated_at)}.`}{" "}
          Ending a session is still the front desk's decision.
        </p>
        <div className="flex items-center gap-2">
          {!canEdit && (
            <span className="text-xs text-muted">
              <Wrench className="mr-1 inline size-3" aria-hidden="true" />
              Only the owner can change this.
            </span>
          )}
          {canEdit && (
            <Button type="submit" size="sm" disabled={!valid || !changed}>
              <Save className="size-3.5" aria-hidden="true" />
              {save.isPending ? "Saving…" : "Save policy"}
            </Button>
          )}
        </div>
      </div>
    </form>
  );
}
