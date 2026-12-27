import type { CSSProperties } from "react";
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
 * The rail's venue-server module, now a Liquid Glass popover.
 *
 * The compact readout stays in the rail; pressing it unfolds a glass pane with
 * live health, version and protocol read from `/healthz`.
 */
const TRIGGER_BOX: CSSProperties = {
  display: "block",
  width: "100%",
  maxWidth: "100%",
  minWidth: 0,
  height: "auto",
  minHeight: 0,
  borderRadius: 16,
  padding: "11px 12px",
  textAlign: "left",
  whiteSpace: "normal",
  color: "var(--krida-text)",
  fontSize: 11,
  fontWeight: 400,
  lineHeight: 1.5,
};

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
      <GlassPopoverTrigger
        style={TRIGGER_BOX}
        className="krida-server-trigger !block !h-auto !w-full !shrink !cursor-pointer !items-stretch !justify-start !gap-0 !whitespace-normal !rounded-[16px] !border !border-border/80 !bg-surface/70 !p-[11px_12px] !text-left !text-[11px] !font-normal !leading-normal !text-text !shadow-[inset_0_1px_0_rgba(255,255,255,0.10)] !backdrop-blur-md !transition-colors [&>span]:!block [&>span]:!w-full [&>span]:!min-w-0 hover:!border-accent/50 hover:!bg-surface-2/80"
      >
        <span className="block w-full">
          <span className="flex w-full items-center justify-between gap-2">
            <span className="flex min-w-0 items-center gap-2 text-xs font-semibold text-text">
              <span
                className={
                  serverHealthy
                    ? "status-dot-online size-2 shrink-0 rounded-[2px] bg-success text-success"
                    : "size-2 shrink-0 rounded-[2px] bg-muted/50"
                }
                aria-hidden="true"
              />
              <span className="truncate">Venue server</span>
            </span>
            <span className="numeric shrink-0 font-mono text-[10px] font-medium text-muted">
              {version !== undefined ? `v${version}` : "Offline"}
            </span>
          </span>
          <span className="mt-2.5 grid w-full grid-cols-[minmax(0,1fr)_minmax(0,1fr)] gap-2 border-t border-border pt-2.5 text-left text-[11px]">
            <span>
              <span className="block font-mono text-[9.5px] uppercase tracking-[0.1em] text-muted">
                Protocol
              </span>
              <span className="numeric mt-0.5 block font-mono font-medium text-text">
                {protocol !== undefined ? protocol : "-"}
              </span>
            </span>
            <span className="text-right">
              <span className="block font-mono text-[9.5px] uppercase tracking-[0.1em] text-muted">
                Scope
              </span>
              <span className="mt-0.5 inline-flex items-center gap-1.5 font-mono text-[10px] font-semibold uppercase tracking-[0.06em] text-success">
                <span className="size-1.5 rounded-[1px] bg-current" aria-hidden="true" />
                LAN only
              </span>
            </span>
          </span>
        </span>
      </GlassPopoverTrigger>
      <GlassPopoverContent over="edge" side="top" align="start" className="w-80">
        <div className="flex items-center gap-3">
          <span className="grid size-10 shrink-0 place-items-center rounded-[8px] bg-accent-soft text-accent">
            <Server className="size-5" aria-hidden="true" />
          </span>
          <div className="min-w-0">
            <GlassPopoverTitle>Venue server</GlassPopoverTitle>
            <GlassPopoverDescription>
              Single-venue server on the local network. Events, sessions and audit stay on the LAN.
            </GlassPopoverDescription>
          </div>
        </div>
        <dl className="grid grid-cols-3 gap-2 rounded-[8px] border border-border/50 bg-bg/30 p-3 text-xs">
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
