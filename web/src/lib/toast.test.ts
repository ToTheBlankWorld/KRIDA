import { act } from "@testing-library/react";

import { dismissAllToasts, toast } from "./toast";

/**
 * The notifier wrapper over Liquid Glass UI's toast queue.
 *
 * Blank messages are refused instead of producing an empty glass pane; real
 * messages are handed to the library, which owns the queue and timers.
 */
describe("the toast wrapper", () => {
  afterEach(() => {
    act(() => {
      dismissAllToasts();
    });
  });

  it("returns an id for a confirmation and ignores a blank message", () => {
    const id = toast.success("Peripheral registered");
    expect(typeof id).toBe("string");
    expect(id).not.toBe("");

    expect(toast.error("   ")).toBeNull();
    expect(toast.info("")).toBeNull();
    expect(toast.warning("  ")).toBeNull();
  });

  it("clears the queue without throwing when it is already empty", () => {
    toast.success("Saved");
    toast.error("Failed");
    expect(() => dismissAllToasts()).not.toThrow();
    expect(() => dismissAllToasts()).not.toThrow();
  });
});
