import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Dialog as GlisseDialog } from "glisse";
import { useState } from "react";

import { queryKeys } from "../../app/query";
import { api, ApiRequestError } from "../../lib/api/client";
import type { UserSummary } from "../../lib/api/schemas";
import { toast } from "../../lib/toast";
import { Button } from "../ui/button";

/**
 * Confirms deactivating an operator.
 *
 * Deactivation is immediate and signs the operator out everywhere. The account
 * stays in the list so its past actions remain attributable in the audit trail.
 */
export function DeactivateUserDialog({
  user,
  onOpenChange,
}: {
  user: UserSummary;
  onOpenChange: (open: boolean) => void;
}) {
  const queryClient = useQueryClient();
  const [error, setError] = useState<string | null>(null);

  const deactivate = useMutation({
    mutationFn: () => api.deactivateUser(user.id),
    onSuccess: async () => {
      toast.success(`${user.email} deactivated`);
      await queryClient.invalidateQueries({ queryKey: queryKeys.users });
      void queryClient.invalidateQueries({ queryKey: queryKeys.audit });
      onOpenChange(false);
    },
    onError: (failure) => {
      setError(
        failure instanceof ApiRequestError
          ? failure.message
          : "The operator could not be deactivated.",
      );
    },
  });

  return (
    <GlisseDialog
      open
      dismissible={!deactivate.isPending}
      onOpenChange={(open) => {
        if (!deactivate.isPending) onOpenChange(open);
      }}
      title="Deactivate operator"
      description={`${user.display_name} (${user.email})`}
      actions={
        <>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => onOpenChange(false)}
            disabled={deactivate.isPending}
          >
            Cancel
          </Button>
          <Button
            variant="danger"
            size="sm"
            onClick={() => {
              setError(null);
              deactivate.mutate();
            }}
            disabled={deactivate.isPending}
          >
            {deactivate.isPending ? "Deactivating…" : "Deactivate account"}
          </Button>
        </>
      }
    >
      <p className="text-sm leading-relaxed text-text">
        This signs the operator out on every device immediately. The account stays in the list and
        its email address cannot be used for a new account.
      </p>
      {error !== null && (
        <p role="alert" className="mt-4 text-xs font-medium text-critical">
          {error}
        </p>
      )}
    </GlisseDialog>
  );
}
