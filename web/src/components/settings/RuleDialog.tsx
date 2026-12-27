import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { queryKeys } from "../../app/query";
import { useTheme } from "../../app/theme";
import { api, ApiRequestError } from "../../lib/api/client";
import type { AlertRule, Severity } from "../../lib/api/schemas";
import { cn } from "../../lib/cn";
import { toast } from "../../lib/toast";
import { Switch as GlassSwitch } from "../liquid-glass/controls/Switch";
import { Button } from "../ui/button";
import { Dialog } from "../ui/app-dialog";
import { Field } from "../ui/field";
import { Input } from "../ui/input";

const SEVERITIES: ReadonlyArray<{ value: Severity; label: string }> = [
  { value: "info", label: "Info" },
  { value: "warning", label: "Warning" },
  { value: "critical", label: "Critical" },
];

/** The server's accepted ranges for an alert rule (`routes/alerts.rs`). */
const VERIFICATION_MAX_SECS = 3600;
const COOLDOWN_MAX_SECS = 86400;

/** Reads a whole number the operator typed, or `null` when it is not one. */
function parseSecs(value: string, max: number): number | null {
  const trimmed = value.trim();
  if (!/^\d+$/.test(trimmed)) return null;
  const parsed = Number(trimmed);
  return Number.isSafeInteger(parsed) && parsed >= 0 && parsed <= max ? parsed : null;
}

/** Keeps a slider value useful while the number field holds invalid text. */
function sliderValue(value: number | null, fallback: number, max: number): number {
  return Math.min(max, Math.max(0, value ?? fallback));
}

function SeverityChoice({
  label,
  value,
  onChange,
  describedBy,
}: {
  label: string;
  value: Severity;
  onChange: (value: Severity) => void;
  describedBy?: string;
}) {
  return (
    <div
      role="radiogroup"
      aria-label={label}
      aria-describedby={describedBy}
      className="segmented flex w-full"
    >
      {SEVERITIES.map((option) => {
        const checked = option.value === value;
        return (
          <label
            key={option.value}
            className={cn(
              "segmented-item relative flex-1 cursor-pointer justify-center",
              checked && "bg-accent text-accent-text",
              "focus-within:outline focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-focus",
            )}
          >
            <input
              type="radio"
              name={label}
              value={option.value}
              checked={checked}
              onChange={() => onChange(option.value)}
              className="sr-only"
            />
            {option.label}
          </label>
        );
      })}
    </div>
  );
}

/**
 * Edits one alert rule: both severities, verification/cooldown seconds and the
 * enabled flag. Existing alerts keep the severity they were raised with.
 */
export function RuleDialog({
  rule,
  onOpenChange,
}: {
  rule: AlertRule;
  onOpenChange: (open: boolean) => void;
}) {
  const queryClient = useQueryClient();
  const { theme } = useTheme();
  const accent = theme === "dark" ? "#60a5fa" : "#1d5fd1";
  const [severity, setSeverity] = useState<Severity>(rule.severity);
  const [sessionSeverity, setSessionSeverity] = useState<Severity>(rule.session_severity);
  const [verification, setVerification] = useState(String(rule.verification_secs));
  const [cooldown, setCooldown] = useState(String(rule.cooldown_secs));
  const [enabled, setEnabled] = useState(rule.enabled);
  const [error, setError] = useState<string | null>(null);

  const verificationSecs = parseSecs(verification, VERIFICATION_MAX_SECS);
  const cooldownSecs = parseSecs(cooldown, COOLDOWN_MAX_SECS);

  const save = useMutation({
    mutationFn: () =>
      api.updateAlertRule(rule.kind, {
        severity,
        sessionSeverity,
        verificationSecs: verificationSecs ?? rule.verification_secs,
        cooldownSecs: cooldownSecs ?? rule.cooldown_secs,
        enabled,
      }),
    onSuccess: async (saved) => {
      toast.success(`${saved.title ?? saved.kind} rule updated`);
      await queryClient.invalidateQueries({ queryKey: queryKeys.rules });
      onOpenChange(false);
    },
    onError: (failure) => {
      setError(
        failure instanceof ApiRequestError ? failure.message : "The rule could not be saved.",
      );
    },
  });

  const valid = verificationSecs !== null && cooldownSecs !== null && !save.isPending;

  return (
    <Dialog
      open
      onOpenChange={(next) => {
        if (!save.isPending) onOpenChange(next);
      }}
      title={`${rule.title ?? rule.kind} rule`}
      description={
        rule.default_severity === null || rule.default_session_severity === null
          ? "How this alert kind behaves at this venue."
          : `Built-in severity: ${rule.default_severity} outside a session, ${rule.default_session_severity} during one.`
      }
      footer={
        <>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => onOpenChange(false)}
            disabled={save.isPending}
          >
            Cancel
          </Button>
          <Button type="submit" form="rule-form" size="sm" disabled={!valid}>
            {save.isPending ? "Saving…" : "Save rule"}
          </Button>
        </>
      }
    >
      <form
        id="rule-form"
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (valid) {
            setError(null);
            save.mutate();
          }
        }}
      >
        <Field
          label="Severity outside a session"
          description="The severity a new alert of this kind is created with when no customer session is running on the PC."
        >
          {({ describedBy }) => (
            <SeverityChoice
              label="Severity outside a session"
              value={severity}
              onChange={setSeverity}
              describedBy={describedBy}
            />
          )}
        </Field>

        <Field
          label="Severity during a session"
          description="The severity a new alert of this kind is created with while a customer session is live on the PC."
        >
          {({ describedBy }) => (
            <SeverityChoice
              label="Severity during a session"
              value={sessionSeverity}
              onChange={setSessionSeverity}
              describedBy={describedBy}
            />
          )}
        </Field>

        <Field
          label="Verification (seconds)"
          description="How long the condition must hold before the alert fires. Zero fires immediately."
          error={
            verificationSecs === null
              ? `Enter a whole number from 0 to ${VERIFICATION_MAX_SECS}.`
              : null
          }
        >
          {({ id, describedBy }) => (
            <div className="flex items-center gap-4">
              <div className="w-24 shrink-0">
                <Input
                  id={id}
                  aria-describedby={describedBy}
                  size="md"
                  value={verification}
                  onChange={(event) => setVerification(event.target.value)}
                  inputMode="numeric"
                  autoComplete="off"
                  invalid={verificationSecs === null}
                  className="w-full"
                />
              </div>
              <input
                type="range"
                aria-label="Verification seconds slider"
                min={0}
                max={VERIFICATION_MAX_SECS}
                step={5}
                value={sliderValue(verificationSecs, rule.verification_secs, VERIFICATION_MAX_SECS)}
                onChange={(event) => setVerification(event.target.value)}
                className="h-2 min-w-0 flex-1 accent-accent"
              />
            </div>
          )}
        </Field>

        <Field
          label="Cooldown (seconds)"
          description="After an alert resolves, how long the engine waits before raising it again."
          error={
            cooldownSecs === null
              ? `Enter a whole number from 0 to ${COOLDOWN_MAX_SECS}.`
              : null
          }
        >
          {({ id, describedBy }) => (
            <div className="flex items-center gap-4">
              <div className="w-24 shrink-0">
                <Input
                  id={id}
                  aria-describedby={describedBy}
                  size="md"
                  value={cooldown}
                  onChange={(event) => setCooldown(event.target.value)}
                  inputMode="numeric"
                  autoComplete="off"
                  invalid={cooldownSecs === null}
                  className="w-full"
                />
              </div>
              <input
                type="range"
                aria-label="Cooldown seconds slider"
                min={0}
                max={COOLDOWN_MAX_SECS}
                step={30}
                value={sliderValue(cooldownSecs, rule.cooldown_secs, COOLDOWN_MAX_SECS)}
                onChange={(event) => setCooldown(event.target.value)}
                className="h-2 min-w-0 flex-1 accent-accent"
              />
            </div>
          )}
        </Field>

        <div className="rounded-[10px] border border-border bg-bg/50 px-1 py-1">
          <GlassSwitch
            checked={enabled}
            onChange={setEnabled}
            label="Enabled"
            description="A disabled rule raises nothing; existing alerts are unaffected."
            theme={theme}
            color={accent}
            size="md"
            labelSide="left"
          />
        </div>

        {error !== null && (
          <p role="alert" className="text-xs font-medium text-critical">
            {error}
          </p>
        )}
      </form>
    </Dialog>
  );
}
