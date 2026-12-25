import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Checkbox, Stepper } from "glisse";
import { Timer, Wrench } from "lucide-react";
import { useId, useState } from "react";

import { useAuth } from "../app/auth";
import { queryKeys } from "../app/query";
import { useTheme } from "../app/theme";
import {
  GlassAccordion,
  GlassAccordionContent,
  GlassAccordionItem,
  GlassAccordionTrigger,
} from "../components/liquid-glass/glass-accordion";
import { GlassActionButton } from "../components/liquid-glass/glass-action-button";
import { RangeSlider } from "../components/liquid-glass/controls/RangeSlider";
import { GlassTabs, type GlassTabOption } from "../components/liquid-glass/glass-tabs";
import { PageHeader } from "../components/PageHeader";
import { RuleDialog } from "../components/settings/RuleDialog";
import { SeverityBadge } from "../components/alerts/badges";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Card, CardHeader } from "../components/ui/panel";
import { EmptyState, ErrorState, LoadingState } from "../components/ui/states";
import { Switch } from "../components/ui/switch";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/data-table";
import { api, ApiRequestError } from "../lib/api/client";
import type { AlertRule, VenuePolicy } from "../lib/api/schemas";
import { formatDateTime, formatSeconds, humanise } from "../lib/format";
import { toast } from "../lib/toast";

/** The server accepts 30-3600 s; the form edits whole minutes, so 1-60. */
const MIN_POLICY_MINUTES = 1;
const MAX_POLICY_MINUTES = 60;

function clampMinutes(value: number): number {
  return Math.min(MAX_POLICY_MINUTES, Math.max(MIN_POLICY_MINUTES, Math.round(value)));
}

const HELP_ITEMS = [
  {
    value: "warning",
    question: "When does the disconnection policy raise something?",
    answer:
      "While a customer session is live, silence for the warning window raises a warning alert on the queue. If the PC stays silent for the grace period after that, the alert escalates to critical. The policy never ends a session and never restricts or touches the PC.",
  },
  {
    value: "rules",
    question: "What do verify and cooldown mean on an alert rule?",
    answer:
      "Verification is how long the condition must hold before a new alert fires; zero fires immediately. Cooldown is how long the engine waits after an alert resolves before it may raise the same kind again. Both are saved in seconds and can be edited to the exact second.",
  },
  {
    value: "sessions",
    question: "Why do alert rules have two severities?",
    answer:
      "A missing headset is one thing on an idle machine and another while a customer has paid to use it. Each rule keeps an outside-session severity and an in-session severity; alerts already raised keep the severity they were created with when a rule changes.",
  },
] as const;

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
  const [onlyEnabled, setOnlyEnabled] = useState(false);
  const [section, setSection] = useState<"policy" | "rules">("policy");
  const sections: ReadonlyArray<GlassTabOption<"policy" | "rules">> = [
    { value: "policy", label: "Disconnection policy" },
    { value: "rules", label: "Alert rules" },
  ];
  const visibleRules = (rules.data?.rules ?? []).filter((rule) => !onlyEnabled || rule.enabled);

  return (
    <>
      <PageHeader
        title="Settings"
        description="How this venue reacts to the fleet, and the rules the alert engine applies."
      />

      <div className="mb-5 flex flex-wrap items-center gap-4">
        <GlassTabs
          aria-label="Settings sections"
          value={section}
          onValueChange={setSection}
          options={sections}
        />
        <span className="hidden h-6 w-px bg-border/70 sm:block" aria-hidden="true" />
        <label className="flex cursor-pointer items-center gap-2.5 text-xs font-medium text-muted">
          <Checkbox
            checked={onlyEnabled}
            onCheckedChange={(checked) => setOnlyEnabled(checked)}
          />
          Enabled rules only
        </label>
        <span className="ml-auto hidden text-[11px] text-muted md:inline">
          Changes are saved to the venue server and written to the audit trail.
        </span>
      </div>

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
          ) : visibleRules.length === 0 ? (
            <div className="p-5">
              <EmptyState
                title="No rules match this filter"
                description="Turn off “Enabled rules only” to see disabled rules as well."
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
                {visibleRules.map((rule) => (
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

        <Card>
          <CardHeader
            title="How this works"
            description="Short reference for the controls above. Open a tile to read it; the tiles part around it."
          />
          <div className="p-4 sm:p-5">
            <GlassAccordion variant="tiles" className="max-w-3xl">
              {HELP_ITEMS.map((item) => (
                <GlassAccordionItem key={item.value} value={item.value}>
                  <GlassAccordionTrigger>{item.question}</GlassAccordionTrigger>
                  <GlassAccordionContent>{item.answer}</GlassAccordionContent>
                </GlassAccordionItem>
              ))}
            </GlassAccordion>
          </div>
        </Card>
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
  const { theme } = useTheme();
  const accent = theme === "dark" ? "#57c7ff" : "#0b5fd0";
  const switchId = useId();
  const [enabled, setEnabled] = useState(policy.enabled);
  const [warningMinutes, setWarningMinutes] = useState(() =>
    clampMinutes(policy.warning_after_minutes),
  );
  const [graceMinutes, setGraceMinutes] = useState(() => clampMinutes(policy.grace_minutes));
  const [error, setError] = useState<string | null>(null);

  const save = useMutation({
    mutationFn: () =>
      api.updatePolicy({
        enabled,
        warningAfterSecs: warningMinutes * 60,
        graceSecs: graceMinutes * 60,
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
    warningMinutes !== policy.warning_after_minutes ||
    graceMinutes !== policy.grace_minutes;
  const valid = !save.isPending;

  return (
    <form
      className="flex flex-col gap-5 p-5"
      onSubmit={(event) => {
        // GlassActionButton is the form's submit button; its onAction does the save.
        event.preventDefault();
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

      <div className="grid gap-4 lg:grid-cols-3">
        <fieldset
          disabled={!canEdit}
          className="m-0 min-w-0 rounded-2xl border border-border/70 bg-bg/30 p-4"
        >
          <RangeSlider
            label="Warn after (minutes)"
            value={warningMinutes}
            onChange={setWarningMinutes}
            min={MIN_POLICY_MINUTES}
            max={MAX_POLICY_MINUTES}
            step={1}
            color={accent}
            size="md"
          />
          <div className="mt-1 flex items-center justify-between gap-3">
            <p className="text-xs leading-relaxed text-muted">
              Silence tolerated before the warning alert.
            </p>
            <Stepper
              aria-label="Adjust warn after minutes"
              size="lg"
              value={warningMinutes}
              min={MIN_POLICY_MINUTES}
              max={MAX_POLICY_MINUTES}
              step={5}
              disabled={!canEdit}
              onValueChange={setWarningMinutes}
            />
          </div>
        </fieldset>

        <fieldset
          disabled={!canEdit}
          className="m-0 min-w-0 rounded-2xl border border-border/70 bg-bg/30 p-4"
        >
          <RangeSlider
            label="Grace (minutes)"
            value={graceMinutes}
            onChange={setGraceMinutes}
            min={MIN_POLICY_MINUTES}
            max={MAX_POLICY_MINUTES}
            step={1}
            color={accent}
            size="md"
          />
          <div className="mt-1 flex items-center justify-between gap-3">
            <p className="text-xs leading-relaxed text-muted">
              Extra silence tolerated after the warning.
            </p>
            <Stepper
              aria-label="Adjust grace minutes"
              size="lg"
              value={graceMinutes}
              min={MIN_POLICY_MINUTES}
              max={MAX_POLICY_MINUTES}
              step={5}
              disabled={!canEdit}
              onValueChange={setGraceMinutes}
            />
          </div>
        </fieldset>

        <div className="flex flex-col justify-between gap-5 rounded-2xl border border-border/70 bg-bg/30 p-4">
          <div>
            <p className="text-[13px] font-medium text-text">Escalates after</p>
            <p className="mt-1 text-xs leading-relaxed text-muted">
              Derived: the warning plus the grace. Not stored separately.
            </p>
          </div>
          <div className="flex items-baseline justify-between gap-3 border-t border-border/60 pt-3">
            <span className="type-stat text-3xl text-text">{warningMinutes + graceMinutes}</span>
            <span className="text-xs text-muted">minutes of silence</span>
          </div>
        </div>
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
            <GlassActionButton
              type="submit"
              size="sm"
              material="tinted"
              className="bg-accent font-semibold text-accent-text"
              pendingLabel="Saving"
              successLabel="Saved"
              errorLabel="Try again"
              resetKey={`${enabled}|${warningMinutes}|${graceMinutes}`}
              disabled={!valid || !changed}
              onAction={async () => {
                setError(null);
                await save.mutateAsync();
              }}
            >
              Save policy
            </GlassActionButton>
          )}
        </div>
      </div>
    </form>
  );
}
