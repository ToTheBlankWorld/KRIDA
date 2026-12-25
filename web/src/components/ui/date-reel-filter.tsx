import { CalendarDays } from "lucide-react";
import { useState } from "react";

import { cn } from "../../lib/cn";
import { GlassDateReel } from "../liquid-glass/glass-date-reel";
import {
  GlassPopover,
  GlassPopoverClose,
  GlassPopoverContent,
  GlassPopoverDescription,
  GlassPopoverTitle,
  GlassPopoverTrigger,
} from "../liquid-glass/glass-popover";

/**
 * A calendar-day filter whose picker is Liquid Glass UI's date reel.
 *
 * The filter bar shows only a compact trigger (`From 2026-12-01`); pressing it
 * unfolds a glass pane with the drum-like date reels. The value stays a
 * `YYYY-MM-DD` string, the same contract the server query expects.
 */
export function DateReelFilter({
  label,
  value,
  onChange,
  className,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  className?: string;
}) {
  const [open, setOpen] = useState(false);
  return (
    <div className={cn("flex items-center gap-2", className)}>
      <span className="text-xs font-medium text-muted">{label}</span>
      <GlassPopover open={open} onOpenChange={setOpen} from="top">
        <GlassPopoverTrigger
          className="krida-date-reel-trigger"
          aria-label={`${label} date: ${value === "" ? "any date" : value}`}
        >
          <CalendarDays className="size-3.5" aria-hidden="true" />
          <span className="numeric">{value === "" ? "Any date" : value}</span>
        </GlassPopoverTrigger>
        <GlassPopoverContent
          over="edge"
          side="bottom"
          align="start"
          className="w-auto max-w-[calc(100vw-1rem)]"
        >
          <GlassPopoverTitle>{label} date</GlassPopoverTitle>
          <GlassPopoverDescription>
            Flick or drag the reels. The filter applies as soon as a reel comes to rest.
          </GlassPopoverDescription>
          <div className="flex justify-center py-1">
            <GlassDateReel
              key={value === "" ? "empty" : "set"}
              mode="date"
              value={value === "" ? undefined : value}
              onValueChange={(next) => {
                if (typeof next === "string" && next !== "") onChange(next.slice(0, 10));
              }}
              aria-label={`${label} date`}
            />
          </div>
          <div className="flex items-center justify-between gap-2">
            <GlassPopoverClose onClick={() => onChange("")}>Clear date</GlassPopoverClose>
            <GlassPopoverClose variant="solid">Done</GlassPopoverClose>
          </div>
        </GlassPopoverContent>
      </GlassPopover>
    </div>
  );
}
