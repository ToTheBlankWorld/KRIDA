import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { createQueryClient } from "../../app/query";
import { api, ApiRequestError } from "../../lib/api/client";
import type * as ApiClient from "../../lib/api/client";
import { ImportDialog } from "./ImportDialog";

vi.mock("../../lib/api/client", async (importOriginal) => {
  const actual = await importOriginal<typeof ApiClient>();
  return {
    ...actual,
    api: {
      ...actual.api,
      importInventory: vi.fn(),
    },
  };
});

function renderDialog(onOpenChange = vi.fn()) {
  render(
    <QueryClientProvider client={createQueryClient()}>
      <ImportDialog onOpenChange={onOpenChange} />
    </QueryClientProvider>,
  );
  return { onOpenChange };
}

beforeEach(() => {
  vi.clearAllMocks();
  vi.mocked(api.importInventory).mockResolvedValue({
    imported: 2,
    assigned: 1,
    with_serial: 2,
  });
});

describe("ImportDialog", () => {
  it("sends the chosen CSV unchanged and closes after a successful import", async () => {
    const user = userEvent.setup();
    const { onOpenChange } = renderDialog();

    const template = screen.getByRole("link", { name: /Download template/ });
    expect(template).toHaveAttribute("href", "/api/v1/inventory/import-template");
    expect(template).toHaveAttribute("download");

    const csv = "label,category,serial,pc\nKB-01,keyboard,KB-01,Desk-1\nMS-01,mouse,,\n";
    const file = new File([csv], "stock.csv", { type: "text/csv" });
    await user.upload(screen.getByLabelText("CSV file"), file);

    await screen.findByText("Ready to import stock.csv.");
    await user.click(screen.getByRole("button", { name: "Import" }));

    await waitFor(() => {
      expect(api.importInventory).toHaveBeenCalledWith(csv);
    });
    await waitFor(() => {
      expect(onOpenChange).toHaveBeenCalledWith(false);
    });
  });

  it("keeps the dialog open and shows the server's row error", async () => {
    vi.mocked(api.importInventory).mockRejectedValue(
      new ApiRequestError(
        400,
        "invalid_import",
        "The import could not be saved: row 2: Unknown peripheral category.",
      ),
    );
    const user = userEvent.setup();
    const { onOpenChange } = renderDialog();

    const file = new File(["label,category\nKB-01,teapot\n"], "bad-category.csv", {
      type: "text/csv",
    });
    await user.upload(screen.getByLabelText("CSV file"), file);
    await screen.findByText("Ready to import bad-category.csv.");
    await user.click(screen.getByRole("button", { name: "Import" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "row 2: Unknown peripheral category.",
    );
    expect(onOpenChange).not.toHaveBeenCalled();
  });

  it("refuses invalid UTF-8 instead of importing replacement characters", async () => {
    const user = userEvent.setup();
    renderDialog();

    const file = new File([new Uint8Array([0xff, 0xfe, 0x00])], "binary.csv", {
      type: "text/csv",
    });
    await user.upload(screen.getByLabelText("CSV file"), file);

    expect(await screen.findByText(/could not be read as UTF-8 text/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Import" })).toBeDisabled();
    expect(api.importInventory).not.toHaveBeenCalled();
  });
});
