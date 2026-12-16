import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { BACKOFF_BASE_MS, LiveClient } from "./client";
import type { LiveClientOptions, LiveState, WebSocketLike } from "./client";

class FakeSocket implements WebSocketLike {
  static instances: FakeSocket[] = [];

  readonly url: string;
  closed = false;
  onopen: ((event: Event) => void) | null = null;
  onmessage: ((event: MessageEvent) => void) | null = null;
  onclose: ((event: CloseEvent) => void) | null = null;
  onerror: ((event: Event) => void) | null = null;

  constructor(url: string) {
    this.url = url;
    FakeSocket.instances.push(this);
  }

  close(): void {
    this.closed = true;
  }

  open(): void {
    this.onopen?.(new Event("open"));
  }

  deliver(data: unknown): void {
    this.onmessage?.({ data } as MessageEvent);
  }

  drop(): void {
    this.onclose?.({} as CloseEvent);
  }
}

const ALERT = {
  id: "018f0000-0000-7000-8000-000000000010",
  pc_id: "018f0000-0000-7000-8000-000000000002",
  pc_name: "PC-01",
  device_id: null,
  kind: "unknown_device",
  title: "Unknown device",
  severity: "warning",
  state: "open",
  detail: "An unrecognised keyboard was attached.",
  created_at: "2026-01-01T00:00:00Z",
  updated_at: "2026-01-01T00:00:00Z",
};

function harness(overrides: Partial<LiveClientOptions> = {}) {
  const states: LiveState[] = [];
  const messages: unknown[] = [];
  let issued = 0;
  const ticket = vi.fn(() => Promise.resolve({ ticket: `ticket-${issued++}` }));
  const client = new LiveClient({
    ticket,
    url: (value) => `ws://test/api/v1/ws?ticket=${value}`,
    onState: (state) => states.push(state),
    onMessage: (message) => messages.push(message),
    socketFactory: (url) => new FakeSocket(url),
    random: () => 0,
    ...overrides,
  });
  return { client, states, messages, ticket };
}

beforeEach(() => {
  FakeSocket.instances = [];
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
});

describe("live client", () => {
  it("opens with a ticket and delivers a typed message", async () => {
    const { client, states, messages } = harness();
    client.start();
    await vi.advanceTimersByTimeAsync(0);

    expect(FakeSocket.instances).toHaveLength(1);
    expect(FakeSocket.instances[0]?.url).toBe("ws://test/api/v1/ws?ticket=ticket-0");

    const socket = FakeSocket.instances[0];
    socket?.open();
    expect(states).toContain("open");

    socket?.deliver(JSON.stringify({ type: "alert.created", alert: ALERT }));
    expect(messages).toEqual([{ type: "alert.created", alert: ALERT }]);

    client.stop();
  });

  it("ignores a message it does not understand instead of closing", async () => {
    const { client, states, messages } = harness();
    client.start();
    await vi.advanceTimersByTimeAsync(0);
    const socket = FakeSocket.instances[0];
    socket?.open();

    socket?.deliver(JSON.stringify({ type: "alert.teleported", alert: ALERT }));
    socket?.deliver("not json at all");
    socket?.deliver(JSON.stringify({ type: "resync", reason: "lagged" }));

    expect(messages).toEqual([{ type: "resync", reason: "lagged" }]);
    expect(states).not.toContain("reconnecting");
    // The socket is still the one that was opened; an unknown type is not a
    // reason to tear the transport down.
    expect(socket?.closed).toBe(false);

    client.stop();
  });

  it("reconnects with a fresh single-use ticket after a drop", async () => {
    const { client, states, ticket } = harness();
    client.start();
    await vi.advanceTimersByTimeAsync(0);
    FakeSocket.instances[0]?.open();

    FakeSocket.instances[0]?.drop();
    expect(states).toContain("reconnecting");

    await vi.advanceTimersByTimeAsync(BACKOFF_BASE_MS);
    expect(ticket).toHaveBeenCalledTimes(2);
    expect(FakeSocket.instances).toHaveLength(2);
    expect(FakeSocket.instances[1]?.url).toBe("ws://test/api/v1/ws?ticket=ticket-1");

    client.stop();
  });

  it("gets a fresh ticket when a handshake drops before the socket opens", async () => {
    const { client, ticket } = harness();
    client.start();
    await vi.advanceTimersByTimeAsync(0);

    // The server closes or refuses the handshake after redeeming the ticket.
    FakeSocket.instances[0]?.drop();
    await vi.advanceTimersByTimeAsync(BACKOFF_BASE_MS);

    expect(ticket).toHaveBeenCalledTimes(2);
    expect(FakeSocket.instances).toHaveLength(2);
    expect(FakeSocket.instances[1]?.url).toBe("ws://test/api/v1/ws?ticket=ticket-1");

    FakeSocket.instances[1]?.open();
    expect(client.state).toBe("open");
    client.stop();
  });

  it("ignores a stale ticket fetch from before stop and restart", async () => {
    const pending: Array<{
      resolve: (value: { ticket: string }) => void;
      reject: (error: unknown) => void;
    }> = [];
    const ticket = vi.fn(
      () =>
        new Promise<{ ticket: string }>((resolve, reject) => {
          pending.push({ resolve, reject });
        }),
    );
    const { client } = harness({ ticket });

    client.start();
    client.stop();
    client.start();
    expect(ticket).toHaveBeenCalledTimes(2);

    // The abandoned attempt resolves after the restart and must not open a
    // second socket beside the one the new start will create.
    pending[0]?.resolve({ ticket: "stale-ticket" });
    await vi.advanceTimersByTimeAsync(0);
    expect(FakeSocket.instances).toHaveLength(0);

    pending[1]?.resolve({ ticket: "live-ticket" });
    await vi.advanceTimersByTimeAsync(0);
    expect(FakeSocket.instances).toHaveLength(1);
    expect(FakeSocket.instances[0]?.url).toBe(
      "ws://test/api/v1/ws?ticket=live-ticket",
    );

    FakeSocket.instances[0]?.open();
    expect(client.state).toBe("open");
    client.stop();
  });

  it("does not report or retry a ticket failure from an abandoned start", async () => {
    const pending: Array<{
      resolve: (value: { ticket: string }) => void;
      reject: (error: unknown) => void;
    }> = [];
    const ticket = vi.fn(
      () =>
        new Promise<{ ticket: string }>((resolve, reject) => {
          pending.push({ resolve, reject });
        }),
    );
    const onTransportError = vi.fn();
    const { client } = harness({ ticket, onTransportError });

    client.start();
    client.stop();
    client.start();
    pending[0]?.reject(new Error("stale failure"));
    await vi.advanceTimersByTimeAsync(BACKOFF_BASE_MS * 4);

    expect(onTransportError).not.toHaveBeenCalled();
    expect(ticket).toHaveBeenCalledTimes(2);
    expect(FakeSocket.instances).toHaveLength(0);

    pending[1]?.resolve({ ticket: "live-ticket" });
    await vi.advanceTimersByTimeAsync(0);
    expect(FakeSocket.instances).toHaveLength(1);
    expect(FakeSocket.instances[0]?.url).toBe(
      "ws://test/api/v1/ws?ticket=live-ticket",
    );
    client.stop();
  });

  it("backs off further on each successive failure", async () => {
    const ticket = vi.fn(() => Promise.reject(new Error("no session")));
    const client = new LiveClient({
      ticket,
      url: (value) => `ws://test/?ticket=${value}`,
      onState: () => undefined,
      onMessage: () => undefined,
      socketFactory: (url) => new FakeSocket(url),
      random: () => 0,
    });

    client.start();
    await vi.advanceTimersByTimeAsync(0);
    expect(ticket).toHaveBeenCalledTimes(1);

    // First retry is the base delay, the second is twice that, not a tight loop.
    await vi.advanceTimersByTimeAsync(BACKOFF_BASE_MS - 1);
    expect(ticket).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(ticket).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(BACKOFF_BASE_MS * 2 - 1);
    expect(ticket).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(1);
    expect(ticket).toHaveBeenCalledTimes(3);

    client.stop();
  });

  it("does not reconnect after stop", async () => {
    const { client, ticket } = harness();
    client.start();
    await vi.advanceTimersByTimeAsync(0);
    FakeSocket.instances[0]?.open();
    client.stop();

    await vi.advanceTimersByTimeAsync(60_000);
    expect(ticket).toHaveBeenCalledTimes(1);
    expect(FakeSocket.instances).toHaveLength(1);
  });

  it("keeps trying when the browser refuses to open the socket", async () => {
    const states: LiveState[] = [];
    const ticket = vi.fn(() => Promise.resolve({ ticket: "t" }));
    const client = new LiveClient({
      ticket,
      url: () => "ws://test/",
      onState: (state) => states.push(state),
      onMessage: () => undefined,
      socketFactory: () => {
        throw new Error("blocked");
      },
      random: () => 0,
    });

    client.start();
    await vi.advanceTimersByTimeAsync(0);
    expect(states).toContain("reconnecting");

    await vi.advanceTimersByTimeAsync(BACKOFF_BASE_MS);
    expect(ticket).toHaveBeenCalledTimes(2);

    client.stop();
  });
});
