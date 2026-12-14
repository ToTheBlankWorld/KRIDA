import { liveMessageSchema } from "../api/schemas";
import type { LiveMessage } from "../api/schemas";

/**
 * Transport states the UI can show.
 *
 * `reconnecting` is separate from `connecting` because the operator needs to
 * know the difference between "starting up" and "the link dropped and is being
 * retried"; the first is normal, the second is information.
 */
export type LiveState = "idle" | "connecting" | "open" | "reconnecting" | "closed";

/** The part of `WebSocket` this client uses, so a test can supply its own. */
export interface WebSocketLike {
  onopen: ((event: Event) => void) | null;
  onmessage: ((event: MessageEvent) => void) | null;
  onclose: ((event: CloseEvent) => void) | null;
  onerror: ((event: Event) => void) | null;
  close(code?: number, reason?: string): void;
}

export interface LiveClientOptions {
  /** Fetches a fresh single-use ticket over the authenticated HTTP session. */
  ticket: () => Promise<{ ticket: string }>;
  /** Builds the socket URL from a redeemed-once ticket. */
  url: (ticket: string) => string;
  onState: (state: LiveState) => void;
  onMessage: (message: LiveMessage) => void;
  onTransportError?: (error: unknown) => void;
  /** Replaceable for tests; production uses the platform `WebSocket`. */
  socketFactory?: (url: string) => WebSocketLike;
  random?: () => number;
}

/** First retry delay. */
export const BACKOFF_BASE_MS = 500;

/** Retry delay ceiling: a LAN server that is down should not be hammered. */
export const BACKOFF_MAX_MS = 30_000;

/**
 * A WebSocket that reconnects with exponential backoff and jitter.
 *
 * The socket carries no credential. Each attempt fetches a fresh single-use
 * ticket over the authenticated session, so a reconnect after a server restart
 * cannot replay the ticket that the previous connection used. A failed ticket
 * fetch is retried like any other transport failure; if the session itself is
 * gone, the API client reports that separately and the authenticated layout
 * unmounts this client.
 */
export class LiveClient {
  #options: LiveClientOptions;
  #socket: WebSocketLike | null = null;
  #timer: ReturnType<typeof setTimeout> | null = null;
  #attempts = 0;
  #stopped = true;
  #state: LiveState = "idle";

  constructor(options: LiveClientOptions) {
    this.#options = options;
  }

  /** Opens the socket, replacing any previous one. */
  start(): void {
    if (!this.#stopped) return;
    this.#stopped = false;
    this.#attempts = 0;
    void this.#connect();
  }

  /** Closes the socket and cancels any pending retry. */
  stop(): void {
    this.#stopped = true;
    if (this.#timer !== null) {
      clearTimeout(this.#timer);
      this.#timer = null;
    }
    this.#discardSocket();
    this.#setState("closed");
  }

  /** Current transport state, for a synchronous read after `start`. */
  get state(): LiveState {
    return this.#state;
  }

  #setState(next: LiveState): void {
    if (this.#state === next) return;
    this.#state = next;
    this.#options.onState(next);
  }

  #discardSocket(): void {
    const socket = this.#socket;
    this.#socket = null;
    if (socket !== null) {
      // Detach first: closing a socket in a test double (or a browser that is
      // tearing down) can fire onclose synchronously, and that callback must not
      // schedule a retry for a client that was deliberately stopped.
      socket.onopen = null;
      socket.onmessage = null;
      socket.onclose = null;
      socket.onerror = null;
      try {
        socket.close();
      } catch {
        // A socket that is already closing may throw; nothing to do.
      }
    }
  }

  async #connect(): Promise<void> {
    if (this.#stopped) return;
    this.#setState(this.#attempts === 0 ? "connecting" : "reconnecting");

    let ticket: string;
    try {
      ticket = (await this.#options.ticket()).ticket;
    } catch (error) {
      this.#options.onTransportError?.(error);
      this.#scheduleReconnect();
      return;
    }
    if (this.#stopped) return;

    const factory =
      this.#options.socketFactory ?? ((url: string) => new WebSocket(url));
    let socket: WebSocketLike;
    try {
      socket = factory(this.#options.url(ticket));
    } catch (error) {
      this.#options.onTransportError?.(error);
      this.#scheduleReconnect();
      return;
    }

    this.#socket = socket;

    socket.onopen = () => {
      if (this.#stopped || this.#socket !== socket) return;
      this.#attempts = 0;
      this.#setState("open");
    };

    socket.onmessage = (event: MessageEvent) => {
      if (this.#stopped || this.#socket !== socket) return;
      this.#receive(event.data);
    };

    socket.onerror = () => {
      // `onclose` follows in every browser; scheduling here as well would double
      // the retry rate. The close handler owns reconnection.
      if (this.#socket !== socket) return;
      socket.close();
    };

    socket.onclose = () => {
      if (this.#socket !== socket) return;
      this.#socket = null;
      this.#scheduleReconnect();
    };
  }

  #receive(data: unknown): void {
    if (typeof data !== "string") return;
    let decoded: unknown;
    try {
      decoded = JSON.parse(data) as unknown;
    } catch {
      return;
    }
    const message = liveMessageSchema.safeParse(decoded);
    if (!message.success) {
      // Additive contract: a message type from a newer server is ignored, not
      // treated as a reason to tear the socket down.
      return;
    }
    this.#options.onMessage(message.data);
  }

  #scheduleReconnect(): void {
    if (this.#stopped || this.#timer !== null) return;
    const random = this.#options.random ?? Math.random;
    const base = Math.min(BACKOFF_MAX_MS, BACKOFF_BASE_MS * 2 ** this.#attempts);
    const jitter = base * 0.2 * random();
    this.#attempts += 1;
    this.#setState("reconnecting");
    this.#timer = setTimeout(() => {
      this.#timer = null;
      void this.#connect();
    }, Math.round(base + jitter));
  }
}
