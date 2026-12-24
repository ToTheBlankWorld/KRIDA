import type { ReactNode } from "react";

import {
  Tooltip as ShadcnTooltip,
  TooltipContent,
  TooltipProvider as ShadcnTooltipProvider,
  TooltipTrigger,
} from "./tooltip";

/** Wraps the application so one tooltip provider serves every tooltip. */
export function TooltipProvider({ children }: { children: ReactNode }) {
  return (
    <ShadcnTooltipProvider delayDuration={350} skipDelayDuration={120}>
      {children}
    </ShadcnTooltipProvider>
  );
}

/**
 * A hover and focus tooltip built on the shadcn/ui Tooltip primitive.
 *
 * Radix opens the same tooltip on keyboard focus, which is the reason to use it
 * instead of a `title` attribute: a `title` is invisible to a keyboard user and
 * unreadable by a screen reader on most browsers.
 */
export function Tooltip({
  label,
  children,
  side = "top",
}: {
  label: string;
  children: ReactNode;
  side?: "top" | "right" | "bottom" | "left";
}) {
  return (
    <ShadcnTooltip>
      <TooltipTrigger asChild>{children}</TooltipTrigger>
      <TooltipContent side={side}>{label}</TooltipContent>
    </ShadcnTooltip>
  );
}
