import { cn } from "../lib/cn";

/**
 * The sign-in floor schematic.
 *
 * A stylised LAN map: 24 gaming stations on the venue floor feed one server
 * rack, which feeds the operator desk. It is illustrative, not live data - the
 * tiles show online, in-session, alert and offline states so the map explains
 * the product at a glance. Everything is drawn from theme tokens, so it works
 * in both light and dark.
 */
const ROWS = [0, 1, 2];
const COLS = [0, 1, 2, 3, 4, 5, 6, 7];
const ONLINE = new Set([0, 1, 2, 3, 5, 6, 7, 9, 11, 12, 14, 16, 17, 19, 20, 22, 23]);
const ALERT = 10;
const SESSION = 13;

type StationState = "online" | "session" | "alert" | "offline";

function stateFor(index: number): StationState {
  if (index === ALERT) return "alert";
  if (index === SESSION) return "session";
  return ONLINE.has(index) ? "online" : "offline";
}

const TILE: Record<StationState, string> = {
  online: "floor-tile-online",
  session: "floor-tile-session",
  alert: "floor-tile-alert",
  offline: "floor-tile-offline",
};

const LED: Record<StationState, string> = {
  online: "floor-led-online",
  session: "floor-led-session",
  alert: "floor-led-alert",
  offline: "floor-led",
};

export function LoginFloorMap() {
  return (
    <svg
      viewBox="0 0 640 236"
      role="img"
      aria-label="Illustrative venue floor map: gaming PC stations connect over the LAN through the venue server to the operator desk."
      className="block h-auto w-full"
    >
      {/* Gaming floor */}
      <rect x="12" y="12" width="384" height="212" rx="16" className="floor-zone" />
      <text x="34" y="36" className="floor-label">
        Gaming floor
      </text>
      <text x="378" y="36" textAnchor="end" className="floor-caption">
        24 stations
      </text>

      {ROWS.flatMap((row) =>
        COLS.map((col) => {
          const index = row * 8 + col;
          const state = stateFor(index);
          const x = 34 + col * 43;
          const y = 52 + row * 50;
          return (
            <g
              key={index}
              className="floor-station"
              style={{ animationDelay: `${90 + index * 14}ms` }}
            >
              <rect
                x={x}
                y={y}
                width="34"
                height="36"
                rx="5"
                className={cn("floor-tile", TILE[state])}
              />
              {state === "alert" && (
                <circle cx={x + 17} cy={y + 18} r="21" className="floor-alert-ring" />
              )}
              <circle cx={x + 8} cy={y + 9} r="2" className={cn("floor-led", LED[state])} />
              <text x={x + 29} y={y + 30} textAnchor="end" className="floor-id">
                {String(index + 1).padStart(2, "0")}
              </text>
            </g>
          );
        }),
      )}

      {/* LAN backbone: floor -> server -> operator desk */}
      <path d="M396 120 H432 V88 H472" className="floor-wire" />
      <path d="M396 120 H432 V88 H472" className="floor-wire-live" />
      <path d="M548 132 V170" className="floor-wire" />
      <path d="M548 132 V170" className="floor-wire-live" />

      {/* Venue server rack */}
      <rect x="472" y="44" width="152" height="88" rx="12" className="floor-housing" />
      <text x="486" y="64" className="floor-label">
        Venue server
      </text>
      <circle cx="610" cy="60" r="2.5" className="floor-led floor-led-online" />
      {[74, 91, 108].map((y, slot) => (
        <g key={y}>
          <rect x="486" y={y} width="124" height="11" rx="3" className="floor-slot" />
          <circle
            cx="494"
            cy={y + 5.5}
            r="1.8"
            className={cn("floor-led", slot === 2 ? "floor-led-session" : "floor-led-online")}
          />
          <rect
            x="502"
            y={y + 4}
            width={slot === 1 ? 76 : 52}
            height="3"
            rx="1.5"
            className="floor-slot-bar"
          />
        </g>
      ))}

      {/* Operator desk */}
      <rect x="472" y="170" width="152" height="54" rx="12" className="floor-housing" />
      <text x="486" y="188" className="floor-label">
        Operator desk
      </text>
      {[
        { x: 486, w: 42, led: "floor-led-alert" },
        { x: 533, w: 42, led: "floor-led-session" },
        { x: 580, w: 30, led: "floor-led-online" },
      ].map((chip) => (
        <g key={chip.x}>
          <rect
            x={chip.x}
            y="197"
            width={chip.w}
            height="14"
            rx="4"
            className="floor-slot"
          />
          <circle cx={chip.x + 7} cy="204" r="1.8" className={cn("floor-led", chip.led)} />
          <rect
            x={chip.x + 13}
            y="202.5"
            width={chip.w - 20}
            height="3"
            rx="1.5"
            className="floor-slot-bar"
          />
        </g>
      ))}
    </svg>
  );
}
