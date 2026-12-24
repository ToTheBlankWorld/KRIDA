import { useMutation } from "@tanstack/react-query";
import { useState } from "react";

import { api, ApiRequestError } from "../../lib/api/client";
import { toast } from "../../lib/toast";
import { Button } from "../ui/button";
import { Dialog } from "../ui/app-dialog";
import { Field } from "../ui/field";
import { Input } from "../ui/input";

/**
 * Self-service password change.
 *
 * The current password is required even though the operator is already signed
 * in: a stolen session alone must not be enough to take the account over. On
 * success the server keeps this session and signs every other one out.
 */
export function ChangePasswordDialog({
  onOpenChange,
}: {
  onOpenChange: (open: boolean) => void;
}) {
  const [current, setCurrent] = useState("");
  const [next, setNext] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState<string | null>(null);

  const change = useMutation({
    mutationFn: () => api.changePassword(current, next),
    onSuccess: () => {
      toast.success("Password changed. Other sessions were signed out.");
      onOpenChange(false);
    },
    onError: (failure) => {
      setError(
        failure instanceof ApiRequestError
          ? failure.message
          : "The password could not be changed.",
      );
    },
  });

  const tooShort = next.length > 0 && next.length < 12;
  const tooLong = next.length > 256;
  const mismatch = confirm.length > 0 && confirm !== next;
  const valid =
    current.length > 0 &&
    next.length >= 12 &&
    next.length <= 256 &&
    confirm === next &&
    !change.isPending;

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!change.isPending) onOpenChange(open);
      }}
      title="Change password"
      description="Confirm your current password, then choose a new one. Other devices will be signed out."
      footer={
        <>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => onOpenChange(false)}
            disabled={change.isPending}
          >
            Cancel
          </Button>
          <Button type="submit" form="change-password-form" size="sm" disabled={!valid}>
            {change.isPending ? "Changing…" : "Change password"}
          </Button>
        </>
      }
    >
      <form
        id="change-password-form"
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (valid) {
            setError(null);
            change.mutate();
          }
        }}
      >
        <Field label="Current password">
          {({ id, describedBy }) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              type="password"
              autoComplete="current-password"
              value={current}
              onChange={(event) => setCurrent(event.target.value)}
            />
          )}
        </Field>

        <Field
          label="New password"
          description="Between 12 and 256 characters. It must differ from the current password."
          error={
            tooShort || tooLong ? "The password must be between 12 and 256 characters." : null
          }
        >
          {({ id, describedBy }) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              type="password"
              autoComplete="new-password"
              value={next}
              onChange={(event) => setNext(event.target.value)}
              invalid={tooShort || tooLong}
            />
          )}
        </Field>

        <Field
          label="Confirm new password"
          error={mismatch ? "The new passwords do not match." : null}
        >
          {({ id, describedBy }) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              type="password"
              autoComplete="new-password"
              value={confirm}
              onChange={(event) => setConfirm(event.target.value)}
              invalid={mismatch}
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
