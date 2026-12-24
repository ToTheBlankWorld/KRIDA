import { Check, Copy } from "lucide-react";
import { useState } from "react";

import type { CreatedEnrollmentToken } from "../../lib/api/schemas";
import { formatDateTime } from "../../lib/format";
import { toast } from "../../lib/toast";
import { Button } from "../ui/button";
import { Dialog } from "../ui/app-dialog";
import { Field } from "../ui/field";
import { Input } from "../ui/input";

/**
 * Shows a newly created enrolment token once.
 *
 * The server stores only a digest, so closing this dialog discards the only
 * copy the browser will ever see. Losing it costs a new token, which is the
 * intended trade.
 */
export function TokenRevealDialog({
  created,
  onClose,
}: {
  created: CreatedEnrollmentToken;
  onClose: () => void;
}) {
  const [copied, setCopied] = useState(false);

  const copy = async () => {
    try {
      if (navigator.clipboard === undefined) {
        throw new Error("Clipboard unavailable");
      }
      await navigator.clipboard.writeText(created.token);
      setCopied(true);
      toast.success("Enrolment token copied");
    } catch {
      toast.error("Could not copy automatically. Select the token and copy it.");
    }
  };

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title="Enrolment token created"
      description={`For “${created.label}”. It expires ${formatDateTime(created.expires_at)}.`}
      footer={
        <>
          <Button variant="secondary" size="sm" onClick={() => void copy()}>
            {copied ? (
              <Check className="size-3.5" aria-hidden="true" />
            ) : (
              <Copy className="size-3.5" aria-hidden="true" />
            )}
            {copied ? "Copied" : "Copy token"}
          </Button>
          <Button size="sm" onClick={onClose}>
            Done
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <p className="rounded-lg border border-warning/40 bg-warning-soft/30 px-3 py-2.5 text-xs leading-relaxed text-text">
          Copy this token now. It is shown only once and cannot be retrieved after this dialog
          closes.
        </p>
        <Field
          label="Enrolment token"
          description="Paste it into the agent installer on the new gaming PC."
        >
          {({ id, describedBy }) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              readOnly
              spellCheck={false}
              value={created.token}
              onFocus={(event) => event.currentTarget.select()}
              className="font-mono text-xs"
            />
          )}
        </Field>
      </div>
    </Dialog>
  );
}
