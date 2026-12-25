import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Download, Upload } from "lucide-react";
import { useRef, useState } from "react";
import { toast } from "../../lib/toast";

import { queryKeys } from "../../app/query";
import { api, ApiRequestError, inventoryTemplatePath } from "../../lib/api/client";
import { plural } from "../../lib/format";
import { Button } from "../ui/button";
import { GlassLinkButton } from "../ui/glass-link-button";
import { Dialog } from "../ui/app-dialog";
import { Field } from "../ui/field";

/** Matches the server's request-body cap for an import file. */
const MAX_IMPORT_BYTES = 512 * 1024;

/**
 * Imports new peripherals from a CSV file.
 *
 * The file is read in the browser and sent as raw `text/csv`, not converted to
 * JSON: the server validates the content type and parses the same RFC 4180 text
 * an operator saved from a spreadsheet. Validation errors quote row numbers, so
 * they stay in the dialog where the operator can fix the file instead of
 * vanishing as a toast.
 */
export function ImportDialog({ onOpenChange }: { onOpenChange: (open: boolean) => void }) {
  const queryClient = useQueryClient();
  const [fileName, setFileName] = useState<string | null>(null);
  const [csv, setCsv] = useState<string | null>(null);
  const [fileError, setFileError] = useState<string | null>(null);
  const [submitError, setSubmitError] = useState<string | null>(null);
  const readSequence = useRef(0);

  const importCsv = useMutation({
    mutationFn: (text: string) => api.importInventory(text),
    onSuccess: async (result) => {
      toast.success(`Imported ${plural(result.imported, "peripheral")}`);
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ["inventory"] }),
        queryClient.invalidateQueries({ queryKey: ["pcs"] }),
        queryClient.invalidateQueries({ queryKey: ["pc"] }),
        queryClient.invalidateQueries({ queryKey: queryKeys.overview }),
      ]);
      onOpenChange(false);
    },
    onError: (error) => {
      setSubmitError(
        error instanceof ApiRequestError ? error.message : "The file could not be imported.",
      );
    },
  });

  const selectFile = async (file: File | undefined) => {
    readSequence.current += 1;
    const sequence = readSequence.current;
    setSubmitError(null);
    setFileError(null);
    setCsv(null);
    setFileName(file?.name ?? null);
    if (file === undefined) return;

    if (file.size > MAX_IMPORT_BYTES) {
      setFileError("The file is larger than 512 KiB. Split it into smaller files and try again.");
      return;
    }
    try {
      const buffer = await file.arrayBuffer();
      if (readSequence.current !== sequence) return;
      // `File.text()` replaces malformed bytes with U+FFFD instead of failing,
      // so an invalid file would look importable and store replacement
      // characters. Decode strictly here so the operator sees the same UTF-8
      // rule the server enforces.
      const text = new TextDecoder("utf-8", { fatal: true }).decode(buffer);
      setCsv(text);
    } catch {
      if (readSequence.current !== sequence) return;
      setFileError("The file could not be read as UTF-8 text.");
    }
  };

  const canSubmit = csv !== null && !importCsv.isPending;

  return (
    <Dialog
      open
      onOpenChange={(next) => {
        if (!importCsv.isPending) onOpenChange(next);
      }}
      title="Import peripherals"
      description="Add new units from a CSV file. Every row is checked before anything is saved; a file with one bad row imports nothing."
      size="lg"
      footer={
        <>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => onOpenChange(false)}
            disabled={importCsv.isPending}
          >
            Cancel
          </Button>
          <Button
            size="sm"
            disabled={!canSubmit}
            onClick={() => {
              if (csv === null) return;
              setSubmitError(null);
              importCsv.mutate(csv);
            }}
          >
            <Upload className="size-3.5" aria-hidden="true" />
            {importCsv.isPending ? "Importing…" : "Import"}
          </Button>
        </>
      }
    >
      <div className="space-y-4">
        <div className="rounded-lg border border-border bg-surface-2/50 p-3 text-xs leading-relaxed text-muted">
          <p className="text-text">Columns</p>
          <p className="mt-1">
            <span className="numeric">label</span> and <span className="numeric">category</span> are
            required. <span className="numeric">serial</span>, <span className="numeric">notes</span>{" "}
            and <span className="numeric">pc</span> are optional. Leave{" "}
            <span className="numeric">pc</span> blank to keep a unit in stock; otherwise it must
            match one enrolled PC&apos;s name. At most 1,000 rows.
          </p>
          <p className="mt-2">
            An import only adds units; it never edits an existing row. Start from the template rather
            than an export, which carries extra derived columns.
          </p>
          <GlassLinkButton variant="secondary" size="sm" className="mt-3">
            <a href={inventoryTemplatePath()} download>
              <Download className="size-3.5" aria-hidden="true" />
              Download template
            </a>
          </GlassLinkButton>
        </div>

        <Field
          label="CSV file"
          description="UTF-8 text, up to 512 KiB. Quoted fields may contain commas, quotes and line breaks."
          error={fileError}
        >
          {({ id, describedBy }) => (
            <input
              id={id}
              aria-describedby={describedBy}
              type="file"
              accept=".csv,text/csv"
              className="block w-full cursor-pointer rounded-lg border border-border bg-surface px-3 py-2 text-xs text-muted file:mr-3 file:rounded-md file:border-0 file:bg-surface-2 file:px-3 file:py-1.5 file:text-xs file:font-medium file:text-text hover:border-border-strong focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus/35"
              onChange={(event) => {
                const input = event.currentTarget;
                void selectFile(input.files?.[0]).then(() => {
                  // Allow the operator to pick the same file again after
                  // fixing it outside the browser.
                  input.value = "";
                });
              }}
            />
          )}
        </Field>

        {fileName !== null && (
          <p className="text-xs text-muted" role="status">
            {csv !== null ? `Ready to import ${fileName}.` : `Selected ${fileName}.`}
          </p>
        )}

        {submitError !== null && (
          <p
            className="rounded-lg border border-critical/40 bg-critical/5 px-3 py-2 text-xs font-medium text-critical"
            role="alert"
          >
            {submitError}
          </p>
        )}
      </div>
    </Dialog>
  );
}
