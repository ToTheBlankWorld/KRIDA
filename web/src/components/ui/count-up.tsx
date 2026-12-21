import { useEffect, useRef, useState } from "react";

/**
 * Animates an integer from its previous value to the new one.
 *
 * The final value is the only thing announced or rendered once the count
 * finishes; reduced-motion users, test environments and browsers without
 * `requestAnimationFrame` get the final value immediately on first paint.
 */
const DURATION_MS = 850;

function calmMotion(): boolean {
  return (
    import.meta.env.MODE === "test" ||
    typeof window === "undefined" ||
    typeof window.matchMedia !== "function" ||
    typeof requestAnimationFrame !== "function" ||
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

function format(value: number): string {
  return Number.isInteger(value) ? value.toLocaleString("en-US") : String(value);
}

export function CountUp({ value }: { value: number }) {
  const [display, setDisplay] = useState(() => (calmMotion() ? value : 0));
  const previous = useRef(0);

  useEffect(() => {
    const from = previous.current;
    previous.current = value;
    if (calmMotion() || from === value) {
      setDisplay(value);
      return;
    }
    let frame = 0;
    const start = performance.now();
    const tick = (now: number) => {
      const progress = Math.min(1, (now - start) / DURATION_MS);
      const eased = 1 - (1 - progress) ** 3;
      setDisplay(Math.round(from + (value - from) * eased));
      if (progress < 1) frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [value]);

  return <>{format(display)}</>;
}
