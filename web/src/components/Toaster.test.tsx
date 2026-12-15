import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";

import { dismissAllToasts, toast } from "../lib/toast";
import { Toaster } from "./Toaster";

afterEach(() => {
  dismissAllToasts();
});

/**
 * The toast host's accessibility contract.
 *
 * A confirmation is announced politely and a failure interrupts, because that
 * is the difference between "saved" and "the change did not happen". A screen
 * reader user must also be able to dismiss the message without hunting for the
 * control with a pointer.
 */
describe("the toast host", () => {
  it("is an empty labelled region when there is nothing to say", () => {
    render(<Toaster />);

    expect(screen.getByRole("region", { name: "Notifications" })).toBeEmptyDOMElement();
  });

  it("announces a confirmation politely", () => {
    render(<Toaster />);

    act(() => {
      toast.success("Peripheral registered");
    });

    const status = screen.getByRole("status");
    expect(status).toHaveTextContent("Peripheral registered");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("announces a failure assertively", () => {
    render(<Toaster />);

    act(() => {
      toast.error("The peripheral could not be saved.");
    });

    expect(screen.getByRole("alert")).toHaveTextContent("The peripheral could not be saved.");
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("dismisses a notification from its own button", async () => {
    const user = userEvent.setup();
    render(<Toaster />);

    act(() => {
      toast.success("Peripheral registered");
    });

    await user.click(screen.getByRole("button", { name: "Dismiss notification" }));

    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });
});
