import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { queryKeys } from "../../app/query";
import { api, ApiRequestError } from "../../lib/api/client";
import type { CustomerSession } from "../../lib/api/schemas";
import { toast } from "../../lib/toast";
import { GlassSelect } from "../liquid-glass/glass-select";
import { Button } from "../ui/button";
import { Dialog } from "../ui/app-dialog";
import { Field } from "../ui/field";
import { Input } from "../ui/input";
import { Select } from "../ui/toolbar";

/** The lengths the venue sells, in minutes. `""` is an open-ended rental. */
const DURATIONS = ["", "30", "60", "90", "120", "180", "240"] as const;

function durationLabel(minutes: string): string {
  if (minutes === "") return "Open-ended";
  return `${minutes} min`;
}

/**
 * Opens a rental.
 *
 * The customer is a label the operator types, not an account: KRIDA has no
 * customer identity, so there is nothing to authenticate and nothing the person
 * at the machine can use to change or end their own session (D-050). That is
 * why this dialog captures a desk-side description rather than a login.
 *
 * The PC can be fixed by the caller — the PC detail screen starts a session for
 * the machine in front of the operator — or chosen from the whole fleet here.
 */
export function StartSessionDialog({
  pcId: fixedPcId,
  pcName,
  onOpenChange,
  onStarted,
}: {
  /** Starts the session for this PC and hides the fleet picker. */
  pcId?: string;
  pcName?: string;
  onOpenChange: (open: boolean) => void;
  onStarted?: (session: CustomerSession) => void;
}) {
  const queryClient = useQueryClient();
  const [pcId, setPcId] = useState(fixedPcId ?? "");
  const [customer, setCustomer] = useState("");
  const [minutes, setMinutes] = useState<string>("60");
  const [error, setError] = useState<string | null>(null);

  const pcs = useQuery({
    queryKey: queryKeys.pcs({ limit: 200, status: "all" }),
    queryFn: () => api.pcs({ limit: 200, status: "all" }),
    // The fleet picker is only needed when the caller did not name a machine.
    enabled: fixedPcId === undefined,
  });

  const start = useMutation({
    mutationFn: () =>
      api.startSession({
        pcId,
        customer,
        minutes: minutes === "" ? undefined : Number(minutes),
      }),
    onSuccess: async (session) => {
      toast.success(`${session.customer} started on ${session.pc_name}`);
      await queryClient.invalidateQueries({ queryKey: ["sessions"] });
      await queryClient.invalidateQueries({ queryKey: ["session"] });
      await queryClient.invalidateQueries({ queryKey: ["pcs"] });
      await queryClient.invalidateQueries({ queryKey: ["pc"] });
      await queryClient.invalidateQueries({ queryKey: ["overview"] });
      onOpenChange(false);
      onStarted?.(session);
    },
    onError: (failure) => {
      // A desk that is already rented is the ordinary mistake here, so the
      // message has to say which machine rather than only that it failed.
      const message =
        failure instanceof ApiRequestError ? failure.message : "The session could not be started.";
      setError(message);
    },
  });

  const chosen = fixedPcId !== undefined ? (pcName ?? "this PC") : undefined;
  const canSubmit = pcId !== "" && customer.trim().length > 0 && !start.isPending;

  return (
    <Dialog
      open
      onOpenChange={(next) => {
        if (!start.isPending) onOpenChange(next);
      }}
      title={chosen === undefined ? "Start a session" : `Start a session on ${chosen}`}
      description="A session records who is sitting at the machine and for how long. It does not restrict the PC."
      footer={
        <>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => onOpenChange(false)}
            disabled={start.isPending}
          >
            Cancel
          </Button>
          <Button type="submit" form="start-session-form" size="sm" disabled={!canSubmit}>
            {start.isPending ? "Starting…" : "Start session"}
          </Button>
        </>
      }
    >
      <form
        id="start-session-form"
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (canSubmit) {
            setError(null);
            start.mutate();
          }
        }}
      >
        {fixedPcId === undefined && (
          <Field
            label="PC"
            description="Every enrolled machine, online or not."
            error={pcs.error === null || pcs.error === undefined ? null : "The fleet could not be read."}
          >
            {({ id, describedBy }) => (
              <Select
                id={id}
                describedBy={describedBy}
                label="PC"
                size="md"
                className="w-full"
                value={pcId}
                onChange={setPcId}
                options={[
                  { value: "", label: pcs.isPending ? "Loading the fleet…" : "Choose a PC" },
                  ...(pcs.data?.pcs ?? []).map((pc) => ({
                    value: pc.id,
                    label: `${pc.name}${pc.status === "offline" ? " (offline)" : ""}`,
                  })),
                ]}
              />
            )}
          </Field>
        )}

        <Field
          label="Customer"
          description="A desk or a name. It is a label on the record, not an account."
          error={error}
        >
          {({ id, describedBy }) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              value={customer}
              onChange={(event) => setCustomer(event.target.value)}
              placeholder="Table 7 — Alex"
              autoComplete="off"
              maxLength={80}
              invalid={error !== null}
            />
          )}
        </Field>

        <div className="krida-glass-select">
          <GlassSelect
            label="Booked length"
            size="md"
            value={minutes === "" ? "open" : minutes}
            onValueChange={(next) => setMinutes(next === null || next === "open" ? "" : next)}
            options={DURATIONS.map((value) => ({
              value: value === "" ? "open" : value,
              label: durationLabel(value),
            }))}
            className="w-full"
          />
          <p className="mt-1.5 px-1 text-xs leading-relaxed text-muted">
            The desk can extend an open rental at any time.
          </p>
        </div>
      </form>
    </Dialog>
  );
}
