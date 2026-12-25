import "@testing-library/jest-dom";
import { cleanup } from "@testing-library/react";

afterEach(() => {
  cleanup();
  localStorage.clear();
  document.documentElement.dataset["theme"] = "dark";
});

// jsdom's File has no arrayBuffer(); implement it with its FileReader.
if (
  typeof File !== "undefined" &&
  typeof File.prototype.arrayBuffer !== "function"
) {
  File.prototype.arrayBuffer = function arrayBuffer(this: File): Promise<ArrayBuffer> {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result as ArrayBuffer);
      reader.onerror = () => reject(reader.error ?? new Error("File could not be read."));
      reader.readAsArrayBuffer(this);
    });
  };
}

// jsdom does not implement these, and both Radix and the shell touch them.
if (!window.matchMedia) {
  Object.defineProperty(window, "matchMedia", {
    writable: true,
    configurable: true,
    value: (query: string): MediaQueryList => ({
      matches: false,
      media: query,
      onchange: null,
      addListener: () => undefined,
      removeListener: () => undefined,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
      dispatchEvent: () => false,
    }),
  });
}

if (!globalThis.ResizeObserver) {
  const observer = class {
    observe(): void {}
    unobserve(): void {}
    disconnect(): void {}
  };
  Object.assign(globalThis, { ResizeObserver: observer });
}

if (!Element.prototype.scrollIntoView) {
  Element.prototype.scrollIntoView = () => undefined;
}

// UI SDK's positioning, toasts and liquid controls query the Web Animations
// API and the Performance timeline; jsdom implements neither, so provide the
// empty-list / inert no-op shapes the library expects. Browser builds use the
// real implementations.
if (typeof performance !== "undefined" && typeof performance.getEntriesByType !== "function") {
  Object.defineProperty(performance, "getEntriesByType", {
    configurable: true,
    writable: true,
    value: () => [],
  });
}
if (typeof Element !== "undefined" && typeof Element.prototype.getAnimations !== "function") {
  Element.prototype.getAnimations = () => [];
}
if (typeof Document !== "undefined" && typeof Document.prototype.getAnimations !== "function") {
  Document.prototype.getAnimations = () => [];
}
if (typeof Element !== "undefined" && typeof Element.prototype.animate !== "function") {
  Element.prototype.animate = function animate(this: Element): Animation {
    return {
      currentTime: 0,
      playState: "finished",
      finished: Promise.resolve(),
      cancel: () => undefined,
      finish: () => undefined,
      play: () => undefined,
      pause: () => undefined,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
    } as unknown as Animation;
  };
}

// Glisse's menus and pressed-glass gestures capture the pointer; jsdom has no
// pointer capture implementation, so the three calls become tracked no-ops.
if (typeof Element.prototype.setPointerCapture !== "function") {
  const captured = new WeakMap<Element, Set<number>>();
  Element.prototype.setPointerCapture = function setPointerCapture(this: Element, id: number) {
    const set = captured.get(this) ?? new Set<number>();
    set.add(id);
    captured.set(this, set);
  };
  Element.prototype.releasePointerCapture = function releasePointerCapture(this: Element, id: number) {
    captured.get(this)?.delete(id);
  };
  Element.prototype.hasPointerCapture = function hasPointerCapture(this: Element, id: number) {
    return captured.get(this)?.has(id) ?? false;
  };
}

// Glisse's menus hit-test the pointer to follow a drag; jsdom has no layout,
// so remember the element under the last pointer event and return it.
if (typeof document.elementFromPoint !== "function") {
  let lastPointerTarget: Element | null = null;
  const remember = (event: Event) => {
    lastPointerTarget = event.target instanceof Element ? event.target : null;
  };
  document.addEventListener("pointerdown", remember, true);
  document.addEventListener("pointermove", remember, true);
  document.addEventListener("pointerup", remember, true);
  document.elementFromPoint = () => lastPointerTarget ?? document.body;
}

// Glisse paints glass rims on a canvas and opens overlays as native modal
// <dialog> elements. jsdom implements neither API, so stub the canvas context
// and give <dialog> the small part of the modal contract the library uses.
// Browser builds use the real implementations.
if (typeof HTMLCanvasElement !== "undefined") {
  HTMLCanvasElement.prototype.getContext = () => null;
}

// jsdom does not fire a dialog's native `cancel` event when Escape is pressed.
// Glisse's overlays listen for that event, so forward Escape to the topmost
// open modal dialog the way a browser does.
document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape" || event.defaultPrevented) return;
  const open = Array.from(document.querySelectorAll<HTMLDialogElement>("dialog[open]")).pop();
  if (open === undefined) return;
  const cancel = new Event("cancel", { cancelable: true });
  open.dispatchEvent(cancel);
  if (!cancel.defaultPrevented && open.isConnected) open.close();
});

if (typeof HTMLDialogElement !== "undefined") {
  const proto = HTMLDialogElement.prototype;
  if (typeof proto.showModal !== "function") {
    proto.showModal = function showModal(this: HTMLDialogElement) {
      this.open = true;
      this.setAttribute("open", "");
    };
  }
  if (typeof proto.show !== "function") {
    proto.show = function show(this: HTMLDialogElement) {
      this.open = true;
      this.setAttribute("open", "");
    };
  }
  if (typeof proto.close !== "function") {
    proto.close = function close(this: HTMLDialogElement) {
      this.open = false;
      this.removeAttribute("open");
      this.dispatchEvent(new Event("close"));
    };
  }
}
