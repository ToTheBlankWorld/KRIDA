import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { toast } from "../../lib/toast";

import { queryKeys } from "../../app/query";
import { api, ApiRequestError } from "../../lib/api/client";
import type { Asset, DeviceCategory } from "../../lib/api/schemas";
import { DEVICE_CATEGORIES } from "../../lib/api/schemas";
import { humanise } from "../../lib/format";
import { Button } from "../ui/button";
import { Dialog } from "../ui/app-dialog";
import { Field } from "../ui/field";
import { Input } from "../ui/input";
import { Textarea } from "../ui/textarea";
import { Select } from "../ui/toolbar";

/** A peripheral the fleet already reports, used to prefill a registration. */
export interface RegisterPrefill {
  deviceId: string;
  label: string;
  category: string;
  serial: string;
  pcId: string;
  pcName: string;
}

interface Draft {
  label: string;
  category: DeviceCategory;
  serial: string;
  notes: string;
  pcId: string;
}

function categoryOrOther(value: string | undefined): DeviceCategory {
  const match = value === undefined ? undefined : DEVICE_CATEGORIES.find((c) => c === value);
  return match ?? "other";
}

/**
 * Registers or edits one peripheral.
 *
 * Registration from a device the fleet reports is deliberately the same dialog:
 * the operator sees the label, category and serial the agent supplied before
 * saving, rather than a hidden prefill that produces an asset they did not
 * review. Fields the report cannot know — the venue's own label and notes — stay
 * editable.
 */
export function AssetDialog({
  asset,
  prefill,
  onOpenChange,
  onSaved,
}: {
  /**
   * Present when editing an existing asset. The dialog is mounted only while it
   * is open, so its draft is initialised once and never needs an effect to
   * resynchronise it with the row behind it.
   */
  asset?: Asset;
  /** Present when registering a device the fleet reports. */
  prefill?: RegisterPrefill;
  /** Called with `false` to close. The caller unmounts the dialog. */
  onOpenChange: (open: boolean) => void;
  onSaved?: (asset: Asset) => void;
}) {
  const queryClient = useQueryClient();
  const editing = asset !== undefined;
  const [draft, setDraft] = useState<Draft>(() =>
    asset !== undefined
      ? {
          label: asset.label,
          category: asset.category,
          serial: asset.serial ?? "",
          notes: asset.notes ?? "",
          pcId: asset.pc_id ?? "",
        }
      : {
          label: prefill?.label ?? "",
          category: categoryOrOther(prefill?.category),
          serial: prefill?.serial ?? "",
          notes: "",
          pcId: prefill?.pcId ?? "",
        },
  );
  const [labelError, setLabelError] = useState<string | null>(null);

  // The fleet is needed only to offer a PC at registration time. It is the same
  // cached query the fleet screen uses, so opening the dialog twice costs one
  // request.
  const pcs = useQuery({
    queryKey: queryKeys.pcs({ limit: 200 }),
    queryFn: () => api.pcs({ limit: 200 }),
    enabled: !editing,
  });

  const save = useMutation({
    mutationFn: async (): Promise<Asset> => {
      if (asset !== undefined) {
        return api.updateAsset(asset.id, {
          label: draft.label,
          category: draft.category,
          // An empty field clears the serial or the note; that is a deliberate
          // act, and sending "" is how the server is told about it.
          serial: draft.serial,
          notes: draft.notes,
        });
      }
      return api.registerAsset({
        label: draft.label,
        category: draft.category,
        serial: draft.serial === "" ? undefined : draft.serial,
        notes: draft.notes === "" ? undefined : draft.notes,
        pcId: draft.pcId === "" ? undefined : draft.pcId,
        deviceId: prefill?.deviceId,
      });
    },
    onSuccess: async (saved) => {
      toast.success(asset === undefined ? "Peripheral registered" : "Peripheral updated");
      await queryClient.invalidateQueries({ queryKey: ["inventory"] });
      await queryClient.invalidateQueries({ queryKey: ["pcs"] });
      await queryClient.invalidateQueries({ queryKey: ["pc"] });
      await queryClient.invalidateQueries({ queryKey: queryKeys.overview });
      onOpenChange(false);
      onSaved?.(saved);
    },
    onError: (error) => {
      toast.error(
        error instanceof ApiRequestError ? error.message : "The peripheral could not be saved.",
      );
    },
  });

  const label = draft.label.trim();
  const notesLength = draft.notes.length;
  const canSubmit =
    label.length > 0 && label.length <= 80 && notesLength <= 500 && !save.isPending;

  return (
    <Dialog
      open
      onOpenChange={(next) => {
        if (!save.isPending) onOpenChange(next);
      }}
      title={asset !== undefined ? `Edit ${asset.label}` : "Register a peripheral"}
      description={
        asset !== undefined
          ? "The serial number is what lets the register find this unit on any PC."
          : "Register equipment the venue owns. A serial number lets the fleet confirm where the unit is."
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
          <Button type="submit" form="asset-form" size="sm" disabled={!canSubmit}>
            {save.isPending ? "Saving…" : editing ? "Save changes" : "Register"}
          </Button>
        </>
      }
    >
      <form
        id="asset-form"
        className="space-y-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (!canSubmit) return;
          save.mutate();
        }}
      >
        <Field
          label="Label"
          description="How staff recognise the unit, for example KB-04."
          error={labelError}
        >
          {({ id, describedBy }) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              value={draft.label}
              maxLength={80}
              autoFocus
              invalid={labelError !== null}
              onChange={(event) => {
                setDraft((current) => ({ ...current, label: event.target.value }));
                setLabelError(null);
              }}
              onBlur={() => {
                if (draft.label.trim() === "") {
                  setLabelError("A label is required.");
                }
              }}
            />
          )}
        </Field>

        <div className="grid gap-4 sm:grid-cols-2">
          <Field
            label="Category"
            description="What kind of peripheral this is."
            descriptionClassName="sm:min-h-10"
          >
            {({ id, describedBy }) => (
              <Select
                id={id}
                describedBy={describedBy}
                label="Category"
                size="md"
                className="w-full"
                value={draft.category}
                onChange={(category) => setDraft((current) => ({ ...current, category }))}
                options={DEVICE_CATEGORIES.map((category) => ({
                  value: category,
                  label: humanise(category),
                }))}
              />
            )}
          </Field>

          <Field
            label="Serial number"
            descriptionClassName="sm:min-h-10"
            description={
              prefill !== undefined
                ? "Taken from the agent's report."
                : "Optional. Without one the register cannot confirm where it is."
            }
          >
            {({ id }) => (
              <Input
                id={id}
                value={draft.serial}
                maxLength={128}
                readOnly={prefill !== undefined && !editing}
                onChange={(event) =>
                  setDraft((current) => ({ ...current, serial: event.target.value }))
                }
                className="numeric"
              />
            )}
          </Field>
        </div>

        <Field label="Notes" description="Optional. Where it lives, what it looks like, when it was bought.">
          {({ id }) => (
            <Textarea
              id={id}
              value={draft.notes}
              maxLength={500}
              onChange={(event) =>
                setDraft((current) => ({ ...current, notes: event.target.value }))
              }
              invalid={notesLength > 500}
            />
          )}
        </Field>

        {!editing && prefill === undefined && (
          <Field label="Assign to" description="Leave unassigned to keep it in stock.">
            {({ id, describedBy }) => (
              <Select
                id={id}
                describedBy={describedBy}
                label="Assign to"
                size="md"
                className="w-full"
                value={draft.pcId}
                onChange={(pcId) => setDraft((current) => ({ ...current, pcId }))}
                options={[
                  { value: "", label: "Unassigned" },
                  ...(pcs.data?.pcs ?? []).map((pc) => ({
                    value: pc.id,
                    label: pc.name,
                  })),
                ]}
              />
            )}
          </Field>
        )}

        {!editing && prefill !== undefined && (
          <p className="rounded-md border border-border bg-surface-2 px-3 py-2 text-xs text-muted">
            Will be assigned to <span className="text-text">{prefill.pcName}</span>.
          </p>
        )}
      </form>
    </Dialog>
  );
}
