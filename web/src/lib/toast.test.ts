import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import {
  dismissAllToasts,
  dismissToast,
  getToasts,
  pauseToast,
  pushToast,
  resumeToast,
  subscribe,
  toast,
} from "./toast";

/**
 * The notifier's contract.
 *
 * The interesting behaviour is time: a confirmation leaves on its own, an error
 * stays long enough to be read, and hovering holds the message open. Each test
 * drives the clock explicitly, so none of them sleeps.
 */
beforeEach(() => {
  vi.useFakeTimers();
  dismissAllToasts();
});

afterEach(() => {
  dismissAllToasts();
  vi.useRealTimers();
});

describe("the toast store", () => {
  it("shows the newest notification first", () => {
    toast.success("first");
    toast.error("second");

    expect(getToasts().map((item) => item.message)).toEqual(["second", "first"]);
  });

  it("keeps at most three notifications", () => {
    for (const message of ["one", "two", "three", "four"]) toast.info(message);

    const messages = getToasts().map((item) => item.message);
    expect(messages).toEqual(["four", "three", "two"]);
  });

  it("ignores a blank message instead of rendering an empty box", () => {
    expect(pushToast("error", "   ")).toBeNull();
    expect(getToasts()).toHaveLength(0);
  });

  it("dismisses a confirmation after five seconds and an error after nine", () => {
    toast.success("saved");
    vi.advanceTimersByTime(4_999);
    expect(getToasts()).toHaveLength(1);
    vi.advanceTimersByTime(1);
    expect(getToasts()).toHaveLength(0);

    toast.error("failed");
    vi.advanceTimersByTime(5_000);
    expect(getToasts()).toHaveLength(1);
    vi.advanceTimersByTime(4_000);
    expect(getToasts()).toHaveLength(0);
  });

  it("holds a notification open while the pointer is inside it", () => {
    const id = toast.success("saved");
    expect(id).not.toBeNull();

    pauseToast(id as number);
    vi.advanceTimersByTime(60_000);
    expect(getToasts()).toHaveLength(1);

    resumeToast(id as number);
    vi.advanceTimersByTime(5_000);
    expect(getToasts()).toHaveLength(0);
  });

  it("removes only the notification that was dismissed", () => {
    const first = toast.success("kept") as number;
    const second = toast.error("dropped") as number;

    dismissToast(second);

    expect(getToasts().map((item) => item.id)).toEqual([first]);
    // Dismissing it twice is harmless.
    dismissToast(second);
  });

  it("tells subscribers about a change until they unsubscribe", () => {
    const listener = vi.fn();
    const unsubscribe = subscribe(listener);

    toast.info("one");
    expect(listener).toHaveBeenCalledTimes(1);

    unsubscribe();
    toast.info("two");
    expect(listener).toHaveBeenCalledTimes(1);
  });

  it("clears the stack without leaving a timer behind", () => {
    toast.success("one");
    toast.error("two");
    dismissAllToasts();

    expect(getToasts()).toHaveLength(0);
    vi.advanceTimersByTime(60_000);
    expect(getToasts()).toHaveLength(0);
  });
});
