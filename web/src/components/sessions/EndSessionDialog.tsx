import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { useTheme } from "../../app/theme";
import { api, ApiRequestError } from "../../lib/api/client";
import type { CustomerSession } from "../../lib/api/schemas";
import { formatSeconds } from "../../lib/format";
import { toast } from "../../lib/toast";
import { Checkbox as GlassCheckbox } from "../liquid-glass/controls/Checkbox";
import { GlassSlideToConfirm } from "../liquid-glass/glass-slide-to-confirm";
import { Button } from "../ui/button";
import { Dialog } from "../ui/app-dialog";
import { Field } from "../ui/field";
import { Textarea } from "../ui/textarea";
import { Select } from "../ui/toolbar";

const REASONS = [
  { value: "customer_left", label: "Customer left" },
  { value: "operator_ended", label: "Ended by staff" },
] as const;

type Reason = (typeof REASONS)[number]["value"];

/**
 * Closes a rental.
 *
 * Ending is the moment the desk's equipment check runs: every unit assigned to
 * the machine is looked for one last time, and anything that is missing raises
 * an alert linked to this session. The dialog says so, because "end session"
 * reads like bookkeeping rather than a check.
 *
 * There is no "PC went offline" option. That reason is the server's own
 * conclusion from a silent agent; an operator closing a session says what they
 * actually know.
 */
export function EndSessionDialog({
  session,
  onOpenChange,
}: {
  session: CustomerSession;
  onOpenChange: (open: boolean) => void;
}) {
  const queryClient = useQueryClient();
  const { theme } = useTheme();
  const accent = theme === "dark" ? "#60a5fa" : "#1d5fd1";
  const [reason, setReason] = useState<Reason>("customer_left");
  const [note, setNote] = useState("");
  const [verified, setVerified] = useState(false);

  const end = useMutation({
    mutationFn: () => api.endSession(session.id, reason, note.trim() === "" ? undefined : note.trim()),
    onSuccess: async (saved) => {
      toast.success(
        `${saved.customer} ended after ${formatSeconds(saved.duration_secs)}${
          saved.end_reason_label === null ? "" : ` — ${saved.end_reason_label.toLowerCase()}`
        }`,
      );
      await queryClient.invalidateQueries({ queryKey: ["sessions"] });
      await queryClient.invalidateQueries({ queryKey: ["session"] });
      await queryClient.invalidateQueries({ queryKey: ["pcs"] });
      await queryClient.invalidateQueries({ queryKey: ["pc"] });
      await queryClient.invalidateQueries({ queryKey: ["alerts"] });
      await queryClient.invalidateQueries({ queryKey: ["overview"] });
      onOpenChange(false);
    },
    onError: (error) => {
      toast.error(
        error instanceof ApiRequestError ? error.message : "The session could not be ended.",
      );
    },
  });

  return (
    <Dialog
      open
      onOpenChange={(next) => {
        if (!end.isPending) onOpenChange(next);
      }}
      title={`End ${session.customer}`}
      description={`${session.pc_name} has been rented for ${formatSeconds(session.duration_secs)}.`}
      footer={
        <Button
          variant="secondary"
          size="sm"
          onClick={() => onOpenChange(false)}
          disabled={end.isPending}
        >
          Cancel
        </Button>
      }
    >
      <form
        id="end-session-form"
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
        }}
      >
        <Field label="Reason" description="Recorded on the session and in the audit trail.">
          {({ id, describedBy }) => (
            <Select
              id={id}
              describedBy={describedBy}
              label="Reason"
              size="md"
              className="w-full"
              value={reason}
              onChange={setReason}
              options={REASONS}
            />
          )}
        </Field>

        <Field
          label="Note"
          description="Optional. What happened, in the words the next shift needs."
        >
          {({ id, describedBy }) => (
            <Textarea
              id={id}
              aria-describedby={describedBy}
              value={note}
              onChange={(event) => setNote(event.target.value)}
              placeholder="Customer left without the keyboard"
              maxLength={500}
            />
          )}
        </Field>

        <p className="text-xs leading-relaxed text-muted">
          Ending runs the equipment check for this desk. A unit that the register expects here and
          the fleet cannot see raises an alert; nothing is done to the PC itself.
        </p>

        <div className="rounded-[10px] border border-border-strong bg-bg/60 px-1 py-1">
          <GlassCheckbox
            checked={verified}
            onChange={setVerified}
            label={`I checked the desk and equipment at ${session.pc_name}.`}
            description="The equipment check runs when this session ends."
            theme={theme}
            color={accent}
            size="sm"
            disabled={end.isPending}
          />
        </div>

        <div className="krida-slide">
          <GlassSlideToConfirm
            size="md"
            fillClassName="bg-accent text-accent-text"
            pendingLabel="Ending"
            successLabel="Ended"
            errorLabel="Not ended — slide to try again"
            disabled={!verified || end.isPending}
            onConfirm={() => end.mutateAsync()}
            className="w-full"
          >
            Slide to end session
          </GlassSlideToConfirm>
        </div>
      </form>
    </Dialog>
  );
}
