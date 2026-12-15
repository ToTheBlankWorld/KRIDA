import { useQueryClient } from "@tanstack/react-query";
import { createContext, useContext, useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import type { QueryClient } from "@tanstack/react-query";

import { api } from "../lib/api/client";
import type { LiveMessage } from "../lib/api/schemas";
import { LiveClient } from "../lib/ws/client";
import type { LiveState } from "../lib/ws/client";
import { useAuth } from "./auth";
import { queryKeys } from "./query";

interface LiveContextValue {
  state: LiveState;
  /** When the last message arrived, or `null` before the first one. */
  lastMessageAt: Date | null;
  /** Number of drops that led to an automatic reconnect since first opening. */
  reconnects: number;
}

const LiveContext = createContext<LiveContextValue>({
  state: "idle",
  lastMessageAt: null,
  reconnects: 0,
});

/** Builds the socket URL for the current page's origin, over the same scheme. */
export function socketUrl(ticket: string): string {
  const scheme = window.location.protocol === "https:" ? "wss" : "ws";
  return `${scheme}://${window.location.host}/api/v1/ws?ticket=${encodeURIComponent(ticket)}`;
}

/**
 * Keeps a live channel open for the signed-in operator.
 *
 * Every message is treated as a hint to refetch, never as data to render. The
 * query cache is the same cache the screens read, so an alert that arrives here
 * and an alert that arrives by polling produce exactly the same screen.
 */
export function LiveProvider({ children }: { children: ReactNode }) {
  const { session } = useAuth();
  const queryClient = useQueryClient();
  const [state, setState] = useState<LiveState>("idle");
  const [lastMessageAt, setLastMessageAt] = useState<Date | null>(null);
  const [reconnects, setReconnects] = useState(0);
  const previousState = useRef<LiveState>("idle");

  const signedIn = session !== null;

  useEffect(() => {
    if (!signedIn) {
      return;
    }

    const client = new LiveClient({
      ticket: () => api.wsTicket(),
      url: socketUrl,
      onState: (next) => {
        // A transition out of `open` back into `reconnecting` is a drop, not a
        // startup; counting it lets the shell say how flaky the link has been.
        if (previousState.current === "open" && next === "reconnecting") {
          setReconnects((count) => count + 1);
        }
        previousState.current = next;
        setState(next);
      },
      onMessage: (message) => {
        setLastMessageAt(new Date());
        applyMessage(message, queryClient);
      },
    });

    client.start();
    return () => client.stop();
  }, [signedIn, queryClient]);

  const value = useMemo(
    () => ({ state: signedIn ? state : "idle", lastMessageAt, reconnects }),
    [signedIn, state, lastMessageAt, reconnects],
  );

  return <LiveContext.Provider value={value}>{children}</LiveContext.Provider>;
}

/** Turns one pushed message into cache invalidations. */
function applyMessage(message: LiveMessage, queryClient: QueryClient): void {
  switch (message.type) {
    case "hello":
      return;
    case "alert.created":
    case "alert.updated": {
      void queryClient.invalidateQueries({ queryKey: ["alerts"] });
      void queryClient.invalidateQueries({ queryKey: queryKeys.alert(message.alert.id) });
      void queryClient.invalidateQueries({ queryKey: queryKeys.overview });
      void queryClient.invalidateQueries({ queryKey: ["pcs"] });
      return;
    }
    case "fleet.changed": {
      // The register and the fleet are read by several screens; the message
      // names the area, and the cache decides what to reload.
      void queryClient.invalidateQueries({ queryKey: ["pcs"] });
      void queryClient.invalidateQueries({ queryKey: ["pc"] });
      void queryClient.invalidateQueries({ queryKey: ["inventory"] });
      void queryClient.invalidateQueries({ queryKey: ["sessions"] });
      void queryClient.invalidateQueries({ queryKey: ["session"] });
      void queryClient.invalidateQueries({ queryKey: queryKeys.policy });
      void queryClient.invalidateQueries({ queryKey: queryKeys.overview });
      return;
    }
    case "resync":
      // The server could not give a coherent sequence. Refetching everything on
      // screen is the only response that cannot leave a stale number behind.
      void queryClient.invalidateQueries({
        predicate: (query) => query.queryKey[0] !== queryKeys.me[0],
      });
      return;
  }
}

/** Reads the live-channel status. */
export function useLive(): LiveContextValue {
  return useContext(LiveContext);
}
