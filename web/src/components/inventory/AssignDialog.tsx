import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { toast } from "../../lib/toast";

import { queryKeys } from "../../app/query";
import { api, ApiRequestError } from "../../lib/api/client";
import type { Asset } from "../../lib/api/schemas";
import { Button } from "../ui/button";
import { Dialog } from "../ui/app-dialog";
import { Field } from "../ui/field";
import { Select } from "../ui/toolbar";

/**
 * Assigns a peripheral to a gaming PC.
 *
 * The PC list is every machine the server knows, including offline ones: a unit
 * is assigned to where it belongs, not only to where it is currently reporting.
 * If the fleet sees the serial somewhere else, the register says so on the next
 * read rather than refusing the assignment, because the operator's intent is the
 * record and the observation is the disagreement they came to fix.
 */
export function AssignDialog({
  asset,
  onOpenChange,
  onSaved,
}: {
  asset: Asset;
  /** Called with `false` to close. The caller unmounts the dialog. */
  onOpenChange: (open: boolean) => void;
  onSaved?: (asset: Asset) => void;
}) {
  const queryClient = useQueryClient();
  // Mounted only while it is open, so the current assignment is the initial
  // value; no effect has to copy it in after the first render.
  const [pcId, setPcId] = useState(asset.pc_id ?? "");

  const pcs = useQuery({
    queryKey: queryKeys.pcs({ limit: 200 }),
    queryFn: () => api.pcs({ limit: 200 }),
  });

  const assign = useMutation({
    mutationFn: () => api.assignAsset(asset.id, pcId),
    onSuccess: async (saved) => {
      toast.success(`${saved.label} assigned to ${saved.pc_name ?? "the PC"}`);
      await queryClient.invalidateQueries({ queryKey: ["inventory"] });
      await queryClient.invalidateQueries({ queryKey: ["pcs"] });
      await queryClient.invalidateQueries({ queryKey: ["pc"] });
      onOpenChange(false);
      onSaved?.(saved);
    },
    onError: (error) => {
      toast.error(
        error instanceof ApiRequestError ? error.message : "The peripheral could not be assigned.",
      );
    },
  });

  return (
    <Dialog
      open
      onOpenChange={(next) => {
        if (!assign.isPending) onOpenChange(next);
      }}
      title={`Assign ${asset.label}`}
      description={
        asset.observation === "moved"
          ? `The fleet currently reports this serial on ${asset.seen_pc_name ?? "another PC"}.`
          : "The register records where the unit belongs. The fleet records where it is."
      }
      footer={
        <>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => onOpenChange(false)}
            disabled={assign.isPending}
          >
            Cancel
          </Button>
          <Button
            type="submit"
            form="assign-form"
            size="sm"
            disabled={pcId === "" || assign.isPending || pcId === asset.pc_id}
          >
            {assign.isPending ? "Assigning…" : "Assign"}
          </Button>
        </>
      }
    >
      <form
        id="assign-form"
        onSubmit={(event) => {
          event.preventDefault();
          if (pcId !== "") assign.mutate();
        }}
      >
        <Field label="PC" description="Every enrolled machine, online or not.">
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
      </form>
    </Dialog>
  );
}
