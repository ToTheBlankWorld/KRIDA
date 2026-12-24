import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { api, ApiRequestError } from "../../lib/api/client";
import type { CustomerSession } from "../../lib/api/schemas";
import { formatDate, formatDateTime } from "../../lib/format";
import { EXTENSION_MINUTES } from "../../lib/session";
import { toast } from "../../lib/toast";
import { Button } from "../ui/button";
import { Dialog } from "../ui/app-dialog";
import { Field } from "../ui/field";
import { Select } from "../ui/toolbar";

const INCREMENTS = ["15", "30", "45", "60", "120"] as const;

/**
 * Moves a rental's booked end.
 *
 * Extending adds to the current booked end, not to the current time, which is
 * what the front desk means by "another hour": a session that ran five minutes
 * over does not silently lose those five minutes.
 */
export function ExtendSessionDialog({
  session,
  onOpenChange,
}: {
  session: CustomerSession;
  onOpenChange: (open: boolean) => void;
}) {
  const queryClient = useQueryClient();
  const [minutes, setMinutes] = useState<string>(String(EXTENSION_MINUTES));

  const extend = useMutation({
    mutationFn: () => api.extendSession(session.id, Number(minutes)),
    onSuccess: async (saved) => {
      toast.success(
        `${saved.pc_name} now booked until ${formatDateTime(saved.planned_end_at)}`,
      );
      await queryClient.invalidateQueries({ queryKey: ["sessions"] });
      await queryClient.invalidateQueries({ queryKey: ["session"] });
      await queryClient.invalidateQueries({ queryKey: ["pc"] });
      onOpenChange(false);
    },
    onError: (error) => {
      toast.error(
        error instanceof ApiRequestError ? error.message : "The session could not be extended.",
      );
    },
  });

  return (
    <Dialog
      open
      onOpenChange={(next) => {
        if (!extend.isPending) onOpenChange(next);
      }}
      title={`Extend ${session.customer}`}
      description={`${session.pc_name} is booked until ${formatDateTime(session.planned_end_at)}.`}
      footer={
        <>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => onOpenChange(false)}
            disabled={extend.isPending}
          >
            Cancel
          </Button>
          <Button
            type="submit"
            form="extend-session-form"
            size="sm"
            disabled={extend.isPending}
          >
            {extend.isPending ? "Extending…" : "Extend"}
          </Button>
        </>
      }
    >
      <form
        id="extend-session-form"
        onSubmit={(event) => {
          event.preventDefault();
          extend.mutate();
        }}
      >
        <Field
          label="Add"
          description={
            session.planned_end_at === null
              ? `This rental had no booked end (started ${formatDate(session.started_at)}). Adding time books one.`
              : "Added to the booked end, not to the current time."
          }
        >
          {({ id, describedBy }) => (
            <Select
              id={id}
              describedBy={describedBy}
              label="Add"
              size="md"
              className="w-full"
              value={minutes}
              onChange={setMinutes}
              options={INCREMENTS.map((value) => ({ value, label: `${value} minutes` }))}
            />
          )}
        </Field>
      </form>
    </Dialog>
  );
}
