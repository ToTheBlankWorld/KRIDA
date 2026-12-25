import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { dismissAllToasts, toast } from "../lib/toast";
import { Toaster } from "./Toaster";

afterEach(() => {
  act(() => {
    dismissAllToasts();
  });
});

/**
 * The toast host's accessibility contract.
 *
 * Confirmations are announced politely and failures assertively; the message
 * lives in Liquid Glass UI's live region, the visible stack is capped at three
 * cards, and every card can be dismissed from its own control or Escape.
 */
describe("the toast host", () => {
  it("exposes no notification landmark when there is nothing to say", () => {
    render(<Toaster />);

    expect(screen.queryByRole("region", { name: "Notifications" })).not.toBeInTheDocument();
  });

  it("announces a confirmation politely", async () => {
    render(<Toaster />);

    act(() => {
      toast.success("Peripheral registered");
    });

    const region = await screen.findByRole("region", { name: "Notifications" });
    expect(within(region).getByText("Peripheral registered")).toBeInTheDocument();
    await waitFor(
      () => {
        expect(screen.getByRole("status")).toHaveTextContent("Peripheral registered");
      },
      { timeout: 1500 },
    );
    expect(screen.getByRole("alert")).not.toHaveTextContent("Peripheral registered");
  });

  it("announces a failure assertively", async () => {
    render(<Toaster />);

    act(() => {
      toast.error("The peripheral could not be saved.");
    });

    await waitFor(
      () => {
        expect(screen.getByRole("alert")).toHaveTextContent("The peripheral could not be saved.");
      },
      { timeout: 1500 },
    );
    const region = await screen.findByRole("region", { name: "Notifications" });
    expect(within(region).getByText("The peripheral could not be saved.")).toBeInTheDocument();
    expect(screen.getByRole("status")).not.toHaveTextContent(
      "The peripheral could not be saved.",
    );
  });

  it("trims the message before it reaches the glass card", async () => {
    render(<Toaster />);

    act(() => {
      toast.info("  Sync finished  ");
    });

    expect(await screen.findByText("Sync finished")).toBeInTheDocument();
  });

  it("keeps at most three cards visible in the stack", async () => {
    render(<Toaster />);

    act(() => {
      for (const message of ["one", "two", "three", "four"]) toast.success(message);
    });

    expect(await screen.findByText("four")).toBeInTheDocument();
    expect(screen.getByText("three")).toBeInTheDocument();
    expect(screen.getByText("two")).toBeInTheDocument();
    expect(screen.queryByText("one")).not.toBeInTheDocument();
  });

  it("dismisses a notification from its own close action", async () => {
    const user = userEvent.setup();
    render(<Toaster />);

    act(() => {
      toast.success("Peripheral registered");
    });
    const region = await screen.findByRole("region", { name: "Notifications" });

    await user.click(within(region).getByRole("button", { name: /dismiss|close/i }));

    await waitFor(
      () => {
        expect(screen.queryByRole("region", { name: "Notifications" })).not.toBeInTheDocument();
      },
      { timeout: 1500 },
    );
  });

  it("dismisses the focused toast with Escape", async () => {
    const user = userEvent.setup();
    render(<Toaster />);

    act(() => {
      toast.success("Peripheral registered");
    });
    const region = await screen.findByRole("region", { name: "Notifications" });
    const item = within(region).getByText("Peripheral registered").closest("li");
    expect(item).not.toBeNull();
    act(() => {
      item?.focus();
    });

    await user.keyboard("{Escape}");

    await waitFor(
      () => {
        expect(screen.queryByRole("region", { name: "Notifications" })).not.toBeInTheDocument();
      },
      { timeout: 1500 },
    );
  });
});
