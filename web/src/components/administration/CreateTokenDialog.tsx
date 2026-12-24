import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { queryKeys } from "../../app/query";
import { api, ApiRequestError } from "../../lib/api/client";
import type { CreatedEnrollmentToken } from "../../lib/api/schemas";
import { Button } from "../ui/button";
import { Dialog } from "../ui/app-dialog";
import { Field } from "../ui/field";
import { Input } from "../ui/input";

/** Reads the token lifetime in hours, or `null` when the text is not valid. */
function parseHours(value: string): number | null {
  const trimmed = value.trim();
  if (!/^\d+$/.test(trimmed)) return null;
  const parsed = Number(trimmed);
  return Number.isSafeInteger(parsed) && parsed >= 1 && parsed <= 720 ? parsed : null;
}

/** Mints one single-use enrolment token for a new gaming PC. */
export function CreateTokenDialog({
  onOpenChange,
  onCreated,
}: {
  onOpenChange: (open: boolean) => void;
  onCreated: (token: CreatedEnrollmentToken) => void;
}) {
  const queryClient = useQueryClient();
  const [label, setLabel] = useState("");
  const [hours, setHours] = useState("24");
  const [error, setError] = useState<string | null>(null);

  const parsedHours = parseHours(hours);
  const trimmedLabel = label.trim();
  const labelLength = [...trimmedLabel].length;
  const labelInvalid = label.length > 0 && (labelLength === 0 || labelLength > 80);

  const create = useMutation({
    mutationFn: () =>
      api.createEnrollmentToken({
        label: trimmedLabel,
        hours: parsedHours ?? 24,
      }),
    onSuccess: async (created) => {
      await queryClient.invalidateQueries({ queryKey: queryKeys.enrollmentTokens });
      void queryClient.invalidateQueries({ queryKey: queryKeys.audit });
      onOpenChange(false);
      onCreated(created);
    },
    onError: (failure) => {
      setError(
        failure instanceof ApiRequestError
          ? failure.message
          : "The enrolment token could not be created.",
      );
    },
  });

  const valid =
    labelLength > 0 && labelLength <= 80 && parsedHours !== null && !create.isPending;

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!create.isPending) onOpenChange(open);
      }}
      title="New enrolment token"
      description="A single-use token lets one new gaming PC register with this server."
      footer={
        <>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => onOpenChange(false)}
            disabled={create.isPending}
          >
            Cancel
          </Button>
          <Button type="submit" form="create-token-form" size="sm" disabled={!valid}>
            {create.isPending ? "Creating…" : "Create token"}
          </Button>
        </>
      }
    >
      <form
        id="create-token-form"
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (valid) {
            setError(null);
            create.mutate();
          }
        }}
      >
        <Field
          label="Label"
          description="Where this token is going, for example “Floor 2 – PC-12”."
          error={labelInvalid ? "A label of 1 to 80 characters is required." : null}
        >
          {({ id, describedBy }) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              autoComplete="off"
              value={label}
              onChange={(event) => setLabel(event.target.value)}
              invalid={labelInvalid}
            />
          )}
        </Field>

        <Field
          label="Lifetime (hours)"
          description="Between 1 and 720 hours (30 days)."
          error={parsedHours === null ? "Enter a whole number of hours between 1 and 720." : null}
        >
          {({ id, describedBy }) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              inputMode="numeric"
              value={hours}
              onChange={(event) => setHours(event.target.value)}
              invalid={parsedHours === null}
            />
          )}
        </Field>

        {error !== null && (
          <p role="alert" className="text-xs font-medium text-critical">
            {error}
          </p>
        )}
      </form>
    </Dialog>
  );
}
