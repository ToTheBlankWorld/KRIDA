import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { queryKeys } from "../../app/query";
import { api, ApiRequestError } from "../../lib/api/client";
import type { Role } from "../../lib/api/schemas";
import { toast } from "../../lib/toast";
import { Button } from "../ui/button";
import { Dialog } from "../ui/app-dialog";
import { Field } from "../ui/field";
import { Input } from "../ui/input";
import { Select } from "../ui/toolbar";

const ROLES: ReadonlyArray<{ value: Role; label: string }> = [
  { value: "viewer", label: "Viewer" },
  { value: "technician", label: "Technician" },
  { value: "manager", label: "Manager" },
  { value: "owner", label: "Owner" },
];

const ROLE_COPY: Record<Role, string> = {
  viewer: "Can see the fleet, alerts, sessions and records, but change nothing.",
  technician: "Also acknowledges alerts and manages inventory and enrolment tokens.",
  manager: "Also manages devices and alerts, but not accounts or venue settings.",
  owner: "Full control, including accounts and venue settings.",
};

/** Creates one operator account. The default role is the least privileged one. */
export function CreateUserDialog({
  onOpenChange,
}: {
  onOpenChange: (open: boolean) => void;
}) {
  const queryClient = useQueryClient();
  const [displayName, setDisplayName] = useState("");
  const [email, setEmail] = useState("");
  const [role, setRole] = useState<Role>("viewer");
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(null);

  const trimmedName = displayName.trim();
  const trimmedEmail = email.trim().toLowerCase();
  const nameLength = [...trimmedName].length;
  const nameInvalid = displayName.length > 0 && (nameLength === 0 || nameLength > 80);
  const emailInvalid =
    email.length > 0 &&
    (trimmedEmail.length === 0 ||
      trimmedEmail.length > 254 ||
      !trimmedEmail.includes("@") ||
      trimmedEmail.startsWith("@") ||
      trimmedEmail.endsWith("@"));
  const passwordInvalid =
    password.length > 0 && (password.length < 12 || password.length > 256);

  const create = useMutation({
    mutationFn: () =>
      api.createUser({
        email: trimmedEmail,
        displayName: trimmedName,
        password,
        role,
      }),
    onSuccess: async (created) => {
      toast.success(`Operator ${created.email} created`);
      await queryClient.invalidateQueries({ queryKey: queryKeys.users });
      void queryClient.invalidateQueries({ queryKey: queryKeys.audit });
      onOpenChange(false);
    },
    onError: (failure) => {
      setError(
        failure instanceof ApiRequestError
          ? failure.message
          : "The operator could not be created.",
      );
    },
  });

  const valid =
    nameLength > 0 &&
    nameLength <= 80 &&
    !emailInvalid &&
    trimmedEmail.length > 0 &&
    password.length >= 12 &&
    password.length <= 256 &&
    !create.isPending;

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!create.isPending) onOpenChange(open);
      }}
      title="New operator"
      description="Create an account for someone who signs in to this server."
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
          <Button type="submit" form="create-user-form" size="sm" disabled={!valid}>
            {create.isPending ? "Creating…" : "Create operator"}
          </Button>
        </>
      }
    >
      <form
        id="create-user-form"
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
          label="Display name"
          error={nameInvalid ? "A display name of 1 to 80 characters is required." : null}
        >
          {({ id, describedBy }) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              autoComplete="off"
              value={displayName}
              onChange={(event) => setDisplayName(event.target.value)}
              invalid={nameInvalid}
            />
          )}
        </Field>

        <Field
          label="Email"
          description="Used to sign in. It is matched without regard to letter case."
          error={emailInvalid ? "A valid email address is required." : null}
        >
          {({ id, describedBy }) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              type="email"
              autoComplete="off"
              value={email}
              onChange={(event) => setEmail(event.target.value)}
              invalid={emailInvalid}
            />
          )}
        </Field>

        <Field label="Role" description={ROLE_COPY[role]}>
          {({ id, describedBy }) => (
            <Select
              id={id}
              describedBy={describedBy}
              label="Role"
              size="md"
              className="w-full"
              value={role}
              onChange={setRole}
              options={ROLES}
            />
          )}
        </Field>

        <Field
          label="Initial password"
          description="Between 12 and 256 characters. Share it securely and ask the operator to change it after signing in."
          error={
            passwordInvalid
              ? "The password must be between 12 and 256 characters."
              : null
          }
        >
          {({ id, describedBy }) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              type="password"
              autoComplete="new-password"
              value={password}
              onChange={(event) => setPassword(event.target.value)}
              invalid={passwordInvalid}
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
