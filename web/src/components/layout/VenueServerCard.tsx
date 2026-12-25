import { Server } from "lucide-react";

import {
  GlassPopover,
  GlassPopoverClose,
  GlassPopoverContent,
  GlassPopoverDescription,
  GlassPopoverTitle,
  GlassPopoverTrigger,
} from "../liquid-glass/glass-popover";

/**
 * The sidebar's venue-server card, now a Liquid Glass popover.
 *
 * The compact card stays in the rail; pressing it unfolds into a glass pane
 * with the live health/version/protocol read from `/healthz`. The pane opens
 * upward from the rail's foot so it never falls off the viewport.
 */
export function VenueServerCard({
  serverHealthy,
  version,
  protocol,
}: {
  serverHealthy: boolean;
  version: string | undefined;
  protocol: number | undefined;
}) {
  return (
    <GlassPopover from="top">
      <GlassPopoverTrigger className="krida-server-trigger">
        <span className="flex w-full items-center justify-between gap-2">
          <span className="flex min-w-0 items-center gap-2 text-xs font-semibold text-text">
            <span
              className={
                serverHealthy
                  ? "status-dot-online size-2 shrink-0 rounded-full bg-success"
                  : "size-2 shrink-0 rounded-full bg-muted/50"
              }
              aria-hidden="true"
            />
            <span className="truncate">Venue server</span>
          </span>
          <span className="numeric shrink-0 rounded-full border border-border/60 bg-surface/60 px-2 py-0.5 text-[10.5px] font-medium text-text">
            {version !== undefined ? `v${version}` : "Offline"}
          </span>
        </span>
        <span className="mt-2.5 grid w-full grid-cols-2 gap-2 border-t border-border/60 pt-2.5 text-left text-[11px]">
          <span>
            <span className="block text-muted">Protocol</span>
            <span className="numeric mt-0.5 block font-medium text-text">
              {protocol !== undefined ? protocol : "-"}
            </span>
          </span>
          <span className="text-right">
            <span className="block text-muted">Scope</span>
            <span className="mt-0.5 inline-flex items-center gap-1.5 font-semibold text-success">
              <span className="size-1.5 rounded-full bg-current" aria-hidden="true" />
              LAN only
            </span>
          </span>
        </span>
      </GlassPopoverTrigger>
      <GlassPopoverContent over="edge" side="top" align="start" className="w-80">
        <div className="flex items-center gap-3">
          <span className="grid size-10 shrink-0 place-items-center rounded-2xl bg-accent-soft text-accent">
            <Server className="size-5" aria-hidden="true" />
          </span>
          <div className="min-w-0">
            <GlassPopoverTitle>Venue server</GlassPopoverTitle>
            <GlassPopoverDescription>
              Single-venue server on the local network. Events, sessions and audit stay on the LAN.
            </GlassPopoverDescription>
          </div>
        </div>
        <dl className="grid grid-cols-3 gap-2 rounded-2xl border border-border/50 bg-bg/30 p-3 text-xs">
          <div>
            <dt className="text-muted">Status</dt>
            <dd className={serverHealthy ? "mt-1 font-semibold text-success" : "mt-1 font-semibold text-warning"}>
              {serverHealthy ? "Healthy" : "Unreachable"}
            </dd>
          </div>
          <div>
            <dt className="text-muted">Version</dt>
            <dd className="numeric mt-1 font-semibold text-text">
              {version !== undefined ? version : "-"}
            </dd>
          </div>
          <div>
            <dt className="text-muted">Protocol</dt>
            <dd className="numeric mt-1 font-semibold text-text">
              {protocol !== undefined ? protocol : "-"}
            </dd>
          </div>
        </dl>
        <p className="px-1 text-xs leading-relaxed text-muted">
          Health is read from the server&apos;s same-origin <span className="numeric">/healthz</span>{" "}
          endpoint. The dashboard never talks to the internet.
        </p>
        <GlassPopoverClose variant="solid" className="self-end">
          Done
        </GlassPopoverClose>
      </GlassPopoverContent>
    </GlassPopover>
  );
}

export default VenueServerCard;
