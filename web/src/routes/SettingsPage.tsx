import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, Wrench } from "lucide-react";
import { useState } from "react";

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
import { GlassTabs, type GlassTabOption } from "../components/liquid-glass/glass-tabs";
import { Checkbox as GlassCheckbox } from "../components/liquid-glass/controls/Checkbox";
import { RangeSlider } from "../components/liquid-glass/controls/RangeSlider";
import { Switch as GlassSwitch } from "../components/liquid-glass/controls/Switch";
import { PageHeader } from "../components/PageHeader";
import { RuleDialog } from "../components/settings/RuleDialog";
import { SeverityBadge } from "../components/alerts/badges";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Dialog } from "../components/ui/app-dialog";
import { Field } from "../components/ui/field";
import { Card, CardHeader } from "../components/ui/panel";
import { EmptyState, ErrorState, LoadingState } from "../components/ui/states";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/data-table";
import { api, ApiRequestError } from "../lib/api/client";
import type { AlertRule, VenuePolicy } from "../lib/api/schemas";
import { formatDateTime, formatSeconds, humanise } from "../lib/format";
import { toast } from "../lib/toast";

/** The server accepts 30-3600 s; the form edits whole minutes, so 1-60. */
const MIN_POLICY_MINUTES = 1;
const MAX_POLICY_MINUTES = 60;

function parseMinutes(value: string): number | null {
  const trimmed = value.trim();
  if (!/^\d+$/.test(trimmed)) return null;
  const parsed = Number(trimmed);
  return Number.isSafeInteger(parsed) && parsed >= MIN_POLICY_MINUTES && parsed <= MAX_POLICY_MINUTES
    ? parsed
    : null;
}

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

function latestChange(rules: AlertRule[]): string | null {
  let latest: string | null = null;
  for (const rule of rules) {
    if (rule.updated_at !== null && (latest === null || rule.updated_at > latest)) {
      latest = rule.updated_at;
    }
  }
  return latest;
}

/**
 * The venue's settings: disconnection policy and per-kind alert rules.
 * Writes are gated on `manage_settings`, which only the owner holds.
 */
export function SettingsPage() {
  const { can } = useAuth();
  const { theme } = useTheme();
  const canManage = can("manage_settings");
  const accent = theme === "dark" ? "#60a5fa" : "#1d5fd1";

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
  const lastRuleChange = latestChange(rules.data?.rules ?? []);

  return (
    <>
      <PageHeader
        index="03 / Configure"
        title="Settings"
        description="How this venue reacts to the fleet, and the rules the alert engine applies."
      />

      <div className="mb-5 flex flex-wrap items-center gap-x-4 gap-y-3">
        <GlassTabs
          aria-label="Settings sections"
          value={section}
          onValueChange={setSection}
          options={sections}
          size="md"
        />
        {section === "rules" && (
          <GlassCheckbox
            checked={onlyEnabled}
            onChange={(checked) => setOnlyEnabled(checked)}
            label="Enabled rules only"
            size="sm"
            theme={theme}
            color={accent}
          />
        )}
        <span className="ml-auto hidden font-mono text-[10px] uppercase tracking-[0.08em] text-muted md:inline">
          Writes go to the venue server and the audit trail
        </span>
      </div>

      <div className="flex flex-col gap-5">
        {section === "policy" ? (
          <Card>
            <CardHeader
              index="03.A"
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
              index="03.B"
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
              <>
                <Table>
                  <Thead>
                    <tr>
                      <Th>Alert kind</Th>
                      <Th className="w-36">Outside session</Th>
                      <Th className="w-36">During session</Th>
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
                          <span className="numeric mt-0.5 block font-mono text-[10.5px] text-muted">
                            {rule.kind}
                          </span>
                        </Td>
                        <Td>
                          <SeverityBadge severity={rule.severity} />
                        </Td>
                        <Td>
                          <SeverityBadge severity={rule.session_severity} />
                        </Td>
                        <Td>
                          <span className="numeric text-xs text-muted">
                            {rule.verification_secs === 0
                              ? "Immediate"
                              : formatSeconds(rule.verification_secs)}
                          </span>
                        </Td>
                        <Td>
                          <span className="numeric text-xs text-muted">
                            {formatSeconds(rule.cooldown_secs)}
                          </span>
                        </Td>
                        <Td>
                          <Badge tone={rule.enabled ? "success" : "neutral"} dot>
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
                <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border px-4 py-3">
                  <p className="text-xs text-muted">
                    {lastRuleChange === null
                      ? "Built-in rule values have not been changed at this venue."
                      : `Rule values last changed ${formatDateTime(lastRuleChange)}.`}
                  </p>
                  <p className="font-mono text-[10px] uppercase tracking-[0.08em] text-muted">
                    {visibleRules.length} of {rules.data.rules.length} rules shown
                  </p>
                </div>
              </>
            )}
          </Card>
        )}

        <Card>
          <CardHeader
            index="03.C"
            title="How this works"
            description="Short reference for the controls above. Open a question to read it."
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

/** A minutes field with a paired range control and whole-minute validation. */
function MinutesField({
  id,
  label,
  description,
  value,
  onChange,
  disabled,
  error,
  theme,
  accent,
}: {
  id?: string;
  label: string;
  description: string;
  value: string;
  onChange: (value: string) => void;
  disabled: boolean;
  error: string | null;
  theme: "dark" | "light";
  accent: string;
}) {
  const parsed = parseMinutes(value);
  const slider = clampMinutes(parsed ?? MIN_POLICY_MINUTES);
  return (
    <Field label={label} description={description} error={error} className="gap-2">
      {({ id: generatedId, describedBy }) => {
        const inputId = id ?? generatedId;
        return (
          <div className="flex flex-col gap-3">
            <div className="flex items-center gap-2">
              <div className="relative w-24">
                <input
                  id={inputId}
                  type="number"
                  inputMode="numeric"
                  min={MIN_POLICY_MINUTES}
                  max={MAX_POLICY_MINUTES}
                  step={1}
                  value={value}
                  disabled={disabled}
                  aria-describedby={describedBy}
                  aria-invalid={error !== null || undefined}
                  onChange={(event) => onChange(event.target.value)}
                  className="field-shell h-10 w-full rounded-[5px] border border-border pl-3 pr-10 text-sm outline-none transition-colors hover:border-border-strong focus-visible:border-accent focus-visible:ring-2 focus-visible:ring-focus/30 disabled:cursor-not-allowed disabled:opacity-50 aria-[invalid=true]:border-critical"
                />
                <span className="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 font-mono text-[10px] uppercase tracking-[0.06em] text-muted">
                  min
                </span>
              </div>
              <span className="font-mono text-[10px] uppercase tracking-[0.08em] text-muted">
                {MIN_POLICY_MINUTES}–{MAX_POLICY_MINUTES} whole minutes
              </span>
            </div>
            <div className="[&_label]:sr-only">
              <RangeSlider
                value={slider}
                onChange={(next) => onChange(String(next))}
                min={MIN_POLICY_MINUTES}
                max={MAX_POLICY_MINUTES}
                step={1}
                label={`${label} slider`}
                theme={theme}
                color={accent}
                size="sm"
                showValue={false}
                startIcon="none"
                endIcon="none"
              />
            </div>
          </div>
        );
      }}
    </Field>
  );
}

/**
 * The policy form: opt-in, warning minutes, grace minutes and the derived
 * escalation threshold. Saving opens a confirmation with the exact new values.
 */
function PolicyForm({ policy, canEdit }: { policy: VenuePolicy; canEdit: boolean }) {
  const queryClient = useQueryClient();
  const { theme } = useTheme();
  const accent = theme === "dark" ? "#60a5fa" : "#1d5fd1";
  const [enabled, setEnabled] = useState(policy.enabled);
  const [warnText, setWarnText] = useState(() => String(clampMinutes(policy.warning_after_minutes)));
  const [graceText, setGraceText] = useState(() => String(clampMinutes(policy.grace_minutes)));
  const [confirming, setConfirming] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const warn = parseMinutes(warnText);
  const grace = parseMinutes(graceText);
  const warnError = warn === null ? "Enter whole minutes from 1 to 60." : null;
  const graceError = grace === null ? "Enter whole minutes from 1 to 60." : null;

  const save = useMutation({
    mutationFn: () =>
      api.updatePolicy({
        enabled,
        warningAfterSecs: (warn ?? policy.warning_after_minutes) * 60,
        graceSecs: (grace ?? policy.grace_minutes) * 60,
      }),
    onSuccess: async (saved) => {
      toast.success(saved.enabled ? "Disconnection policy enabled" : "Disconnection policy saved");
      setConfirming(false);
      setError(null);
      await queryClient.invalidateQueries({ queryKey: queryKeys.policy });
      await queryClient.invalidateQueries({ queryKey: ["sessions"] });
    },
    onError: (failure) => {
      setError(
        failure instanceof ApiRequestError ? failure.message : "The policy could not be saved.",
      );
    },
  });

  const changed =
    enabled !== policy.enabled ||
    warn !== policy.warning_after_minutes ||
    grace !== policy.grace_minutes;
  const valid = warn !== null && grace !== null;

  return (
    <>
      <form
        className="flex flex-col gap-5 p-4 sm:p-5"
        onSubmit={(event) => {
          event.preventDefault();
          if (canEdit && valid && changed && !save.isPending) {
            setError(null);
            setConfirming(true);
          }
        }}
      >
        <div className="rounded-[10px] border border-border bg-bg/55 px-2.5 py-2">
          <GlassSwitch
            checked={enabled}
            onChange={setEnabled}
            label="Watch sessions whose PC stops reporting"
            description={
              enabled
                ? "A warning is raised first, and a critical alert if the silence continues."
                : "Off. Silence from a rented machine raises nothing."
            }
            theme={theme}
            color={accent}
            size="md"
            labelSide="left"
            disabled={!canEdit}
          />
        </div>

        <div className="grid gap-4 lg:grid-cols-3">
          <fieldset
            disabled={!canEdit}
            className="m-0 min-w-0 rounded-[6px] border border-border bg-bg/40 p-4"
          >
            <MinutesField
              label="Warn after (minutes)"
              description="Silence tolerated before the warning alert."
              value={warnText}
              onChange={setWarnText}
              disabled={!canEdit}
              error={warnError}
              theme={theme}
              accent={accent}
            />
          </fieldset>

          <fieldset
            disabled={!canEdit}
            className="m-0 min-w-0 rounded-[6px] border border-border bg-bg/40 p-4"
          >
            <MinutesField
              label="Grace (minutes)"
              description="Extra silence tolerated after the warning."
              value={graceText}
              onChange={setGraceText}
              disabled={!canEdit}
              error={graceError}
              theme={theme}
              accent={accent}
            />
          </fieldset>

          <div className="flex flex-col justify-between gap-5 rounded-[6px] border border-border-strong bg-bg/70 p-4">
            <div>
              <p className="font-mono text-[10px] font-semibold uppercase tracking-[0.12em] text-muted">
                Escalation threshold
              </p>
              <p className="mt-2 text-[13px] font-semibold text-text">Escalates after</p>
              <p className="mt-1 text-xs leading-relaxed text-muted">
                Derived: the warning plus the grace. Not stored separately.
              </p>
            </div>
            <div className="flex items-baseline justify-between gap-3 border-t border-border pt-3">
              <span className="type-stat text-[48px] leading-none text-text">
                {warn !== null && grace !== null ? warn + grace : "—"}
              </span>
              <span className="font-mono text-[10px] uppercase tracking-[0.06em] text-muted">
                minutes of silence
              </span>
            </div>
          </div>
        </div>

        {error !== null && !confirming && (
          <p role="alert" className="text-xs font-medium text-critical">
            {error}
          </p>
        )}

        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-border pt-4">
          <p className="max-w-xl text-xs leading-relaxed text-muted">
            {policy.updated_at === null
              ? "Never changed since the venue was created."
              : `Last changed ${formatDateTime(policy.updated_at)}.`}{" "}
            Ending a session is still the front desk&apos;s decision.
          </p>
          <div className="flex items-center gap-3">
            {!canEdit && (
              <span className="text-xs text-muted">
                <Wrench className="mr-1 inline size-3" aria-hidden="true" />
                Only the owner can change this.
              </span>
            )}
            {canEdit && (
              <Button
                type="submit"
                size="sm"
                disabled={!valid || !changed || save.isPending}
              >
                <Check className="size-3.5" aria-hidden="true" />
                Save policy
              </Button>
            )}
          </div>
        </div>
      </form>

      <Dialog
        open={confirming}
        onOpenChange={(next) => {
          if (!save.isPending) setConfirming(next);
        }}
        title="Save disconnection policy?"
        description="The server applies this immediately to sessions that are live now. It never ends a session or touches a PC."
        footer={
          <>
            <Button
              variant="secondary"
              size="sm"
              onClick={() => setConfirming(false)}
              disabled={save.isPending}
            >
              Keep editing
            </Button>
            <GlassActionButton
              type="button"
              size="sm"
              material="tinted"
              className="bg-accent font-semibold text-accent-text"
              pendingLabel="Saving"
              successLabel="Saved"
              errorLabel="Try again"
              resetKey={`${enabled}|${warnText}|${graceText}|${confirming}`}
              disabled={save.isPending}
              onAction={async () => {
                setError(null);
                await save.mutateAsync();
              }}
            >
              Save policy
            </GlassActionButton>
          </>
        }
      >
        <dl className="grid grid-cols-2 gap-px overflow-hidden rounded-[6px] border border-border bg-border">
          <div className="bg-bg px-3.5 py-3">
            <dt className="font-mono text-[10px] uppercase tracking-[0.1em] text-muted">Policy</dt>
            <dd className="mt-1 text-sm font-semibold text-text">{enabled ? "Enabled" : "Off"}</dd>
          </div>
          <div className="bg-bg px-3.5 py-3">
            <dt className="font-mono text-[10px] uppercase tracking-[0.1em] text-muted">Escalates after</dt>
            <dd className="mt-1 text-sm font-semibold text-text">
              {warn !== null && grace !== null ? `${warn + grace} minutes` : "—"}
            </dd>
          </div>
          <div className="bg-bg px-3.5 py-3">
            <dt className="font-mono text-[10px] uppercase tracking-[0.1em] text-muted">Warning</dt>
            <dd className="mt-1 text-sm font-semibold text-text">
              {warn !== null ? `${warn} minutes of silence` : "—"}
            </dd>
          </div>
          <div className="bg-bg px-3.5 py-3">
            <dt className="font-mono text-[10px] uppercase tracking-[0.1em] text-muted">Grace</dt>
            <dd className="mt-1 text-sm font-semibold text-text">
              {grace !== null ? `${grace} minutes after warning` : "—"}
            </dd>
          </div>
        </dl>
        {error !== null && (
          <p role="alert" className="mt-3 text-xs font-medium text-critical">
            {error}
          </p>
        )}
      </Dialog>
    </>
  );
}
