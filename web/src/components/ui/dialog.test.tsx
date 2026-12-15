import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import { Dialog } from "./dialog";

/**
 * A dialog opened from controlled state, without a `Dialog.Trigger`.
 *
 * The inventory Register button works this way: the dialog is mounted from
 * state, so Radix has no trigger ref to return focus to. The dialog itself
 * remembers the opener.
 */
function ControlledDialog() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Open dialog
      </button>
      {open && (
        <Dialog
          open
          onOpenChange={(next) => {
            if (!next) setOpen(false);
          }}
          title="Example dialog"
          description="Controlled dialog without a Radix trigger."
        >
          <input aria-label="Name" autoFocus />
        </Dialog>
      )}
    </>
  );
}

function TriggeredDialog() {
  return (
    <Dialog
      trigger={<button type="button">Open triggered dialog</button>}
      title="Triggered dialog"
      description="Dialog with a Radix trigger."
    >
      <button type="button">Inside action</button>
    </Dialog>
  );
}

describe("Dialog", () => {
  it("labels its content and moves focus inside when opened", async () => {
    const user = userEvent.setup();
    render(<ControlledDialog />);

    await user.click(screen.getByRole("button", { name: "Open dialog" }));

    const dialog = await screen.findByRole("dialog", { name: "Example dialog" });
    expect(dialog).toHaveAccessibleDescription("Controlled dialog without a Radix trigger.");
    expect(screen.getByRole("textbox", { name: "Name" })).toHaveFocus();
  });

  it("closes on Escape and returns focus to the control that opened it", async () => {
    const user = userEvent.setup();
    render(<ControlledDialog />);

    const opener = screen.getByRole("button", { name: "Open dialog" });
    await user.click(opener);
    await screen.findByRole("dialog", { name: "Example dialog" });

    await user.keyboard("{Escape}");

    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    await waitFor(() => {
      expect(opener).toHaveFocus();
    });
  });

  it("returns focus to its trigger after closing", async () => {
    const user = userEvent.setup();
    render(<TriggeredDialog />);

    const trigger = screen.getByRole("button", { name: "Open triggered dialog" });
    await user.click(trigger);
    await screen.findByRole("dialog", { name: "Triggered dialog" });

    await user.keyboard("{Escape}");

    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    await waitFor(() => {
      expect(trigger).toHaveFocus();
    });
  });
});
